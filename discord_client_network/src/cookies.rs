use cookie_store::{CookieStore, RawCookie};
use reqwest::Url;
use reqwest::header::{COOKIE, HeaderValue};
use reqwest::{RequestBuilder, Response};
use std::sync::{PoisonError, RwLock};

#[derive(Debug, Default)]
pub struct Jar(RwLock<CookieStore>);

impl Jar {
    pub fn add(&self, cookie: &str, url: &Url) {
        if let Ok(cookie) = RawCookie::parse(cookie.to_owned()) {
            let mut store = self.0.write().unwrap_or_else(PoisonError::into_inner);
            store.store_response_cookies(std::iter::once(cookie), url);
        }
    }

    pub fn get_all(&self) -> Vec<(String, String)> {
        let store = self.0.read().unwrap_or_else(PoisonError::into_inner);
        store
            .iter_unexpired()
            .map(|c| (c.name().to_owned(), c.value().to_owned()))
            .collect()
    }

    // reqwest adds cookies after accept-encoding, Phoenix has them before accept
    pub async fn send(&self, request: RequestBuilder) -> reqwest::Result<Response> {
        let (client, request) = request.build_split();
        let mut request = request?;
        if let Some(cookies) = reqwest::cookie::CookieStore::cookies(self, request.url()) {
            request.headers_mut().insert(COOKIE, cookies);
        }
        client.execute(request).await
    }
}

impl reqwest::cookie::CookieStore for Jar {
    fn set_cookies(&self, headers: &mut dyn Iterator<Item = &HeaderValue>, url: &Url) {
        for cookie in headers.filter_map(|v| v.to_str().ok()) {
            self.add(cookie, url);
        }
    }

    fn cookies(&self, url: &Url) -> Option<HeaderValue> {
        let store = self.0.read().unwrap_or_else(PoisonError::into_inner);
        let value = store
            .get_request_values(url)
            .map(|(name, value)| format!("{name}={value}"))
            .collect::<Vec<_>>()
            .join("; ");
        if value.is_empty() {
            return None;
        }
        HeaderValue::from_str(&value).ok()
    }
}
