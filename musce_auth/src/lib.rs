//! Account authentication and identity primitives.
//!
//! Currently: the [`Account`] record (identity, credential, capability names,
//! engine-owned status, opaque app data) and password hashing (see [`password`]).
//! Storage is a separate concern implemented by `musce_persistence`.

mod account;
mod password;

pub use account::{Account, AccountId, AccountStatus, ParseStatusError};
pub use password::{HashError, VerifyError, hash_password, verify_password};
