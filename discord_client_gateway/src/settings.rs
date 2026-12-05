use base64::{Engine as _, engine::general_purpose::STANDARD};
use chrono::Utc;
use discord_client_structs::structs::user::status::StatusType;
use serde::Serialize;

fn varint(data: &mut &[u8]) -> Option<u64> {
    let mut value = 0;
    for shift in (0..64).step_by(7) {
        let (&byte, rest) = data.split_first()?;
        *data = rest;
        value |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Some(value);
        }
    }
    None
}

fn fields(mut data: &[u8]) -> impl Iterator<Item = (u64, &[u8])> {
    std::iter::from_fn(move || {
        while !data.is_empty() {
            let tag = varint(&mut data)?;
            let len = match tag & 7 {
                0 => {
                    varint(&mut data)?;
                    continue;
                }
                1 => 8,
                2 => usize::try_from(varint(&mut data)?).ok()?,
                5 => 4,
                _ => return None,
            };
            let value = data.get(..len)?;
            data = &data[len..];
            return Some((tag >> 3, value));
        }
        None
    })
}

fn field(data: &[u8], number: u64) -> Option<&[u8]> {
    fields(data).find(|(n, _)| *n == number).map(|(_, v)| v)
}

fn fixed64(data: &[u8], number: u64) -> Option<u64> {
    Some(u64::from_le_bytes(field(data, number)?.try_into().ok()?))
}

fn text(data: &[u8], number: u64) -> Option<String> {
    String::from_utf8(field(data, number)?.to_vec()).ok()
}

#[derive(Clone, Debug, Default)]
pub struct AccountPresence {
    pub status: Option<StatusType>,
    pub custom_status: Option<CustomStatus>,
}

impl AccountPresence {
    pub(crate) fn from_proto(proto: &str) -> Option<Self> {
        let proto = STANDARD.decode(proto).ok()?;
        let settings = field(&proto, 11)?;
        let status = match field(settings, 1).and_then(|s| field(s, 1)) {
            Some(b"online") => Some(StatusType::Online),
            Some(b"idle") => Some(StatusType::AFK),
            Some(b"dnd") => Some(StatusType::DoNotDisturb),
            Some(b"invisible") => Some(StatusType::Invisible),
            _ => None,
        };
        Some(Self {
            status,
            custom_status: field(settings, 2).and_then(custom_status),
        })
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct CustomStatus {
    name: &'static str,
    r#type: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub emoji: Option<CustomStatusEmoji>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timestamps: Option<CustomStatusEnd>,
}

#[derive(Clone, Debug, Serialize)]
pub struct CustomStatusEmoji {
    pub name: String,
    pub id: Option<String>,
    pub animated: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct CustomStatusEnd {
    pub end: u64,
}

fn custom_status(custom: &[u8]) -> Option<CustomStatus> {
    let end = fixed64(custom, 4).filter(|end| *end > 0);
    if end.is_some_and(|end| end <= Utc::now().timestamp_millis() as u64) {
        return None;
    }
    Some(CustomStatus {
        name: "Custom Status",
        r#type: 4,
        state: text(custom, 1),
        emoji: text(custom, 3).map(|name| CustomStatusEmoji {
            name,
            id: fixed64(custom, 2).map(|id| id.to_string()),
            animated: false,
        }),
        timestamps: end.map(|end| CustomStatusEnd { end }),
    })
}
