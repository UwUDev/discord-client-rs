use serde_json::{Map, Value, json};
use std::collections::HashSet;

const MAX_GUILDS: usize = 100;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum GuildSelection {
    #[default]
    All,
    Only(Vec<u64>),
    None,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SubscriptionEvents {
    pub typing: bool,
    pub threads: bool,
    pub activities: bool,
    pub member_updates: bool,
}

impl Default for SubscriptionEvents {
    fn default() -> Self {
        Self {
            typing: true,
            threads: true,
            activities: true,
            member_updates: true,
        }
    }
}

impl SubscriptionEvents {
    fn to_json(self) -> Value {
        let mut map = Map::new();
        for (key, enabled) in [
            ("typing", self.typing),
            ("threads", self.threads),
            ("activities", self.activities),
            ("member_updates", self.member_updates),
        ] {
            if enabled {
                map.insert(key.into(), json!(true));
            }
        }
        Value::Object(map)
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Subscriptions {
    pub(crate) guilds: GuildSelection,
    pub(crate) follow_new: bool,
    pub(crate) events: SubscriptionEvents,
    known: HashSet<u64>,
}

impl Default for Subscriptions {
    fn default() -> Self {
        Self {
            guilds: GuildSelection::All,
            follow_new: true,
            events: SubscriptionEvents::default(),
            known: HashSet::new(),
        }
    }
}

fn guild_id(guild: &Value) -> Option<u64> {
    guild["id"].as_str()?.parse().ok()
}

impl Subscriptions {
    // guilds to subscribe to after this event
    pub(crate) fn update(&mut self, event: Option<&str>, d: &Value) -> Vec<u64> {
        match event {
            Some("READY") => {
                let ids: Vec<u64> = d["guilds"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(guild_id)
                    .collect();
                self.known = ids.iter().copied().collect();
                match &self.guilds {
                    GuildSelection::All => ids,
                    GuildSelection::Only(only) => {
                        ids.into_iter().filter(|id| only.contains(id)).collect()
                    }
                    GuildSelection::None => Vec::new(),
                }
            }
            // also sent when a guild comes back from an outage
            Some("GUILD_CREATE") => match guild_id(d) {
                Some(id) if self.known.insert(id) && self.follow_new => vec![id],
                _ => Vec::new(),
            },
            Some("GUILD_DELETE") => {
                if d["unavailable"] != true
                    && let Some(id) = guild_id(d)
                {
                    self.known.remove(&id);
                }
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    pub(crate) fn payloads(&self, guild_ids: &[u64]) -> Vec<String> {
        guild_ids
            .chunks(MAX_GUILDS)
            .map(|ids| {
                let guilds: Map<String, Value> = ids
                    .iter()
                    .map(|id| (id.to_string(), self.events.to_json()))
                    .collect();
                json!({ "op": 37, "d": { "subscriptions": guilds } }).to_string()
            })
            .collect()
    }
}
