//! Account preferences are single words. Apps own their vocabulary and defaults.
use std::collections::BTreeMap;

pub struct Setting<T> {
    key: &'static str,
    default: T,
    help: &'static str,
    parse: fn(&str) -> Option<T>,
    encode: fn(&T) -> String,
}

impl<T> Setting<T> {
    pub const fn new(
        key: &'static str,
        default: T,
        help: &'static str,
        parse: fn(&str) -> Option<T>,
        encode: fn(&T) -> String,
    ) -> Self {
        Self {
            key,
            default,
            help,
            parse,
            encode,
        }
    }
}

pub static SCREENREADER: Setting<bool> = Setting::new(
    "screenreader",
    false,
    "Use a screenreader layout for room descriptions. Choose on or off.",
    |word| match word {
        "on" => Some(true),
        "off" => Some(false),
        _ => None,
    },
    |value| if *value { "on".into() } else { "off".into() },
);

#[derive(Clone)]
pub struct Preference {
    key: &'static str,
    value: Option<String>,
}

impl Preference {
    pub fn key(&self) -> &'static str {
        self.key
    }
    pub fn value(&self) -> Option<&str> {
        self.value.as_deref()
    }
}

type Canonicalize = dyn Fn(&str) -> Option<String> + Send + Sync;

pub struct Definition {
    pub key: &'static str,
    pub help: &'static str,
    default: String,
    canonicalize: Box<Canonicalize>,
}

fn valid_word(word: &str) -> bool {
    !word.is_empty()
        && word.len() <= 256
        && !word.chars().any(|c| c.is_whitespace() || c.is_control())
}

impl Definition {
    pub fn parse(&self, input: &str) -> Option<Preference> {
        if !valid_word(input) {
            return None;
        }
        Some(Preference {
            key: self.key,
            value: Some((self.canonicalize)(input)?),
        })
    }

    pub fn reset(&self) -> Preference {
        Preference {
            key: self.key,
            value: None,
        }
    }

    pub fn describe(&self, settings: &Settings) -> String {
        let key = self.key;
        let saved = settings.saved.get(key);
        if let Some(value) = settings.temporary.get(key) {
            let mut text = format!("{key}: {value} (temporary)");
            if let Some(stored) = saved {
                text.push_str(&format!(", account: {stored}"));
            }
            text
        } else if let Some(value) = saved {
            format!("{key}: {value} (account)")
        } else {
            format!("{key}: {} (default)", self.default)
        }
    }
}

pub struct SettingRegistry(BTreeMap<&'static str, Definition>);

impl Default for SettingRegistry {
    fn default() -> Self {
        let mut registry = Self(BTreeMap::new());
        registry.register(&SCREENREADER);
        registry
    }
}

impl SettingRegistry {
    pub fn register<T: Eq + Sync>(&mut self, setting: &'static Setting<T>) {
        let key = setting.key;
        assert!(
            !key.is_empty()
                && key.len() <= 64
                && key != "reset"
                && key
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_'),
            "invalid setting key {key:?}"
        );
        assert!(!self.0.contains_key(key), "duplicate setting {key}");
        let encode = move |value: &T| {
            let word = (setting.encode)(value);
            (valid_word(&word) && (setting.parse)(&word).as_ref() == Some(value)).then_some(word)
        };
        let default =
            encode(&setting.default).unwrap_or_else(|| panic!("invalid default for {key}"));
        self.0.insert(
            key,
            Definition {
                key,
                help: setting.help,
                default,
                canonicalize: Box::new(move |input| encode(&(setting.parse)(input)?)),
            },
        );
    }

    pub fn get(&self, key: &str) -> Option<&Definition> {
        self.0.get(key)
    }

    pub fn all(&self) -> impl Iterator<Item = &Definition> {
        self.0.values()
    }
}

#[derive(Default)]
pub struct Settings {
    temporary: BTreeMap<&'static str, String>,
    saved: BTreeMap<&'static str, String>,
}

impl Settings {
    pub(crate) const EMPTY: Self = Self {
        temporary: BTreeMap::new(),
        saved: BTreeMap::new(),
    };

    pub fn get<T: Clone>(&self, setting: &Setting<T>) -> T {
        match self
            .temporary
            .get(setting.key)
            .or_else(|| self.saved.get(setting.key))
        {
            Some(value) => (setting.parse)(value).expect("validated preference"),
            None => setting.default.clone(),
        }
    }

    pub fn apply_temporary(&mut self, change: &Preference) {
        Self::apply(&mut self.temporary, change);
    }

    pub fn apply_saved(&mut self, change: &Preference) {
        Self::apply(&mut self.saved, change);
    }

    fn apply(values: &mut BTreeMap<&'static str, String>, change: &Preference) {
        if let Some(value) = &change.value {
            values.insert(change.key, value.clone());
        } else {
            values.remove(change.key);
        }
    }

    pub fn clear_temporary(&mut self, key: &str) {
        self.temporary.remove(key);
    }

    pub fn clear_saved(&mut self) {
        self.saved.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[should_panic(expected = "duplicate setting")]
    fn duplicate_keys_are_rejected() {
        SettingRegistry::default().register(&SCREENREADER);
    }

    #[test]
    #[should_panic(expected = "invalid setting key")]
    fn command_words_are_reserved() {
        static RESET: Setting<u8> = Setting::new("reset", 1, "", |s| s.parse().ok(), u8::to_string);
        SettingRegistry::default().register(&RESET);
    }

    #[test]
    #[should_panic(expected = "invalid default")]
    fn the_default_must_round_trip() {
        static BROKEN: Setting<u8> = Setting::new("broken", 1, "", |_| Some(0), u8::to_string);
        SettingRegistry::default().register(&BROKEN);
    }

    #[test]
    fn explicit_choices_survive_a_default_change_until_reset() {
        static OLD: Setting<u8> = Setting::new("count", 1, "", |s| s.parse().ok(), u8::to_string);
        static NEW: Setting<u8> = Setting::new("count", 2, "", |s| s.parse().ok(), u8::to_string);
        let mut registry = SettingRegistry::default();
        registry.register(&OLD);
        let mut settings = Settings::default();
        let definition = registry.get("count").unwrap();
        settings.apply_saved(&definition.parse("1").unwrap());
        assert_eq!(settings.get(&NEW), 1);
        settings.apply_saved(&definition.reset());
        assert_eq!(settings.get(&NEW), 2);
        assert!(definition.parse(&"0".repeat(257)).is_none());
    }
}
