//! The session floor: the always-present bottom of the input stack. Once a
//! connection is authenticated it has an account bound here, and `@`-namespaced
//! account commands route to it no matter what is overlaid on top. Authentication
//! is asynchronous: the loopback `@operator` bootstrap and the password-checked
//! `@login` raise an authenticate op the account task resolves off-thread, and the
//! resulting authorization (account, resolved caps, su) is cached on the session
//! when the outcome lands.
//!
//! The floor also includes `@play`, which binds the connection to a character so
//! bare commands have something to act through. Which character is app policy,
//! injected as the app's `choose_actor`; the floor only renders the confirmation.
//! The binding is session state, not world state; the driven actor is resolved live
//! from the character's `Focus`. See `docs/architecture/networking-and-sessions.md`
//! and `docs/architecture/authorization.md`.

use std::collections::HashMap;

use musce_action::{Actors, CapSet, Verdict};
use musce_auth::{AccountId, Username};
use musce_core::{EntityId, World};
use musce_proto::{
    ConnectionId, ConnectionSecurity, CredentialKind, CredentialReply, CredentialRequest,
    EventKind, Outgoing, ServerMsg, TransportKind, TransportProtection,
};

use crate::ChooseActor;
use crate::accounts::{AccountOp, AccountResponse, Authorization, operator_username};

#[derive(Debug, Clone, Copy)]
pub(crate) struct CredentialLimits {
    pub password_bytes: usize,
}

impl Default for CredentialLimits {
    fn default() -> Self {
        Self {
            password_bytes: 1024,
        }
    }
}

/// One live session: the per-connection state the floor owns. The character it
/// drives (set by `@play`), the account it is authenticated as plus that account's
/// cached authorization (resolved caps and su, filled by the account task on login),
/// whether superuser is suppressed for this connection (`@quell`), immutable
/// acceptor-owned transport security facts, and whether a credential operation is
/// in flight. All session state, since connections are ephemeral and cannot live in
/// the world.
#[derive(Default)]
struct Session {
    character: Option<EntityId>,
    account: Option<AccountId>,
    caps: CapSet,
    su: bool,
    quelled: bool,
    security: Option<ConnectionSecurity>,
    pending_auth: bool,
}

/// Resolve the entity a character's bare commands drive: the entity it is
/// piloting (its `Focus`) if that is live, otherwise the character itself. Read
/// live so a `pilot` that moves `Focus` redirects subsequent commands at once.
///
/// The liveness check is a **defensive backstop only**: a focused entity's
/// despawn clears the cursor through the `Focus` `Detach` cascade, so a `Focus`
/// aimed at a despawned entity means corrupt or partially loaded state, not
/// ordinary play. We log it rather than hand a verb a dead actor.
pub(crate) fn resolve_actor(world: &World, character: EntityId) -> EntityId {
    match world.focus_of(character) {
        Some(focus) if world.contains(focus) => focus,
        Some(dangling) => {
            tracing::warn!(
                ?character,
                ?dangling,
                "focus aimed at a despawned entity; resolving to the character"
            );
            character
        }
        None => character,
    }
}

/// The floor for every connection. Owns the session table and handles the
/// `@`-namespace.
#[derive(Default)]
pub struct Sessions {
    map: HashMap<ConnectionId, Session>,
    credential_limits: CredentialLimits,
}

impl Sessions {
    pub fn with_credential_limits(credential_limits: CredentialLimits) -> Self {
        Self {
            map: HashMap::new(),
            credential_limits,
        }
    }

    /// Allocate a session for a freshly connected client and greet it.
    pub fn connect(
        &mut self,
        id: ConnectionId,
        security: ConnectionSecurity,
        emit: &mut impl FnMut(Outgoing),
    ) {
        self.map.insert(
            id,
            Session {
                security: Some(security),
                ..Default::default()
            },
        );
        emit(Outgoing::event(
            id,
            EventKind::System,
            "Welcome to MUSCE. @play to enter the world, @help for commands.",
        ));
    }

    /// Tear a session down. The caller also clears the actor binding.
    pub fn disconnect(&mut self, id: ConnectionId) {
        self.map.remove(&id);
    }

    /// Whether this connection has a live session.
    pub fn is_live(&self, id: ConnectionId) -> bool {
        self.map.contains_key(&id)
    }

    pub fn online_count(&self) -> usize {
        self.map.len()
    }

    /// The character a connection drives, if it has attached via `@play`.
    pub fn character_of(&self, id: ConnectionId) -> Option<EntityId> {
        self.map.get(&id).and_then(|s| s.character)
    }

