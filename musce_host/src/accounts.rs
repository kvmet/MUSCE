//! The off-thread account task and the ops it serves.
//!
//! Anything that touches the account store runs here, never on the sim thread: the
//! store is async, and credential hashing and verification are CPU-heavy enough
//! (argon2, on a blocking pool) that they must not stall the tick. The sim hands
//! this task an [`AccountOp`] and gets
//! an [`AccountOutcome`] back, which it applies against session state and feeds to
//! the connection. This is the account analogue of the cold-content task. See
//! `docs/architecture/authorization.md`.

use std::panic::{catch_unwind, resume_unwind};
use std::sync::Arc;

use musce_action::{CapRegistry, CapSet, Preference};
use musce_auth::{Account, AccountId, AccountStatus, Credential, Username, generate_password};
use musce_core::Json;
use musce_persistence::{AccountStore, WorldStore};
use musce_proto::{ConnectionId, CredentialKind, Secret};
use tokio::sync::mpsc::Receiver;

/// The username of the account seeded when the store holds no superuser.
pub(crate) fn operator_username() -> Username {
    "operator"
        .parse()
        .expect("\"operator\" is a valid username")
}

/// Return the active operator's ID. Only creation yields a password to log.
pub(crate) async fn seed_operator(
    store: &WorldStore,
    max_password_bytes: usize,
) -> Result<(Option<AccountId>, Option<Secret>), Box<dyn std::error::Error + Send + Sync>> {
    let username = operator_username();
    if store.any_superuser().await? {
        let Some(operator) = store.account_by_username(&username).await?.filter(|a| a.su) else {
            return Ok((None, None));
        };
        if operator.credential.is_none() {
            return Err(format!(
                "superuser account \"{username}\" has no password, so no connection can \
                 log in to it; delete its row from the accounts table and the next boot \
                 seeds a new \"{username}\" account"
            )
            .into());
        }
        let id = (operator.status == AccountStatus::Active).then_some(operator.id);
        return Ok((id, None));
    }
    let password = generate_password();
    if password.len() > max_password_bytes {
        return Err(format!(
            "the generated operator password requires {} bytes, but max_password_bytes is {max_password_bytes}",
            password.len()
        )
        .into());
    }
    if !crate::operator_log_enabled() {
        return Err(
            "enable info logging for musce_host to receive the initial operator password".into(),
        );
    }
    let (credential, password) =
        tokio::task::spawn_blocking(move || (Credential::hash(&password), Secret::new(password)))
            .await?;
    let mut operator = Account::new(username);
    operator.su = true;
    operator.credential = Some(credential?);
    store.account_upsert(&operator).await?;
    Ok((Some(operator.id), Some(password)))
}

/// A restricted view of an account handed to the app's login veto: identity and the
/// app's own data, never the credential hash. The app reads `status`/`app_data` to
/// decide admission (approval workflows, region locks) without ever seeing the
/// secret.
pub struct AccountView<'a> {
    pub username: &'a str,
    pub status: AccountStatus,
    pub app_data: &'a Json,
}

/// The app's login veto: `Ok(())` admits, `Err(reason)` refuses (the reason is shown
/// to the connection). It can only *further* restrict an account the engine already
/// admitted; it cannot lift a hard refusal. An app that does not gate logins uses
/// `|_| Ok(())`.
pub type LoginVeto = fn(&AccountView) -> Result<(), String>;

/// An account operation the sim hands to the off-thread task. Each carries the
/// originating connection so the outcome routes back to it.
pub(crate) enum AccountOp {
    /// Authenticate `conn` as `username`, verifying `password` against the stored
    /// credential.
    Authenticate {
        conn: ConnectionId,
        username: Username,
        password: String,
        response: AccountResponse,
    },
    /// Create a new account with the given password (hashed off-thread here).
    Create {
        conn: ConnectionId,
        username: Username,
        password: String,
    },
    SetPreference {
        conn: ConnectionId,
        account: AccountId,
        change: Preference,
    },
    /// Add or remove a capability on an account.
    Grant {
        conn: ConnectionId,
        target: Username,
        cap: String,
        add: bool,
    },
    /// Change the password on `account` (the connection's own, self-service). The old
    /// password is verified before the new one is hashed and stored.
    SetPassword {
        conn: ConnectionId,
        account: AccountId,
        old: String,
        new: String,
        response: AccountResponse,
    },
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum AccountResponse {
    Event,
    Credential(CredentialKind),
}

impl AccountOp {
    fn response(&self) -> AccountResponse {
        match self {
            Self::Authenticate { response, .. } | Self::SetPassword { response, .. } => *response,
            Self::Create { .. } | Self::Grant { .. } | Self::SetPreference { .. } => {
                AccountResponse::Event
            }
        }
    }

