use discord_client_structs::deserializer::deserialize_string_to_u64;
use discord_client_structs::structs::guild::clan::GuildJoinRequest;
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
pub struct GuildJoinRequestCreateEvent {
    #[serde(deserialize_with = "deserialize_string_to_u64")]
    pub guild_id: u64,
    pub request: GuildJoinRequest,
    #[serde(deserialize_with = "deserialize_guild_join_request_status")]
    pub status: JoinRequestStatus,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GuildJoinRequestUpdateEvent {
    #[serde(deserialize_with = "deserialize_string_to_u64")]
    pub guild_id: u64,
    pub request: GuildJoinRequest,
    #[serde(deserialize_with = "deserialize_guild_join_request_status")]
    pub status: JoinRequestStatus,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GuildJoinRequestDeleteEvent {
    #[serde(deserialize_with = "deserialize_string_to_u64")]
    pub guild_id: u64,
    #[serde(deserialize_with = "deserialize_string_to_u64")]
    pub id: u64,
    #[serde(deserialize_with = "deserialize_string_to_u64")]
    pub user_id: u64,
}

#[derive(Debug, Clone)]
pub enum JoinRequestStatus {
    STARTED,
    SUBMITTED,
    REJECTED,
    APPROVED,
}

impl std::str::FromStr for JoinRequestStatus {
    type Err = String;

    fn from_str(status: &str) -> Result<Self, Self::Err> {
        match status {
            "STARTED" => Ok(JoinRequestStatus::STARTED),
            "SUBMITTED" => Ok(JoinRequestStatus::SUBMITTED),
            "REJECTED" => Ok(JoinRequestStatus::REJECTED),
            "APPROVED" => Ok(JoinRequestStatus::APPROVED),
            _ => Err(format!("Invalid GuildJoinRequestStatus: {status}")),
        }
    }
}

impl std::fmt::Display for JoinRequestStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            JoinRequestStatus::STARTED => write!(f, "STARTED"),
            JoinRequestStatus::SUBMITTED => write!(f, "SUBMITTED"),
            JoinRequestStatus::REJECTED => write!(f, "REJECTED"),
            JoinRequestStatus::APPROVED => write!(f, "APPROVED"),
        }
    }
}

fn deserialize_guild_join_request_status<'de, D>(
    deserializer: D,
) -> Result<JoinRequestStatus, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let s = String::deserialize(deserializer)?;
    s.parse().map_err(serde::de::Error::custom)
}