    /// Whether an authentication is in flight for this connection.
    pub fn is_pending(&self, id: ConnectionId) -> bool {
        self.map.get(&id).is_some_and(|s| s.pending_auth)
    }

    fn may_bootstrap_operator(&self, id: ConnectionId) -> bool {
        self.map.get(&id).is_some_and(|session| {
            session.security.is_some_and(|security| {
                security.is_loopback() && security.transport == TransportKind::RawTcp
            })
        })
    }

    fn may_carry_secrets(&self, id: ConnectionId) -> bool {
        self.map.get(&id).is_some_and(|session| {
            session.security.is_some_and(|security| {
                security.is_loopback() || security.protection == TransportProtection::Protected
            })
        })
    }

    fn may_carry_inline_secrets(&self, id: ConnectionId) -> bool {
        self.map.get(&id).is_some_and(|session| {
            session.security.is_some_and(|security| {
                security.is_loopback() && security.transport == TransportKind::RawTcp
            })
        })
    }

    /// Clear the pending-auth flag, whatever the authentication outcome. A refused
    /// login must lift it too, or the connection would be wedged, unable to retry.
    pub fn clear_pending(&mut self, id: ConnectionId) {
        if let Some(s) = self.map.get_mut(&id) {
            s.pending_auth = false;
        }
    }

    /// The authorization verdict this connection runs under, from its cached account
    /// caps and su with quell applied. A connection with no session, or none bound to
    /// an account, resolves to the guest verdict.
    pub fn verdict_of(&self, id: ConnectionId) -> Verdict {
        match self.map.get(&id) {
            Some(s) => Verdict::resolved(s.caps.clone(), s.su, s.quelled),
            None => Verdict::guest(),
        }
    }

    /// Bind a connection to an authenticated account, caching its resolved
    /// authorization and clearing the pending flag. Applied from an account-task
    /// authentication outcome. Changing accounts clears the character attachment.
    pub fn bind(&mut self, id: ConnectionId, authz: Authorization) {
        if let Some(s) = self.map.get_mut(&id) {
            if s.account != Some(authz.account) {
                s.character = None;
            }
            s.account = Some(authz.account);
            s.caps = authz.caps;
            s.su = authz.su;
            s.pending_auth = false;
        }
    }

    /// Refresh the cached authorization of every connection bound to `authz.account`.
    /// Applied from a grant/revoke outcome so an online target sees the change at
    /// once, without re-authenticating.
    pub fn refresh(&mut self, authz: Authorization) {
        for s in self.map.values_mut() {
            if s.account == Some(authz.account) {
                s.caps = authz.caps.clone();
                s.su = authz.su;
            }
        }
    }

    /// Attach a connection to the character its bare commands will drive.
    fn attach(&mut self, id: ConnectionId, character: EntityId) {
        if let Some(s) = self.map.get_mut(&id) {
            s.character = Some(character);
        }
    }

    /// Build the audience index the action layer's resolver consumes.
    pub fn audience_index(&self, world: &World) -> Actors {
        let mut actors = Actors::default();
        for (&id, session) in &self.map {
            if let Some(character) = session.character {
                actors.bind(id, resolve_actor(world, character));
            }
        }
        actors
    }