    pub(crate) fn refused(self, line: impl Into<String>) -> AccountOutcome {
        let response = self.response();
        let conn = match &self {
            Self::Authenticate { conn, .. }
            | Self::SetPreference { conn, .. }
            | Self::Create { conn, .. }
            | Self::Grant { conn, .. }
            | Self::SetPassword { conn, .. } => *conn,
        };
        let effect = match self {
            Self::Authenticate { .. } => AccountEffect::Authentication(None),
            Self::SetPassword { .. } => AccountEffect::ClearPending,
            Self::SetPreference {
                account, change, ..
            } => AccountEffect::Preference(account, change),
            Self::Create { .. } | Self::Grant { .. } => AccountEffect::Feedback,
        };
        AccountOutcome {
            conn,
            line: line.into(),
            effect,
            response,
            accepted: false,
        }
    }
}

/// The resolved authorization to cache in a session: an account's id, its resolved
/// capabilities, and its superuser bit.
pub(crate) struct Authorization {
    pub account: AccountId,
    pub caps: CapSet,
    pub su: bool,
}

pub(crate) struct Login {
    pub authz: Authorization,
    pub preferences: Vec<(String, String)>,
}

/// The session change produced by an account operation.
pub(crate) enum AccountEffect {
    Feedback,
    ClearPending,
    Authentication(Option<Login>),
    Preference(AccountId, Preference),
    Refresh(Authorization),
    /// The connection changed this account's password, which ends the account's
    /// other sessions.
    PasswordChanged(AccountId),
}

/// An account operation's reply and its session effect.
pub(crate) struct AccountOutcome {
    pub conn: ConnectionId,
    pub line: String,
    pub effect: AccountEffect,
    pub response: AccountResponse,
    pub accepted: bool,
}

impl AccountOutcome {
    fn line(conn: ConnectionId, line: impl Into<String>) -> Self {
        Self {
            conn,
            line: line.into(),
            effect: AccountEffect::Feedback,
            response: AccountResponse::Event,
            accepted: true,
        }
    }

    fn failed(conn: ConnectionId, line: impl Into<String>) -> Self {
        Self {
            accepted: false,
            ..Self::line(conn, line)
        }
    }

    fn rejected(conn: ConnectionId, line: impl Into<String>) -> Self {
        Self {
            conn,
            line: line.into(),
            effect: AccountEffect::ClearPending,
            response: AccountResponse::Event,
            accepted: false,
        }
    }

