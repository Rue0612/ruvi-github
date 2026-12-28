//! `[plugin.ruvi-github.config]`.

use serde_json::Value;

/// Longest client id taken; GitHub's have 20 characters.
const MAX_CLIENT_ID: usize = 64;

/// Reads the public id of the user's GitHub App, or says what to fix.
pub fn client_id(config: &Value) -> Result<String, String> {
    let known = |table: &serde_json::Map<String, Value>| {
        table.keys().find(|key| *key != "client_id").cloned()
    };
    if let Some(key) = config.as_object().and_then(known) {
        return Err(format!(
            "ruvi-github: unknown key {key:?} in [plugin.ruvi-github.config]"
        ));
    }
    let Some(id) = config.get("client_id") else {
        return Err(
            "ruvi-github: set client_id in [plugin.ruvi-github.config] (see its README)".to_owned(),
        );
    };
    let allowed = |b: u8| b.is_ascii_alphanumeric() || b == b'.';
    match id.as_str() {
        Some(id) if !id.is_empty() && id.len() <= MAX_CLIENT_ID && id.bytes().all(allowed) => {
            Ok(id.to_owned())
        }
        _ => Err(
            "ruvi-github: client_id is the App's \"Client ID\", such as \"Iv23liAbCdEf\""
                .to_owned(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn the_client_id_is_read() {
        let config = json!({ "client_id": "Iv23liAbCdEf" });
        assert_eq!(client_id(&config).unwrap(), "Iv23liAbCdEf");
    }

    #[test]
    fn a_missing_or_wrong_table_says_what_to_fix() {
        let message = |config| client_id(&config).unwrap_err();
        assert!(message(json!({})).contains("set client_id"));
        assert!(message(json!({ "client": "x" })).contains("unknown key \"client\""));
        for bad in [
            json!(12),
            json!(""),
            json!("a b"),
            json!("a\"b"),
            json!("a&b=c"),
        ] {
            assert!(message(json!({ "client_id": bad })).contains("Client ID"));
        }
    }
}
