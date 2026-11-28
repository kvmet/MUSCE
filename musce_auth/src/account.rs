//! The account record: the engine's minimal identity and authorization surface for
//! one account.
//!
//! A plain row: each field's type holds that field's invariant, so any value of
//! [`Account`] is a valid account and callers read and write the fields directly.
//! Everything richer than the engine's floor (approval workflows, subscriber tiers,
//! ban reasons) is the app's, kept in `app_data`.

use std::collections::BTreeSet;

use musce_core::{Map, Value};
use uuid::Uuid;

use crate::{Credential, Username};

/// A stable, opaque account id: a v7 UUID minted at creation and never reused. It
/// is the key, so the login name is free to change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AccountId(Uuid);

impl AccountId {
    /// Mint a fresh id. v7 is time-ordered, so ids sort by creation and index well.
    pub fn generate() -> Self {
        AccountId(Uuid::now_v7())
    }
}

impl std::fmt::Display for AccountId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

impl std::str::FromStr for AccountId {
    type Err = uuid::Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        s.parse::<Uuid>().map(AccountId)
    }
}

/// The engine-owned account status: the one authorization axis the engine enforces
/// itself, because "may this account authenticate at all" is a security floor it
/// cannot delegate to app code. Everything finer-grained is the app's, expressed
/// through its login veto and `app_data`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccountStatus {
    /// May authenticate and hold authority, subject to the app's login veto.
    Active,
    /// The engine hard-refuses authentication. Absolute: the app's veto can further
    /// restrict an `Active` account but cannot lift `Disabled`.
    Disabled,
}

impl AccountStatus {
    /// The stable string form held by the store column; `FromStr` reads it back.
    pub fn as_str(self) -> &'static str {
        match self {
            AccountStatus::Active => "active",
            AccountStatus::Disabled => "disabled",
        }
    }
}

/// A stored status string named no known status: corrupt or forward-version data.
#[derive(Debug)]
pub struct ParseStatusError(String);

impl std::fmt::Display for ParseStatusError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "unknown account status {:?}", self.0)
    }
}

impl std::error::Error for ParseStatusError {}

impl std::str::FromStr for AccountStatus {
    type Err = ParseStatusError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "active" => Ok(AccountStatus::Active),
            "disabled" => Ok(AccountStatus::Disabled),
            other => Err(ParseStatusError(other.to_owned())),
        }
    }
}

/// One account.
#[derive(Clone, Debug, PartialEq)]
pub struct Account {
    pub id: AccountId,
    /// Unique across accounts; the store's unique column enforces it.
    pub username: Username,
    /// `None` for an account with no password: no password login matches it.
    pub credential: Option<Credential>,
    /// Capability names. Resolving a name to the running app's capability id is the
    /// host's job, since only the app knows its vocabulary.
    pub caps: BTreeSet<String>,
    /// Superuser: the engine's authorization bypass. A separate axis from `caps` so
    /// the generic grant path cannot set it.
    pub su: bool,
    pub status: AccountStatus,
    /// App-owned data. The engine stores and returns it and never reads it.
    pub app_data: Value,
}

impl Account {
    /// A fresh account: minted id, not su, `Active`, no credential, no caps, and an
    /// empty `app_data` object.
    pub fn new(username: Username) -> Self {
        Account {
            id: AccountId::generate(),
            username,
            credential: None,
            caps: BTreeSet::new(),
            su: false,
            status: AccountStatus::Active,
            app_data: Value::Object(Map::new()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_starts_active_bare_and_uniquely_identified() {
        let name: Username = "alice".parse().unwrap();
        let a = Account::new(name.clone());
        assert_eq!(a.username, name);
        assert_eq!(a.status, AccountStatus::Active);
        assert!(!a.su);
        assert!(a.credential.is_none());
        assert!(a.caps.is_empty());
        assert_eq!(a.app_data, Value::Object(Map::new()));
        assert_ne!(a.id, Account::new(name).id);
    }

    #[test]
    fn account_id_display_and_parse_roundtrip() {
        let id = AccountId::generate();
        assert_eq!(id.to_string().parse::<AccountId>().unwrap(), id);
        assert!("not-a-uuid".parse::<AccountId>().is_err());
    }

    #[test]
    fn status_string_form_roundtrips() {
        for status in [AccountStatus::Active, AccountStatus::Disabled] {
            assert_eq!(status.as_str().parse::<AccountStatus>().unwrap(), status);
        }
        assert!("bogus".parse::<AccountStatus>().is_err());
    }
}
