//! A token or code that must not be shown, logged or passed as an argument.

use std::fmt;

use serde::{Deserialize, Serialize};

/// Longest token taken; GitHub's have up to a few hundred characters.
const MAX_LEN: usize = 4096;

/// A secret. Its text comes out only through [`Secret::expose`].
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Secret(String);

impl Secret {
    /// Takes only the characters of a bearer token (RFC 6750), so that it can
    /// never end a line or a quoted string of curl's config.
    pub fn new(text: String) -> Option<Self> {
        let allowed = |b: u8| b.is_ascii_alphanumeric() || b"-._~+/=".contains(&b);
        (!text.is_empty() && text.len() <= MAX_LEN && text.bytes().all(allowed))
            .then_some(Self(text))
    }

    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(..)")
    }
}

impl TryFrom<String> for Secret {
    type Error = &'static str;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        // The message must not repeat the text.
        Self::new(text).ok_or("not a token")
    }
}

impl From<Secret> for String {
    fn from(secret: Secret) -> Self {
        secret.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secret_is_never_printed() {
        let secret = Secret::new("ghu_abc".to_owned()).unwrap();
        assert_eq!(format!("{secret:?}"), "Secret(..)");
    }

    #[test]
    fn text_that_could_change_curls_config_is_not_a_secret() {
        for bad in ["", "a\"b", "a\nurl = x", "a\\b", "a b", "é"] {
            assert!(Secret::new(bad.to_owned()).is_none(), "{bad:?}");
        }
        assert!(Secret::new("a".repeat(MAX_LEN + 1)).is_none());
    }

    #[test]
    fn a_bad_secret_in_a_file_is_not_repeated_in_the_error() {
        let err = serde_json::from_str::<Secret>(r#""my token""#).unwrap_err();
        assert!(!err.to_string().contains("my token"), "{err}");
    }
}