    fn refused(conn: ConnectionId, line: impl Into<String>) -> Self {
        Self {
            conn,
            line: line.into(),
            effect: AccountEffect::Authentication(None),
            response: AccountResponse::Event,
            accepted: false,
        }
    }
}

/// Serve account ops until the sim drops the sender. Holds its own store clone (a
/// pooled handle), the app's capability registry (to resolve grant names to a
/// `CapSet`), and the app's login veto.
pub(crate) async fn account_task(
    store: WorldStore,
    caps: Arc<CapRegistry>,
    veto: LoginVeto,
    mut ops: Receiver<AccountOp>,
    outcomes: crossbeam_channel::Sender<AccountOutcome>,
) {
    let mut veto_panic = None;
    while let Some(op) = ops.recv().await {
        let response = op.response();
        let mut outcome = match op {
            AccountOp::Authenticate { conn, .. } if veto_panic.is_some() => {
                AccountOutcome::refused(conn, "Authentication failed.")
            }
            AccountOp::Authenticate {
                conn,
                username,
                password,
                ..
            } => {
                let check_login = |view: &AccountView| {
                    catch_unwind(|| veto(view)).unwrap_or_else(|panic| {
                        ops.close();
                        veto_panic = Some(panic);
                        Err("Authentication failed.".into())
                    })
                };
                authenticate(&store, &caps, check_login, conn, username, password).await
            }
            AccountOp::Create {
                conn,
                username,
                password,
            } => create(&store, conn, username, password).await,
            AccountOp::SetPreference {
                conn,
                account,
                change,
            } => {
                let result = store
                    .set_preference(&account, change.key(), change.value())
                    .await;
                let line = match &result {
                    Ok(()) => match change.value() {
                        Some(value) => format!("Saved {}: {value}.", change.key()),
                        None => format!("Reset {} to the default.", change.key()),
                    },
                    Err(error) => {
                        tracing::error!(%account, key = change.key(), %error, "preference write failed");
                        format!("Could not save {}.", change.key())
                    }
                };
                AccountOutcome {
                    conn,
                    line,
                    accepted: result.is_ok(),
                    effect: AccountEffect::Preference(account, change),
                    response: AccountResponse::Event,
                }
            }
            AccountOp::Grant {
                conn,
                target,
                cap,
                add,
            } => mutate(&store, &caps, conn, target, cap, add).await,
            AccountOp::SetPassword {
                conn,
                account,
                old,
                new,
                ..
            } => set_password(&store, conn, account, old, new).await,
        };
        outcome.response = response;
        // Accepted mutations must finish even after the sim drops its receiver.
        let _ = outcomes.send(outcome);
    }
    if let Some(panic) = veto_panic {
        resume_unwind(panic);
    }
}

/// Resolve an account's grant names to a `CapSet`, logging any the vocabulary no
/// longer defines rather than dropping them silently.
fn resolve_caps(caps: &CapRegistry, account: &Account) -> CapSet {
    let (set, unknown) = caps.resolve_set(&account.caps);
    if !unknown.is_empty() {
        tracing::warn!(
            username = %account.username,
            ?unknown,
            "account holds capability grants the vocabulary no longer defines"
        );
    }
    set
}

async fn authenticate(
    store: &WorldStore,
    caps: &CapRegistry,
    veto: impl FnOnce(&AccountView) -> Result<(), String>,
    conn: ConnectionId,
    username: Username,
    password: String,
) -> AccountOutcome {
    let account = match store.account_by_username(&username).await {
        Ok(Some(a)) => a,
        Ok(None) => {
            return AccountOutcome::refused(conn, format!("No account named \"{username}\"."));
        }
        Err(e) => {
            tracing::error!(error = %e, %username, "account lookup failed");
            return AccountOutcome::refused(conn, "Authentication failed.");
        }
    };

    // Engine hard gate: a disabled account cannot authenticate, ahead of any app
    // policy, and the app veto below cannot lift it.
    if account.status == AccountStatus::Disabled {
        return AccountOutcome::refused(conn, "That account is disabled.");
    }

    // Verified off-thread, so argon2 never runs on the async runtime's core threads.
    let Some(credential) = account.credential.clone() else {
        return AccountOutcome::refused(conn, "That account has no password set.");
    };
    match tokio::task::spawn_blocking(move || credential.verify(&password)).await {
        Ok(Ok(true)) => {}
        Ok(Ok(false)) => return AccountOutcome::refused(conn, "Incorrect password."),
        Ok(Err(e)) => {
            // A fault in the stored hash is never a wrong password: it is
            // logged and refused, not counted as a miss.
            tracing::error!(error = %e, %username, "stored credential is malformed");
            return AccountOutcome::refused(conn, "Authentication failed.");
        }
        Err(e) => {
            tracing::error!(error = %e, %username, "verify task failed");
            return AccountOutcome::refused(conn, "Authentication failed.");
        }
    }

    // App soft veto: may further restrict an otherwise-admitted account.
    let view = AccountView {
        username: account.username.as_str(),
        status: account.status,
        app_data: &account.app_data,
    };
    if let Err(reason) = veto(&view) {
        return AccountOutcome::refused(conn, reason);
    }

    let preferences = match store.preferences(&account.id).await {
        Ok(rows) => rows,
        Err(error) => {
            tracing::error!(%error, %username, "preference lookup failed");
            return AccountOutcome::refused(conn, "Could not load settings. Login failed.");
        }
    };
    let authz = Authorization {
        account: account.id,
        caps: resolve_caps(caps, &account),
        su: account.su,
    };
    AccountOutcome {
        conn,
        line: format!("You are now logged in as {username}."),
        effect: AccountEffect::Authentication(Some(Login { authz, preferences })),
        response: AccountResponse::Event,
        accepted: true,
    }
}

async fn create(
    store: &WorldStore,
    conn: ConnectionId,
    username: Username,
    password: String,
) -> AccountOutcome {
    match store.account_by_username(&username).await {
        Ok(Some(_)) => {
            return AccountOutcome::failed(
                conn,
                format!("An account named \"{username}\" already exists."),
            );
        }
        Ok(None) => {}
        Err(e) => {
            tracing::error!(error = %e, %username, "account lookup failed");
            return AccountOutcome::failed(conn, "Could not create the account.");
        }
    }
    // Hash off-thread, like verification: argon2 is deliberately slow.
    let credential = match tokio::task::spawn_blocking(move || Credential::hash(&password)).await {
        Ok(Ok(c)) => c,
        Ok(Err(e)) => {
            tracing::error!(error = %e, %username, "password hashing failed");
            return AccountOutcome::failed(conn, "Could not create the account.");
        }
        Err(e) => {
            tracing::error!(error = %e, %username, "hash task failed");
            return AccountOutcome::failed(conn, "Could not create the account.");
        }
    };
    let mut account = Account::new(username.clone());
    account.credential = Some(credential);
    if let Err(e) = store.account_upsert(&account).await {
        tracing::error!(error = %e, %username, "account create failed");
        return AccountOutcome::failed(conn, "Could not create the account.");
    }
    AccountOutcome::line(conn, format!("Created account \"{username}\"."))
}

async fn set_password(
    store: &WorldStore,
    conn: ConnectionId,
    account_id: AccountId,
    old: String,
    new: String,
) -> AccountOutcome {
    let mut account = match store.account_by_id(&account_id).await {
        Ok(Some(a)) => a,
        // The session holds an authenticated id no account matches: stale or corrupt
        // state, never an ordinary path. Log and refuse rather than expose it.
        Ok(None) => {
            tracing::error!(%account_id, "password change for an account that no longer exists");
            return AccountOutcome::rejected(conn, "Could not change your password.");
        }
        Err(e) => {
            tracing::error!(error = %e, %account_id, "account lookup failed");
            return AccountOutcome::rejected(conn, "Could not change your password.");
        }
    };

    let Some(credential) = account.credential.clone() else {
        return AccountOutcome::rejected(conn, "This account has no password to change.");
    };

    // Verify the current password off-thread, exactly as login does; a fault in the
    // stored hash is never a wrong password.
    match tokio::task::spawn_blocking(move || credential.verify(&old)).await {
        Ok(Ok(true)) => {}
        Ok(Ok(false)) => return AccountOutcome::rejected(conn, "Incorrect password."),
        Ok(Err(e)) => {
            tracing::error!(error = %e, %account_id, "stored credential is malformed");
            return AccountOutcome::rejected(conn, "Could not change your password.");
        }
        Err(e) => {
            tracing::error!(error = %e, %account_id, "verify task failed");
            return AccountOutcome::rejected(conn, "Could not change your password.");
        }
    }

    // Hash the new password off-thread and persist it. Authorization is unchanged, so
    // no session refresh: existing live sessions keep running under their cached caps.
    let new_credential = match tokio::task::spawn_blocking(move || Credential::hash(&new)).await {
        Ok(Ok(c)) => c,
        Ok(Err(e)) => {
            tracing::error!(error = %e, %account_id, "password hashing failed");
            return AccountOutcome::rejected(conn, "Could not change your password.");
        }
        Err(e) => {
            tracing::error!(error = %e, %account_id, "hash task failed");
            return AccountOutcome::rejected(conn, "Could not change your password.");
        }
    };
    account.credential = Some(new_credential);
    if let Err(e) = store.account_upsert(&account).await {
        tracing::error!(error = %e, %account_id, "password change failed");
        return AccountOutcome::rejected(conn, "Could not change your password.");
    }
    AccountOutcome {
        conn,
        line: "Password changed.".to_string(),
        effect: AccountEffect::PasswordChanged(account_id),
        response: AccountResponse::Event,
        accepted: true,
    }
}

async fn mutate(
    store: &WorldStore,
    caps: &CapRegistry,
    conn: ConnectionId,
    target: Username,
    cap: String,
    add: bool,
) -> AccountOutcome {
    // A grant of a name outside the app's vocabulary is a typo: no gate would check
    // it. A revoke takes any held name, so a grant that outlived its capability can
    // be removed.
    if add && caps.resolve(&cap).is_none() {
        return AccountOutcome::failed(conn, format!("There is no capability named \"{cap}\"."));
    }

    let mut account = match store.account_by_username(&target).await {
        Ok(Some(a)) => a,
        Ok(None) => return AccountOutcome::failed(conn, format!("No account named \"{target}\".")),
        Err(e) => {
            tracing::error!(error = %e, username = %target, "account lookup failed");
            return AccountOutcome::failed(conn, "Could not update the account.");
        }
    };

    let changed = if add {
        account.caps.insert(cap.clone())
    } else {
        account.caps.remove(&cap)
    };
    if !changed {
        let state = if add { "already has" } else { "does not have" };
        return AccountOutcome::failed(conn, format!("{target} {state} \"{cap}\"."));
    }

    if let Err(e) = store.account_upsert(&account).await {
        tracing::error!(error = %e, username = %target, "account update failed");
        return AccountOutcome::failed(conn, "Could not update the account.");
    }

    let (verb, prep) = if add {
        ("Granted", "to")
    } else {
        ("Revoked", "from")
    };
    AccountOutcome {
        conn,
        line: format!("{verb} \"{cap}\" {prep} {target}."),
        effect: AccountEffect::Refresh(Authorization {
            account: account.id,
            caps: resolve_caps(caps, &account),
            su: account.su,
        }),
        response: AccountResponse::Event,
        accepted: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use musce_persistence::AccountStore;
    use std::collections::BTreeSet;

    fn name(text: &str) -> Username {
        text.parse().unwrap()
    }

    async fn store() -> WorldStore {
        let s = WorldStore::connect("sqlite::memory:", "test", 1)
            .await
            .unwrap();
        s.accounts_init().await.unwrap();
        s
    }

    fn caps() -> CapRegistry {
        let mut c = CapRegistry::new();
        c.register("build");
        c
    }

    fn admit(_: &AccountView) -> Result<(), String> {
        Ok(())
    }

    #[tokio::test]
    async fn drains_accepted_mutations_after_outcomes_close() {
        let store = store().await;
        let (op_tx, op_rx) = tokio::sync::mpsc::channel(8);
        let (outcome_tx, outcome_rx) = crossbeam_channel::unbounded();
        for username in ["first", "second", "third"] {
            store
                .account_upsert(&Account::new(name(username)))
                .await
                .unwrap();
            op_tx
                .send(AccountOp::Grant {
                    conn: ConnectionId(1),
                    target: name(username),
                    cap: "build".into(),
                    add: true,
                })
                .await
                .unwrap();
        }
        drop(op_tx);
        drop(outcome_rx);
        account_task(store.clone(), Arc::new(caps()), admit, op_rx, outcome_tx).await;
        for username in ["first", "second", "third"] {
            let account = store
                .account_by_username(&name(username))
                .await
                .unwrap()
                .unwrap();
            assert!(account.caps.contains("build"), "{username} was not updated");
        }
    }

    #[test]
    fn saturated_typed_auth_returns_a_typed_refusal_and_clears_pending() {
        let outcome = AccountOp::Authenticate {
            conn: ConnectionId(7),
            username: name("builder"),
            password: "secret".into(),
            response: AccountResponse::Credential(CredentialKind::Login),
        }
        .refused("Authentication service is busy.");
        assert!(!outcome.accepted);
        assert!(matches!(
            outcome.effect,
            AccountEffect::Authentication(None)
        ));
        assert!(matches!(
            outcome.response,
            AccountResponse::Credential(CredentialKind::Login)
        ));
    }

    #[tokio::test]
    async fn veto_panic_refuses_logins_and_drains_accepted_mutations_in_order() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use tokio::sync::mpsc::error::TrySendError;
        use tokio::time::{Duration, timeout};

        static CALLS: AtomicUsize = AtomicUsize::new(0);
        let veto: LoginVeto = |_| {
            CALLS.fetch_add(1, Ordering::Relaxed);
            panic!("veto fault");
        };
        let store = store().await;
        create(&store, ConnectionId(1), name("alice"), "secret".into()).await;
        let builder = Account::new(name("builder"));
        store.account_upsert(&builder).await.unwrap();
        let (ops, pending) = tokio::sync::mpsc::channel(8);
        let (outcomes, replies) = crossbeam_channel::unbounded();
        let login = || AccountOp::Authenticate {
            conn: ConnectionId(1),
            username: name("alice"),
            password: "secret".into(),
            response: AccountResponse::Credential(CredentialKind::Login),
        };
        let grant = |cap: &str, add| AccountOp::Grant {
            conn: ConnectionId(2),
            target: builder.username.clone(),
            cap: cap.into(),
            add,
        };
        for op in [
            login(),
            grant("build", true),
            login(),
            grant("unknown", true),
            grant("build", false),
        ] {
            ops.try_send(op).unwrap();
        }
        // A held permit keeps the drain open until we check admission.
        let permit = ops.reserve().await.unwrap();
        let worker = account_task(store.clone(), Arc::new(caps()), veto, pending, outcomes);
        let task = tokio::spawn(worker);
        timeout(Duration::from_secs(5), ops.closed()).await.unwrap();
        assert!(matches!(
            ops.try_send(login()),
            Err(TrySendError::Closed(_))
        ));
        drop(permit);
        let error = task.await.unwrap_err();
        assert!(
            error.is_panic() && error.to_string().contains("veto fault"),
            "{error}"
        );
        assert_eq!(CALLS.load(Ordering::Relaxed), 1);

        let mut replies = replies.into_iter();
        let refused = |out: AccountOutcome| {
            assert!(!out.accepted);
            assert!(matches!(out.effect, AccountEffect::Authentication(None)));
            assert!(matches!(
                out.response,
                AccountResponse::Credential(CredentialKind::Login)
            ));
        };
        let refreshed = |out: AccountOutcome, count| {
            assert!(out.accepted, "{}", out.line);
            let AccountEffect::Refresh(authz) = out.effect else {
                panic!("missing refresh")
            };
            assert_eq!(authz.caps.len(), count);
        };
        refused(replies.next().unwrap());
        refreshed(replies.next().unwrap(), 1);
        refused(replies.next().unwrap());
        let invalid = replies.next().unwrap();
        assert!(!invalid.accepted && invalid.line.contains("no capability"));
        refreshed(replies.next().unwrap(), 0);
        assert!(replies.next().is_none());
        let builder = store.account_by_id(&builder.id).await.unwrap().unwrap();
        assert!(builder.caps.is_empty());
    }

    #[tokio::test]
    async fn authenticate_binds_a_known_account_with_resolved_caps() {
        let store = store().await;
        create(&store, ConnectionId(1), name("builder"), "secret".into()).await;
        let mut acc = store
            .account_by_username(&name("builder"))
            .await
            .unwrap()
            .unwrap();
        acc.caps.insert("build".into());
        store.account_upsert(&acc).await.unwrap();
        store
            .set_preference(&acc.id, "screenreader", Some("on"))
            .await
            .unwrap();

        let out = authenticate(
            &store,
            &caps(),
            admit,
            ConnectionId(1),
            name("builder"),
            "secret".into(),
        )
        .await;
        let AccountEffect::Authentication(Some(Login { authz, preferences })) = out.effect else {
            panic!("a known account authenticates")
        };
        assert_eq!(preferences, [("screenreader".into(), "on".into())]);
        assert_eq!(authz.account, acc.id);
        assert!(!authz.su);
        assert_eq!(authz.caps.len(), 1, "the build grant resolved");
    }

    #[tokio::test]
    async fn first_seed_stores_a_credential_for_the_returned_password() {
        let store = store().await;
        let username = operator_username();
        let logging = crate::tests::enable_operator_log();
        let error = seed_operator(&store, 31).await.unwrap_err().to_string();
        assert!(error.contains("max_password_bytes"), "{error}");
        let unseeded = store.account_by_username(&username).await.unwrap();
        assert!(unseeded.is_none());
        let (id, password) = seed_operator(&store, 32).await.unwrap();
        let password = password
            .expect("a store with no superuser is seeded")
            .expose();
        assert_eq!(password.len(), 32);
        assert!(password.bytes().all(|byte| byte.is_ascii_hexdigit()));
        let operator = store.account_by_username(&username).await.unwrap().unwrap();
        assert_eq!(id, Some(operator.id));
        assert!(operator.su);
        let login = authenticate(
            &store,
            &caps(),
            admit,
            ConnectionId(1),
            username.clone(),
            password,
        )
        .await;
        assert!(login.accepted, "{}", login.line);

        drop(logging);
        let (id, password) = seed_operator(&store, 31).await.unwrap();
        assert_eq!(id, Some(operator.id));
        assert!(password.is_none());
        let unchanged = store.account_by_username(&username).await.unwrap().unwrap();
        assert_eq!(
            unchanged, operator,
            "a second boot leaves the operator as stored"
        );
    }

    #[tokio::test]
    async fn seed_refuses_a_superuser_no_connection_can_log_in_to() {
        let store = store().await;
        let mut stranded = Account::new(operator_username());
        stranded.su = true;
        store.account_upsert(&stranded).await.unwrap();

        let error = seed_operator(&store, 32).await.unwrap_err().to_string();
        assert!(error.contains("\"operator\" has no password"), "{error}");
        assert!(error.contains("delete its row"), "{error}");
        let stored = store
            .account_by_username(&operator_username())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(stored, stranded, "the stored account is not rewritten");
    }

    #[tokio::test]
    async fn create_hashes_a_password_and_login_verifies_it() {
        let store = store().await;
        create(&store, ConnectionId(1), name("alice"), "hunter2".into()).await;

        // The correct password binds.
        let ok = authenticate(
            &store,
            &caps(),
            admit,
            ConnectionId(1),
            name("alice"),
            "hunter2".into(),
        )
        .await;
        assert!(
            matches!(ok.effect, AccountEffect::Authentication(Some(_))),
            "the right password authenticates"
        );

        // The wrong password is a clean refusal, not an error.
        let bad = authenticate(
            &store,
            &caps(),
            admit,
            ConnectionId(1),
            name("alice"),
            "nope".into(),
        )
        .await;
        assert!(matches!(bad.effect, AccountEffect::Authentication(None)));
        assert!(bad.line.contains("Incorrect password"));
    }

    #[tokio::test]
    async fn password_login_refused_when_no_credential_is_set() {
        let store = store().await;
        store
            .account_upsert(&Account::new(name("noword")))
            .await
            .unwrap();
        let out = authenticate(
            &store,
            &caps(),
            admit,
            ConnectionId(1),
            name("noword"),
            "x".into(),
        )
        .await;
        assert!(matches!(out.effect, AccountEffect::Authentication(None)));
        assert!(out.line.contains("no password set"));
    }

    #[tokio::test]
    async fn authenticate_refuses_an_unknown_account() {
        let out = authenticate(
            &store().await,
            &caps(),
            admit,
            ConnectionId(1),
            name("ghost"),
            "secret".into(),
        )
        .await;
        assert!(matches!(out.effect, AccountEffect::Authentication(None)));
        assert!(out.line.contains("No account"));
    }

    #[tokio::test]
    async fn engine_gate_refuses_a_disabled_account_before_the_veto() {
        let store = store().await;
        let mut acc = Account::new(name("banned"));
        acc.status = AccountStatus::Disabled;
        store.account_upsert(&acc).await.unwrap();

        // A veto that would admit anything still never runs: the hard gate is first.
        let out = authenticate(
            &store,
            &caps(),
            admit,
            ConnectionId(1),
            name("banned"),
            "secret".into(),
        )
        .await;
        assert!(matches!(out.effect, AccountEffect::Authentication(None)));
        assert!(out.line.contains("disabled"));
    }

    #[tokio::test]
    async fn app_veto_can_refuse_an_active_account() {
        fn deny(_: &AccountView) -> Result<(), String> {
            Err("pending approval".into())
        }
        let store = store().await;
        create(&store, ConnectionId(1), name("newbie"), "secret".into()).await;

        let out = authenticate(
            &store,
            &caps(),
            deny,
            ConnectionId(1),
            name("newbie"),
            "secret".into(),
        )
        .await;
        assert!(matches!(out.effect, AccountEffect::Authentication(None)));
        assert!(out.line.contains("pending approval"));
    }

    #[tokio::test]
    async fn set_password_changes_the_credential_when_the_old_one_matches() {
        let store = store().await;
        create(&store, ConnectionId(1), name("alice"), "old-pw".into()).await;
        let id = store
            .account_by_username(&name("alice"))
            .await
            .unwrap()
            .unwrap()
            .id;

        let out = set_password(
            &store,
            ConnectionId(1),
            id,
            "old-pw".into(),
            "new-pw".into(),
        )
        .await;
        assert!(out.line.contains("Password changed"));

        // The new password now authenticates and the old one no longer does.
        let with_new = authenticate(
            &store,
            &caps(),
            admit,
            ConnectionId(1),
            name("alice"),
            "new-pw".into(),
        )
        .await;
        assert!(
            matches!(with_new.effect, AccountEffect::Authentication(Some(_))),
            "the new password works"
        );

        let with_old = authenticate(
            &store,
            &caps(),
            admit,
            ConnectionId(1),
            name("alice"),
            "old-pw".into(),
        )
        .await;
        assert!(
            matches!(with_old.effect, AccountEffect::Authentication(None)),
            "the old password is dead"
        );
    }

    #[tokio::test]
    async fn set_password_refuses_a_wrong_old_password() {
        let store = store().await;
        create(&store, ConnectionId(1), name("alice"), "old-pw".into()).await;
        let id = store
            .account_by_username(&name("alice"))
            .await
            .unwrap()
            .unwrap()
            .id;

        let out = set_password(&store, ConnectionId(1), id, "wrong".into(), "new-pw".into()).await;
        assert!(out.line.contains("Incorrect password"));

        // The password is unchanged: the original still authenticates.
        let still = authenticate(
            &store,
            &caps(),
            admit,
            ConnectionId(1),
            name("alice"),
            "old-pw".into(),
        )
        .await;
        assert!(
            matches!(still.effect, AccountEffect::Authentication(Some(_))),
            "a failed change is a no-op"
        );
    }

    #[tokio::test]
    async fn set_password_refuses_a_passwordless_account() {
        let store = store().await;
        let acc = Account::new(name("noword"));
        store.account_upsert(&acc).await.unwrap();

        let out = set_password(
            &store,
            ConnectionId(1),
            acc.id,
            "anything".into(),
            "new-pw".into(),
        )
        .await;
        assert!(out.line.contains("no password to change"));
    }

    #[tokio::test]
    async fn grant_persists_and_refreshes() {
        let store = store().await;
        store
            .account_upsert(&Account::new(name("builder")))
            .await
            .unwrap();

        let out = mutate(
            &store,
            &caps(),
            ConnectionId(1),
            name("builder"),
            "build".into(),
            true,
        )
        .await;
        let AccountEffect::Refresh(authz) = out.effect else {
            panic!("a grant refreshes the target")
        };
        assert_eq!(authz.caps.len(), 1);

        // It is durable: a re-fetch holds the grant.
        let back = store
            .account_by_username(&name("builder"))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(back.caps, BTreeSet::from(["build".to_string()]));
    }

    #[tokio::test]
    async fn grant_of_an_unknown_capability_is_refused() {
        let store = store().await;
        store
            .account_upsert(&Account::new(name("builder")))
            .await
            .unwrap();

        let out = mutate(
            &store,
            &caps(),
            ConnectionId(1),
            name("builder"),
            "nonesuch".into(),
            true,
        )
        .await;
        assert!(
            matches!(out.effect, AccountEffect::Feedback),
            "an unknown cap is never persisted"
        );
        assert!(out.line.contains("no capability"));
    }

    #[tokio::test]
    async fn revoke_removes_a_grant_the_vocabulary_does_not_define() {
        let store = store().await;
        let mut account = Account::new(name("builder"));
        account.caps.insert("retired".into());
        store.account_upsert(&account).await.unwrap();

        let out = mutate(
            &store,
            &caps(),
            ConnectionId(1),
            name("builder"),
            "retired".into(),
            false,
        )
        .await;
        assert!(out.accepted, "{}", out.line);
        let back = store
            .account_by_username(&name("builder"))
            .await
            .unwrap()
            .unwrap();
        assert!(back.caps.is_empty());
    }

    #[tokio::test]
    async fn create_and_grant_failures_are_not_accepted() {
        let store = store().await;
        let created = create(&store, ConnectionId(1), name("alice"), "hunter2".into()).await;
        assert!(created.accepted);
        let duplicate = create(&store, ConnectionId(1), name("alice"), "other".into()).await;
        assert!(!duplicate.accepted, "{}", duplicate.line);
        assert!(matches!(duplicate.effect, AccountEffect::Feedback));

        for (target, cap, add) in [
            ("alice", "nonesuch", true),
            ("ghost", "build", true),
            ("alice", "build", false),
        ] {
            let out = mutate(
                &store,
                &caps(),
                ConnectionId(1),
                name(target),
                cap.into(),
                add,
            )
            .await;
            assert!(!out.accepted, "{}", out.line);
            assert!(matches!(out.effect, AccountEffect::Feedback));
        }
        let granted = mutate(
            &store,
            &caps(),
            ConnectionId(1),
            name("alice"),
            "build".into(),
            true,
        )
        .await;
        assert!(granted.accepted);
        let repeated = mutate(
            &store,
            &caps(),
            ConnectionId(1),
            name("alice"),
            "build".into(),
            true,
        )
        .await;
        assert!(!repeated.accepted, "{}", repeated.line);
    }

    /// A store whose account writes fail, for the create failure after hashing.
    #[tokio::test]
    async fn create_reports_a_failed_write_as_not_accepted() {
        let path =
            std::env::temp_dir().join(format!("musce-host-create-{}.sqlite", std::process::id()));
        let writable = WorldStore::connect(&format!("sqlite://{}", path.display()), "test", 1)
            .await
            .unwrap();
        writable.accounts_init().await.unwrap();
        let readonly =
            WorldStore::connect(&format!("sqlite://{}?mode=ro", path.display()), "test", 1)
                .await
                .unwrap();
        let out = create(&readonly, ConnectionId(1), name("alice"), "hunter2".into()).await;
        std::fs::remove_file(&path).unwrap();
        assert!(!out.accepted, "{}", out.line);
        assert_eq!(out.line, "Could not create the account.");
    }
}
