//! The login name of an account.

/// A login name: 1 to 32 bytes of `a-z`, `0-9`, `_`, and `-`. One spelling per
/// name, so the store's unique column is the whole uniqueness rule: no two names
/// differ only by case, width, or an invisible character.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Username(String);

/// The text is not a username: empty, longer than [`Username::MAX_BYTES`], or
/// holding a character outside `a-z`, `0-9`, `_`, and `-` after ASCII lowercasing.
#[derive(Debug, PartialEq, Eq)]
pub struct InvalidUsername;

impl std::fmt::Display for InvalidUsername {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Usernames use 1 to {} of the characters a-z, 0-9, _ and -.",
            Username::MAX_BYTES
        )
    }
}

impl std::error::Error for InvalidUsername {}

impl Username {
    pub const MAX_BYTES: usize = 32;

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::str::FromStr for Username {
    type Err = InvalidUsername;

    /// ASCII uppercase folds to lowercase; every other deviation is refused.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let folded = s.to_ascii_lowercase();
        let allowed =
            |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-';
        if (1..=Self::MAX_BYTES).contains(&folded.len()) && folded.bytes().all(allowed) {
            Ok(Username(folded))
        } else {
            Err(InvalidUsername)
        }
    }
}

impl std::fmt::Display for Username {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ascii_case_folds_to_one_spelling() {
        let folded: Username = "Operator".parse().unwrap();
        assert_eq!(folded.as_str(), "operator");
        assert_eq!(folded, "operator".parse().unwrap());
        assert_eq!(folded.to_string(), "operator");
    }

    #[test]
    fn every_allowed_character_and_both_length_bounds_parse() {
        for name in ["a", "a-b_c9", "0", &"x".repeat(Username::MAX_BYTES)] {
            assert_eq!(name.parse::<Username>().unwrap().as_str(), name);
        }
    }

    #[test]
    fn everything_else_is_rejected() {
        let too_long = "x".repeat(Username::MAX_BYTES + 1);
        for name in [
            "",
            too_long.as_str(),
            "two words",
            " lead",
            "trail ",
            "tab\tbed",
            "line\n",
            "bell\u{7}",
            "nul\0",
            "caf\u{e9}",
            "\u{ff21}lice",
            "zero\u{200b}width",
            "dot.name",
            "at@name",
        ] {
            assert_eq!(name.parse::<Username>(), Err(InvalidUsername), "{name:?}");
        }
    }

    #[test]
    fn the_refusal_says_what_is_allowed() {
        assert_eq!(
            InvalidUsername.to_string(),
            "Usernames use 1 to 32 of the characters a-z, 0-9, _ and -."
        );
    }
}
