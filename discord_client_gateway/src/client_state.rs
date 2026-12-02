use serde_json::{Map, Value, json};

// what READY gave us, sent back when identifying again
#[derive(Clone, Debug, Default)]
pub(crate) struct ClientState {
    guild_versions: Map<String, Value>,
    highest_last_message_id: u64,
    read_state_version: Option<Value>,
    user_guild_settings_version: Option<Value>,
    private_channels_version: u64,
    api_code_version: Option<Value>,
}

fn highest(channels: &Value) -> u64 {
    channels
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| c["last_message_id"].as_str()?.parse().ok())
        .max()
        .unwrap_or(0)
}

fn number(value: &Value) -> Option<Value> {
    value.is_number().then(|| value.clone())
}

impl ClientState {
    pub(crate) fn update(&mut self, ready: &Value) {
        let mut versions = Map::new();
        let mut guild_highest = 0;
        for guild in ready["guilds"].as_array().into_iter().flatten() {
            guild_highest = guild_highest.max(highest(&guild["channels"]));
            let Some(id) = guild["id"].as_str() else {
                continue;
            };
            let known = self.guild_versions.get(id).cloned();
            if let Some(version) = number(&guild["version"]).or(known) {
                versions.insert(id.to_string(), version);
            }
        }
        self.guild_versions = versions;
        self.private_channels_version = self
            .private_channels_version
            .max(highest(&ready["private_channels"]));
        self.highest_last_message_id = self
            .highest_last_message_id
            .max(guild_highest)
            .max(self.private_channels_version);

        for (field, new) in [
            (
                &mut self.read_state_version,
                &ready["read_state"]["version"],
            ),
            (
                &mut self.user_guild_settings_version,
                &ready["user_guild_settings"]["version"],
            ),
            (&mut self.api_code_version, &ready["api_code_version"]),
        ] {
            if let Some(new) = number(new) {
                *field = Some(new);
            }
        }
    }

    // order matters
    pub(crate) fn to_json(&self) -> Value {
        let id = |id: u64| (id != 0).then(|| json!(id.to_string()));
        let mut map = Map::new();
        map.insert("guild_versions".into(), json!(self.guild_versions));
        for (key, value) in [
            ("highest_last_message_id", id(self.highest_last_message_id)),
            ("read_state_version", self.read_state_version.clone()),
            (
                "user_guild_settings_version",
                self.user_guild_settings_version.clone(),
            ),
            (
                "private_channels_version",
                id(self.private_channels_version),
            ),
            ("api_code_version", self.api_code_version.clone()),
        ] {
            if let Some(value) = value {
                map.insert(key.into(), value);
            }
        }
        Value::Object(map)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_phoenix() {
        let mut state = ClientState::default();
        assert_eq!(state.to_json().to_string(), r#"{"guild_versions":{}}"#);
        state.update(&json!({
            "guilds": [{ "id": "2", "version": 123, "channels": [{ "last_message_id": "999" }] }],
            "private_channels": [{ "last_message_id": "1777" }],
            "read_state": { "version": 55 },
            "user_guild_settings": { "version": 66 },
            "api_code_version": 1
        }));
        assert_eq!(
            state.to_json().to_string(),
            r#"{"guild_versions":{"2":123},"highest_last_message_id":"1777","read_state_version":55,"user_guild_settings_version":66,"private_channels_version":"1777","api_code_version":1}"#
        );
    }
}
