use reqwest::header::{HeaderMap, HeaderName, HeaderValue, InvalidHeaderValue};

pub const USER_AGENT: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) discord/0.0.120 Chrome/148.0.7778.97 Electron/42.7.1 Safari/537.36";
pub const ORIGIN: &str = "https://discord.com";
pub const DEFAULT_REFERER: &str = "https://discord.com/channels/@me";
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
    // position not seen in a Phoenix capture
    pub extra: HeaderMap,
    pub super_properties: Option<&'a str>,
    pub locale: Option<&'a str>,
    pub timezone: Option<&'a str>,
    pub referer: Option<&'a str>,
}

impl RestHeaders<'_> {
    // set these before the body, reqwest adds content-type, cookie and accept after
    pub fn build(self) -> Result<HeaderMap, InvalidHeaderValue> {
        let mut h = HeaderMap::new();
        set(&mut h, "authorization", self.authorization)?;
        set(&mut h, "x-fingerprint", self.fingerprint)?;
        h.extend(self.extra);
        set(&mut h, "user-agent", Some(USER_AGENT))?;
        set(&mut h, "x-super-properties", self.super_properties)?;
        set(&mut h, "accept-language", Some(ACCEPT_LANGUAGE))?;
        set(&mut h, "x-discord-locale", self.locale)?;
        set(&mut h, "x-discord-timezone", self.timezone)?;
        set(&mut h, "origin", Some(ORIGIN))?;
        set(
            &mut h,
            "referer",
            Some(self.referer.unwrap_or(DEFAULT_REFERER)),
        )?;
        set(&mut h, "sec-fetch-dest", Some("empty"))?;
        set(&mut h, "sec-fetch-mode", Some("cors"))?;
        set(&mut h, "sec-fetch-site", Some("same-origin"))?;
        Ok(h)
    }
}

// tungstenite reorders headers, this gives Origin then user-agent
pub fn gateway_headers() -> HeaderMap {
    let mut headers = HeaderMap::new();
    headers.insert("user-agent", HeaderValue::from_static(USER_AGENT));
    headers.insert("origin", HeaderValue::from_static(ORIGIN));
    headers
}
