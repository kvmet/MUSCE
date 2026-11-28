//! Account identity and authentication primitives: the [`Account`] row, the
//! [`Username`] it logs in by, and the [`Credential`] that checks its password.
//! Storage is `musce_persistence`'s concern.

mod account;
mod credential;
mod username;

pub use account::{Account, AccountId, AccountStatus, ParseStatusError};
pub use credential::{Credential, HashError, MalformedCredential, generate_password};
pub use username::{InvalidUsername, Username};