    pub fn credentials(
        &mut self,
        id: ConnectionId,
        request: CredentialRequest,
        ops: &mut Vec<AccountOp>,
        emit: &mut impl FnMut(Outgoing),
    ) {
        let limits = self.credential_limits;
        let kind = match &request {
            CredentialRequest::Login { .. } => CredentialKind::Login,
            CredentialRequest::ChangePassword { .. } => CredentialKind::ChangePassword,
            CredentialRequest::SetFirstPassword { .. } => CredentialKind::SetFirstPassword,
        };
        if !self.is_live(id) {
            return;
        }
        if self.is_pending(id) {
            credential_reply(
                id,
                kind,
                false,
                "A credential operation is already pending.",
                emit,
            );
            return;
        }
        if !self.may_carry_secrets(id) {
            credential_reply(
                id,
                kind,
                false,
                "This connection cannot carry secrets.",
                emit,
            );
            return;
        }

        match request {
            CredentialRequest::Login { username, password } => {
                let username = match username.parse::<Username>() {
                    Ok(username) => username,
                    Err(invalid) => {
                        credential_reply(id, kind, false, &invalid.to_string(), emit);
                        return;
                    }
                };
                if password.len_bytes() > limits.password_bytes {
                    credential_reply(
                        id,
                        kind,
                        false,
                        "Password exceeds the configured limit.",
                        emit,
                    );
                    return;
                }
                self.begin_auth(
                    id,
                    username,
                    Some(password.expose()),
                    AccountResponse::Credential(kind),
                    ops,
                );
            }
            CredentialRequest::ChangePassword {
                current_password,
                new_password,
            } => {
                if current_password.len_bytes() > limits.password_bytes
                    || new_password.len_bytes() > limits.password_bytes
                {
                    credential_reply(
                        id,
                        kind,
                        false,
                        "Password exceeds the configured limit.",
                        emit,
                    );
                    return;
                }
                let Some(account) = self.map.get(&id).and_then(|session| session.account) else {
                    credential_reply(
                        id,
                        kind,
                        false,
                        "Log in before changing your password.",
                        emit,
                    );
                    return;
                };
                if let Some(session) = self.map.get_mut(&id) {
                    session.pending_auth = true;
                }
                ops.push(AccountOp::SetPassword {
                    conn: id,
                    account,
                    old: current_password.expose(),
                    new: new_password.expose(),
                    response: AccountResponse::Credential(kind),
                });
            }
            CredentialRequest::SetFirstPassword { new_password } => {
                if new_password.len_bytes() > limits.password_bytes {
                    credential_reply(
                        id,
                        kind,
                        false,
                        "Password exceeds the configured limit.",
                        emit,
                    );
                    return;
                }
                let Some(account) = self.map.get(&id).and_then(|session| session.account) else {
                    credential_reply(id, kind, false, "Log in before setting a password.", emit);
                    return;
                };
                if let Some(session) = self.map.get_mut(&id) {
                    session.pending_auth = true;
                }
                ops.push(AccountOp::SetFirstPassword {
                    conn: id,
                    account,
                    new: new_password.expose(),
                    response: AccountResponse::Credential(kind),
                });
            }
        }
    }

    /// Handle one `@`-namespaced account command (the leading `@` already stripped).
    /// Sync verbs (`@quit`/`@who`/`@help`/`@play`/`@quell`) act inline; the async
    /// account verbs push an [`AccountOp`] into `ops` for the account task and their
    /// confirmation returns later as an outcome. Returns whether the floor recognized
    /// the verb; an unrecognized one returns `false` for the caller to route onward.
    pub fn account_command(
        &mut self,
        id: ConnectionId,
        rest: &str,
        world: &World,
        choose_actor: ChooseActor,
        ops: &mut Vec<AccountOp>,
        emit: &mut impl FnMut(Outgoing),
    ) -> bool {
        let limits = self.credential_limits;
        let mut parts = rest.split_whitespace();
        let verb = parts.next().unwrap_or("");
        match verb {
            "quit" => {
                feedback(id, "Goodbye.", emit);
                emit(Outgoing::close(id));
            }
            "who" => {
                feedback(
                    id,
                    &format!("{} connection(s) online.", self.online_count()),
                    emit,
                );
            }
            "help" => {
                feedback(
                    id,
                    "Commands: @play, @operator, @login, @password, @bootstrap-password, \
                     @account, @grant, @revoke, @quell, @quit, @who, @help.",
                    emit,
                );
            }
            "play" => self.play(id, world, choose_actor, emit),
            "operator" => self.operator(id, ops, emit),
            "login" => {
                let username = parts.next().unwrap_or("");
                let password = parts.next();
                self.login(id, username, password, limits, ops, emit);
            }
            "password" | "pw" => {
                let old = parts.next();
                let new = parts.next();
                self.change_password(id, old, new, limits, ops, emit);
            }
            "bootstrap-password" => self.set_first_password(id, parts.next(), limits, ops, emit),
            "account" => {
                let sub = parts.next().unwrap_or("");
                let username = parts.next().unwrap_or("");
                let password = parts.next();
                self.account_admin(id, sub, username, password, ops, emit);
            }
            "grant" => {
                let username = parts.next().unwrap_or("");
                let cap = parts.next().unwrap_or("");
                self.grant_cap(id, username, cap, true, ops, emit);
            }
            "revoke" => {
                let username = parts.next().unwrap_or("");
                let cap = parts.next().unwrap_or("");
                self.grant_cap(id, username, cap, false, ops, emit);
            }
            "quell" => self.quell(id, emit),
            _ => return false,
        }
        true
    }

    /// Mark the connection pending and raise an authenticate op. `password` is `None`
    /// only for the loopback `@operator` bootstrap; `@login` always carries one.
    fn begin_auth(
        &mut self,
        id: ConnectionId,
        username: Username,
        password: Option<String>,
        response: AccountResponse,
        ops: &mut Vec<AccountOp>,
    ) {
        if let Some(s) = self.map.get_mut(&id) {
            s.pending_auth = true;
        }
        ops.push(AccountOp::Authenticate {
            conn: id,
            username,
            password,
            response,
        });
    }

