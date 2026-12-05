use reqwest::header::{HeaderMap, HeaderName, HeaderValue, InvalidHeaderValue};

pub const ORIGIN: &str = "https://discord.com";
// Phoenix never changes it
pub const REFERER: &str = "https://discord.com/channels/@me";
const ACCEPT_LANGUAGE: &str = "en-US,en;q=0.9";

fn set(
    headers: &mut HeaderMap,
    name: &'static str,
    value: Option<&str>,
) -> Result<(), InvalidHeaderValue> {
    if let Some(value) = value {
        headers.insert(HeaderName::from_static(name), HeaderValue::from_str(value)?);
    }
    Ok(())
}

#[derive(Clone, Debug, Default)]
pub struct RestHeaders<'a> {
    pub authorization: Option<&'a str>,
    pub fingerprint: Option<&'a str>,
    pub user_agent: Option<&'a str>,
    pub extra: HeaderMap,
    pub super_properties: Option<&'a str>,
    pub locale: Option<&'a str>,
    pub timezone: Option<&'a str>,
}

impl RestHeaders<'_> {
    // set these before the body, reqwest adds content-type, cookie and accept after
    pub fn build(self) -> Result<HeaderMap, InvalidHeaderValue> {
        let mut h = HeaderMap::new();
        set(&mut h, "authorization", self.authorization)?;
        set(&mut h, "x-fingerprint", self.fingerprint)?;
        set(&mut h, "user-agent", self.user_agent)?;
        set(&mut h, "x-super-properties", self.super_properties)?;
        set(&mut h, "accept-language", Some(ACCEPT_LANGUAGE))?;
        set(&mut h, "x-discord-locale", self.locale)?;
        set(&mut h, "x-discord-timezone", self.timezone)?;
        set(&mut h, "origin", Some(ORIGIN))?;
        set(&mut h, "referer", Some(REFERER))?;
        set(&mut h, "sec-fetch-dest", Some("empty"))?;
        set(&mut h, "sec-fetch-mode", Some("cors"))?;
        set(&mut h, "sec-fetch-site", Some("same-origin"))?;
        h.extend(self.extra);
        Ok(h)
    }
}

pub fn gateway_headers(user_agent: &str) -> Result<HeaderMap, InvalidHeaderValue> {
    let mut headers = HeaderMap::new();
    headers.insert("user-agent", HeaderValue::from_str(user_agent)?);
    headers.insert("origin", HeaderValue::from_static(ORIGIN));
    Ok(headers)
}

pub fn remote_auth_headers(user_agent: &str) -> Result<HeaderMap, InvalidHeaderValue> {
    let mut headers = HeaderMap::new();
    headers.insert("origin", HeaderValue::from_static(ORIGIN));
    headers.insert("user-agent", HeaderValue::from_str(user_agent)?);
    Ok(headers)
}
