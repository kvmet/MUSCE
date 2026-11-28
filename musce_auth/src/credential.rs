//! Account credentials: an argon2id password hash in PHC string form.
//!
//! argon2 is slow on purpose, so hashing and verifying must run off the sim thread:
//! at a 10 Hz tick one verify would stall every connected player.

use argon2::password_hash::rand_core::{OsRng, RngCore};
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, Salt, SaltString};
use argon2::{ARGON2ID_IDENT, Argon2, MIN_SALT_LEN, Params};

const ARGON2_VERSION: u32 = 19;
const DIGEST_BYTES: usize = 32;

/// A password could not be hashed.
#[derive(Debug)]
pub struct HashError(argon2::password_hash::Error);

impl std::fmt::Display for HashError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "could not hash password: {}", self.0)
    }
}

impl std::error::Error for HashError {}

/// A stored credential is not an argon2id hash this crate can verify. Holds a fixed
/// reason only, so printing it cannot leak any part of the stored string.
#[derive(Debug, PartialEq, Eq)]
pub struct MalformedCredential(&'static str);

impl std::fmt::Display for MalformedCredential {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "malformed credential: {}", self.0)
    }
}

impl std::error::Error for MalformedCredential {}

/// An argon2id PHC string this crate can verify: algorithm, version, cost
/// parameters, salt, and digest are all checked at construction.
#[derive(Clone, PartialEq)]
pub struct Credential(String);

impl std::fmt::Debug for Credential {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Credential(<redacted>)")
    }
}

impl Credential {
    /// Hash `password` with the default cost parameters and a fresh random salt.
    /// CPU-heavy; call off the sim thread.
    pub fn hash(password: &str) -> Result<Self, HashError> {
        let salt = SaltString::generate(&mut OsRng);
        Argon2::default()
            .hash_password(password.as_bytes(), &salt)
            .map(|hash| Credential(hash.to_string()))
            .map_err(HashError)
    }

    /// Accept a stored PHC string only if a later [`verify`](Self::verify) can run
    /// on it. Cheap: parses the string, computes no hash.
    pub fn from_stored(phc: String) -> Result<Self, MalformedCredential> {
        let hash = PasswordHash::new(&phc).map_err(|_| MalformedCredential("not a PHC string"))?;
        if hash.algorithm != ARGON2ID_IDENT {
            return Err(MalformedCredential("algorithm is not argon2id"));
        }
        if hash.version != Some(ARGON2_VERSION) {
            return Err(MalformedCredential("version is not 19"));
        }
        Params::try_from(&hash).map_err(|_| MalformedCredential("invalid cost parameters"))?;
        let salt = hash.salt.ok_or(MalformedCredential("missing salt"))?;
        let mut salt_bytes = [0u8; Salt::MAX_LENGTH];
        let salt_len = salt
            .decode_b64(&mut salt_bytes)
            .map_err(|_| MalformedCredential("salt is not base64"))?
            .len();
        if salt_len < MIN_SALT_LEN {
            return Err(MalformedCredential("salt is too short"));
        }
        let digest = hash.hash.ok_or(MalformedCredential("missing digest"))?;
        if digest.len() != DIGEST_BYTES {
            return Err(MalformedCredential("digest is not 32 bytes"));
        }
        Ok(Credential(phc))
    }

    /// `Ok(true)` when `password` matches, `Ok(false)` when it does not. CPU-heavy;
    /// call off the sim thread.
    pub fn verify(&self, password: &str) -> Result<bool, MalformedCredential> {
        let hash =
            PasswordHash::new(&self.0).map_err(|_| MalformedCredential("not a PHC string"))?;
        match Argon2::default().verify_password(password.as_bytes(), &hash) {
            Ok(()) => Ok(true),
            Err(argon2::password_hash::Error::Password) => Ok(false),
            Err(_) => Err(MalformedCredential("argon2 refused the stored hash")),
        }
    }