    /// `@operator`: raw-TCP loopback elevation to the bootstrap superuser.
    fn operator(
        &mut self,
        id: ConnectionId,
        ops: &mut Vec<AccountOp>,
        emit: &mut impl FnMut(Outgoing),
    ) {
        if !self.may_bootstrap_operator(id) {
            feedback(id, "Operator elevation requires local raw TCP.", emit);
            return;
        }
        self.begin_auth(id, operator_username(), None, AccountResponse::Event, ops);
    }

    /// `@login <username> <password>`: authenticate as `username`, verified against
    /// the stored credential by the account task. This inline compatibility form
    /// is available only on local raw TCP.
    fn login(
        &mut self,
        id: ConnectionId,
        username: &str,
        password: Option<&str>,
        limits: CredentialLimits,
        ops: &mut Vec<AccountOp>,
        emit: &mut impl FnMut(Outgoing),
    ) {
        if username.is_empty() || password.is_none() {
            feedback(id, "Log in: @login <username> <password>.", emit);
            return;
        }
        if !self.may_carry_inline_secrets(id) {
            feedback(id, "Use a private credential form for browser login.", emit);
            return;
        }
        let password = password.expect("checked above");
        let Some(username) = parse_username(id, username, emit) else {
            return;
        };
        if !valid_password(password, limits) {
            feedback(id, "Password exceeds the configured limit.", emit);
            return;
        }
        self.begin_auth(
            id,
            username,
            Some(password.to_string()),
            AccountResponse::Event,
            ops,
        );
    }

    /// `@password <old> <new>` (alias `@pw`): change the password on this connection's
    /// own account. Requires an authenticated connection; the account task verifies
    /// `old` against the stored credential before hashing and storing `new`. Not
    /// operator-gated: an account changes its own password.
    fn change_password(
        &mut self,
        id: ConnectionId,
        old: Option<&str>,
        new: Option<&str>,
        limits: CredentialLimits,
        ops: &mut Vec<AccountOp>,
        emit: &mut impl FnMut(Outgoing),
    ) {
        let (Some(old), Some(new)) = (old, new) else {
            feedback(id, "Change your password: @password <old> <new>.", emit);
            return;
        };
        if !self.may_carry_inline_secrets(id) {
            feedback(
                id,
                "Use a private credential form for browser password changes.",
                emit,
            );
            return;
        }
        if !valid_password(old, limits) || !valid_password(new, limits) {
            feedback(id, "Password exceeds the configured limit.", emit);
            return;
        }
        let Some(account) = self.map.get(&id).and_then(|s| s.account) else {
            feedback(id, "Log in before changing your password.", emit);
            return;
        };
        if let Some(session) = self.map.get_mut(&id) {
            session.pending_auth = true;
        }
        ops.push(AccountOp::SetPassword {
            conn: id,
            account,
            old: old.to_string(),
            new: new.to_string(),
            response: AccountResponse::Event,
        });
    }

    fn set_first_password(
        &mut self,
        id: ConnectionId,
        new: Option<&str>,
        limits: CredentialLimits,
        ops: &mut Vec<AccountOp>,
        emit: &mut impl FnMut(Outgoing),
    ) {
        let Some(new) = new else {
            feedback(
                id,
                "Set the first password: @bootstrap-password <new>.",
                emit,
            );
            return;
        };
        if !self.may_carry_inline_secrets(id) {
            feedback(
                id,
                "Use a private credential form for password changes.",
                emit,
            );
            return;
        }
        if !valid_password(new, limits) {
            feedback(id, "Password exceeds the configured limit.", emit);
            return;
        }
        let Some(account) = self.map.get(&id).and_then(|session| session.account) else {
            feedback(id, "Log in before setting a password.", emit);
            return;
        };
        if let Some(session) = self.map.get_mut(&id) {
            session.pending_auth = true;
        }
        ops.push(AccountOp::SetFirstPassword {
            conn: id,
            account,
            new: new.to_string(),
            response: AccountResponse::Event,
        });
    }

