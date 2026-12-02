use base64::{Engine as _, engine::general_purpose::STANDARD};
use discord_client_structs::structs::user::status::StatusType;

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

fn field(mut data: &[u8], number: u64) -> Option<&[u8]> {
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
        if tag == number << 3 | 2 {
            return Some(value);
        }
    }
    None
}

// status saved in the account settings
pub(crate) fn account_status(proto: &str) -> Option<StatusType> {
    let proto = STANDARD.decode(proto).ok()?;
    match field(field(field(&proto, 11)?, 1)?, 1)? {
        b"online" => Some(StatusType::Online),
        b"idle" => Some(StatusType::AFK),
        b"dnd" => Some(StatusType::DoNotDisturb),
        b"invisible" => Some(StatusType::Invisible),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_status() {
        let proto = [b"\x08\x01\x5a\x07\x0a\x05\x0a\x03dnd".as_slice()].concat();
        assert!(account_status(&STANDARD.encode(proto)) == Some(StatusType::DoNotDisturb));
        assert!(account_status("").is_none());
        assert!(account_status("////").is_none());
    }
}