    /// The PHC string, for the store column.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

/// A fresh random password: 128 bits from the OS random source as 32 lowercase hex
/// characters, so a whitespace-split command line can carry it.
pub fn generate_password() -> String {
    let mut bytes = [0u8; 16];
    OsRng.fill_bytes(&mut bytes);
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_passwords_are_32_hex_characters_and_differ() {
        let first = generate_password();
        assert_eq!(first.len(), 32);
        assert!(first.bytes().all(|byte| byte.is_ascii_hexdigit()));
        assert_ne!(first, generate_password());
    }

    #[test]
    fn hash_then_verify_roundtrips_through_the_stored_form() {
        let credential = Credential::hash("correct horse battery staple").unwrap();
        let stored = Credential::from_stored(credential.expose().to_owned()).unwrap();
        assert_eq!(stored, credential);
        assert!(stored.verify("correct horse battery staple").unwrap());
    }

    #[test]
    fn wrong_password_is_false_not_error() {
        let credential = Credential::hash("hunter2").unwrap();
        assert!(!credential.verify("hunter3").unwrap());
    }

    #[test]
    fn each_hash_gets_its_own_salt() {
        let a = Credential::hash("same").unwrap();
        let b = Credential::hash("same").unwrap();
        assert_ne!(a.expose(), b.expose());
        assert!(a.verify("same").unwrap());
        assert!(b.verify("same").unwrap());
    }

    #[test]
    fn debug_and_error_text_hide_the_hash() {
        let credential = Credential::hash("password").unwrap();
        let phc = credential.expose();
        let debug = format!("{credential:?}");
        for part in phc.split('$').filter(|part| !part.is_empty()) {
            assert!(!debug.contains(part), "{debug}");
        }
        let digest = phc.rsplit('$').next().unwrap();
        let error = Credential::from_stored(format!("$argon2i${}", &phc[10..])).unwrap_err();
        assert!(!error.to_string().contains(digest), "{error}");
    }

    #[test]
    fn from_stored_rejects_a_prefix_cut_at_any_separator() {
        let phc = Credential::hash("password").unwrap().expose().to_owned();
        let cuts: Vec<usize> = phc.match_indices('$').map(|(i, _)| i).collect();
        assert_eq!(cuts.len(), 5, "{phc}");
        for cut in cuts {
            assert!(
                Credential::from_stored(phc[..cut].to_owned()).is_err(),
                "accepted a hash cut at byte {cut}"
            );
        }
    }

    #[test]
    fn from_stored_rejects_what_verify_cannot_use() {
        let phc = Credential::hash("password").unwrap().expose().to_owned();
        let fields: Vec<&str> = phc.split('$').collect();
        let [_, algorithm, version, params, salt, digest] = fields[..] else {
            panic!("unexpected PHC shape: {phc}");
        };
        assert_eq!((algorithm, version), ("argon2id", "v=19"));
        let rebuilt = |algorithm: &str, version: Option<&str>, params: &str, salt: &str| {
            let version = version.map(|v| format!("${v}")).unwrap_or_default();
            format!("${algorithm}{version}${params}${salt}${digest}")
        };
        assert_eq!(rebuilt(algorithm, Some(version), params, salt), phc);

        // The cut digest may or may not still be canonical base64.
        assert!(Credential::from_stored(phc[..phc.len() - 8].to_owned()).is_err());
        let rejected = [
            ("hunter2".to_owned(), "not a PHC string"),
            (String::new(), "not a PHC string"),
            (
                rebuilt("argon2i", Some(version), params, salt),
                "algorithm is not argon2id",
            ),
            (
                rebuilt("argon2d", Some(version), params, salt),
                "algorithm is not argon2id",
            ),
            (
                rebuilt(algorithm, Some("v=16"), params, salt),
                "version is not 19",
            ),
            (rebuilt(algorithm, None, params, salt), "version is not 19"),
            (
                rebuilt(algorithm, Some(version), "m=1,t=2,p=1", salt),
                "invalid cost parameters",
            ),
            (
                rebuilt(algorithm, Some(version), params, "c2FsdA"),
                "salt is too short",
            ),
            (
                format!("$argon2id$v=19${params}${salt}$AAAAAAAAAAAAAAAAAAAAAA"),
                "digest is not 32 bytes",
            ),
            (
                format!("$scrypt$ln=17,r=8,p=1${salt}${digest}"),
                "algorithm is not argon2id",
            ),
        ];
        for (stored, reason) in rejected {
            assert_eq!(
                Credential::from_stored(stored),
                Err(MalformedCredential(reason))
            );
        }
    }
}