    /// `@account new <username> <password>`: create an account with a password
    /// (hashed by the account task). Operator-only.
    fn account_admin(
        &mut self,
        id: ConnectionId,
        sub: &str,
        username: &str,
        password: Option<&str>,
        ops: &mut Vec<AccountOp>,
        emit: &mut impl FnMut(Outgoing),
    ) {
        let limits = self.credential_limits;
        if !self.is_operator(id) {
            feedback(id, "Only the operator may administer accounts.", emit);
            return;
        }
        if sub != "new" || username.is_empty() || password.is_none() {
            feedback(id, "Usage: @account new <username> <password>.", emit);
            return;
        }
        if !self.may_carry_inline_secrets(id) {
            feedback(
                id,
                "Account creation with a password requires local raw TCP.",
                emit,
            );
            return;
        }
        let password = password.expect("checked above");
        let Some(username) = parse_username(id, username, emit) else {
            return;
        };
        if !valid_password(password, limits) {
            feedback(id, "Password exceeds the configured limit.", emit);
            return;
        }
        ops.push(AccountOp::Create {
            conn: id,
            username,
            password: password.to_string(),
        });
    }

    /// `@grant`/`@revoke <username> <capability>`: add or remove a capability on an
    /// account. Operator-only, raising a grant op (the account task validates the
    /// capability name against the vocabulary and refreshes an online target).
    fn grant_cap(
        &mut self,
        id: ConnectionId,
        username: &str,
        cap: &str,
        add: bool,
        ops: &mut Vec<AccountOp>,
        emit: &mut impl FnMut(Outgoing),
    ) {
        if !self.is_operator(id) {
            let action = if add { "grant" } else { "revoke" };
            feedback(
                id,
                &format!("Only the operator may {action} capabilities."),
                emit,
            );
            return;
        }
        if username.is_empty() || cap.is_empty() {
            let verb = if add { "@grant" } else { "@revoke" };
            feedback(id, &format!("Usage: {verb} <username> <capability>."), emit);
            return;
        }
        let Some(target) = parse_username(id, username, emit) else {
            return;
        };
        ops.push(AccountOp::Grant {
            conn: id,
            target,
            cap: cap.to_string(),
            add,
        });
    }

    /// Whether this connection acts with superuser in force. Reads the same verdict a
    /// gate would, so a quelled operator is refused (quell means "act as a normal
    /// player"), consistent with the gate check.
    fn is_operator(&self, id: ConnectionId) -> bool {
        self.verdict_of(id).is_su()
    }

    /// `@quell`: toggle superuser suppression for this connection. Per connection and
    /// ephemeral, so a fresh connection always starts with its authority live.
    fn quell(&mut self, id: ConnectionId, emit: &mut impl FnMut(Outgoing)) {
        if let Some(s) = self.map.get_mut(&id) {
            s.quelled = !s.quelled;
            let msg = if s.quelled {
                "Superuser suppressed for this connection. @quell again to restore."
            } else {
                "Superuser restored for this connection."
            };
            feedback(id, msg, emit);
        }
    }

    /// `@play`: attach this connection to an actor so its bare commands have
    /// something to act through. Which actor is the app's policy, injected as
    /// `choose_actor`; the floor records the attachment and renders the confirmation.
    fn play(
        &mut self,
        id: ConnectionId,
        world: &World,
        choose_actor: ChooseActor,
        emit: &mut impl FnMut(Outgoing),
    ) {
        let account = self.map.get(&id).and_then(|session| session.account);
        match choose_actor(world, account) {
            Some(actor) => {
                self.attach(id, actor);
                let name =
                    musce_action::actor_name(world, actor).unwrap_or_else(|| "someone".into());
                feedback(id, &format!("You are now {name}."), emit);
            }
            None => feedback(id, "There is no character to play yet.", emit),
        }
    }
}

/// Parse a login name here, the one synchronous place that can tell the connection
/// the rule; past the floor only a [`Username`] travels.
fn parse_username(
    id: ConnectionId,
    text: &str,
    emit: &mut impl FnMut(Outgoing),
) -> Option<Username> {
    match text.parse::<Username>() {
        Ok(username) => Some(username),
        Err(invalid) => {
            feedback(id, &invalid.to_string(), emit);
            None
        }
    }
}

fn valid_password(password: &str, limits: CredentialLimits) -> bool {
    password.len() <= limits.password_bytes
}

fn credential_reply(
    id: ConnectionId,
    operation: CredentialKind,
    accepted: bool,
    message: &str,
    emit: &mut impl FnMut(Outgoing),
) {
    emit(Outgoing::server(
        id,
        ServerMsg::Credentials(CredentialReply {
            operation,
            accepted,
            message: message.to_string(),
        }),
    ));
}

fn feedback(id: ConnectionId, text: &str, emit: &mut impl FnMut(Outgoing)) {
    emit(Outgoing::event(id, EventKind::Feedback, text));
}

#[cfg(test)]
mod tests;
