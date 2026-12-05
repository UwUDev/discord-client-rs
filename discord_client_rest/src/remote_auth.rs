use crate::BoxedResult;
use crate::sessionless::SessionlessClient;
use aws_lc_rs::digest::{SHA256, digest};
use aws_lc_rs::encoding::AsDer;
use aws_lc_rs::rsa::{
    KeySize, OAEP_SHA256_MGF1SHA256, OaepPrivateDecryptingKey, PrivateDecryptingKey,
};
use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use discord_client_network::headers::remote_auth_headers;
use discord_client_network::tungstenite::Message;
use discord_client_network::ws::{WebSocket, WsClient};
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::time::{Instant, timeout, timeout_at};

const URL: &str = "wss://remote-auth-gateway.discord.gg/?v=2";
const TIMEOUT: Duration = Duration::from_secs(20);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteAuthUser {
    pub id: u64,
    pub discriminator: String,
    pub avatar: String,
    pub username: String,
}

#[derive(Debug)]
pub enum RemoteAuthEvent {
    Code(String),
    // scanned, waiting for the confirmation on the phone
    Scanned(RemoteAuthUser),
    Token(String),
    Cancelled,
}

struct Keys {
    private: OaepPrivateDecryptingKey,
    public: String,
    fingerprint: String,
}

impl Keys {
    fn generate() -> BoxedResult<Self> {
        let key = PrivateDecryptingKey::generate(KeySize::Rsa2048).map_err(|_| "RSA key failed")?;
        let der = key.public_key().as_der().map_err(|_| "RSA key failed")?;
        Ok(Self {
            public: STANDARD.encode(der.as_ref()),
            fingerprint: URL_SAFE_NO_PAD.encode(digest(&SHA256, der.as_ref())),
            private: OaepPrivateDecryptingKey::new(key).map_err(|_| "RSA key failed")?,
        })
    }

    fn decrypt(&self, encrypted: &str) -> BoxedResult<Vec<u8>> {
        let data = STANDARD.decode(encrypted)?;
        let mut out = vec![0; self.private.min_output_size()];
        let len = self
            .private
            .decrypt(&OAEP_SHA256_MGF1SHA256, &data, &mut out, None)
            .map_err(|_| "remote auth decryption failed")?
            .len();
        out.truncate(len);
        Ok(out)
    }
}

pub struct RemoteAuth<'a> {
    client: &'a SessionlessClient,
    ws: WebSocket,
    keys: Keys,
    heartbeat: Duration,
    next_heartbeat: Instant,
    expires: Instant,
}

fn text<'v>(message: &'v Value, key: &str) -> BoxedResult<&'v str> {
    message[key]
        .as_str()
        .ok_or_else(|| format!("remote auth message without {key}").into())
}

async fn read(ws: &mut WebSocket) -> BoxedResult<Value> {
    while let Some(message) = ws.next().await {
        match message? {
            Message::Text(data) => return Ok(serde_json::from_str(&data)?),
            Message::Close(frame) => {
                return Err(format!("remote auth closed: {frame:?}").into());
            }
            _ => {}
        }
    }
    Err("remote auth closed".into())
}

impl<'a> RemoteAuth<'a> {
    pub(crate) async fn connect(client: &'a SessionlessClient) -> BoxedResult<Self> {
        let ws = match &client.proxy {
            Some(proxy) => WsClient::new().with_proxy(proxy)?,
            None => WsClient::new(),
        };
        Self::open(client, &ws, URL).await
    }

    async fn open(client: &'a SessionlessClient, ws: &WsClient, url: &str) -> BoxedResult<Self> {
        let keys = Keys::generate()?;
        let headers = remote_auth_headers(&client.profile.user_agent)?;
        let (mut ws, _) = timeout(TIMEOUT, ws.connect(url, headers)).await??;
        let hello = timeout(TIMEOUT, read(&mut ws)).await??;
        if hello["op"] != "hello" {
            return Err("remote auth did not say hello".into());
        }
        let millis = |key: &str| {
            hello[key]
                .as_u64()
                .filter(|v| *v > 0)
                .ok_or("invalid remote auth hello")
        };
        let heartbeat = Duration::from_millis(millis("heartbeat_interval")?);
        let expires = Instant::now() + Duration::from_millis(millis("timeout_ms")?);
        let mut session = Self {
            client,
            ws,
            keys,
            heartbeat,
            next_heartbeat: Instant::now() + heartbeat,
            expires,
        };
        let init = json!({"op": "init", "encoded_public_key": session.keys.public});
        session.send(init).await?;
        Ok(session)
    }

    async fn send(&mut self, message: Value) -> BoxedResult<()> {
        timeout(TIMEOUT, self.ws.send(Message::text(message.to_string()))).await??;
        Ok(())
    }

    // call until Token or Cancelled
    pub async fn next_event(&mut self) -> BoxedResult<RemoteAuthEvent> {
        loop {
            if Instant::now() >= self.expires {
                return Err("remote auth expired".into());
            }
            let wake = self.next_heartbeat.min(self.expires);
            let message = match timeout_at(wake, read(&mut self.ws)).await {
                Ok(message) => message?,
                Err(_) => {
                    if Instant::now() >= self.next_heartbeat {
                        self.next_heartbeat += self.heartbeat;
                        self.send(json!({"op": "heartbeat"})).await?;
                    }
                    continue;
                }
            };
            match message["op"].as_str() {
                Some("nonce_proof") => {
                    let nonce = self.keys.decrypt(text(&message, "encrypted_nonce")?)?;
                    let nonce = URL_SAFE_NO_PAD.encode(nonce);
                    self.send(json!({"op": "nonce_proof", "nonce": nonce}))
                        .await?;
                }
                Some("pending_remote_init") => {
                    let fingerprint = text(&message, "fingerprint")?;
                    if fingerprint != self.keys.fingerprint {
                        return Err("remote auth fingerprint is not our key".into());
                    }
                    return Ok(RemoteAuthEvent::Code(format!(
                        "https://discord.com/ra/{fingerprint}"
                    )));
                }
                Some("pending_ticket") => {
                    let payload = self
                        .keys
                        .decrypt(text(&message, "encrypted_user_payload")?)?;
                    return Ok(RemoteAuthEvent::Scanned(parse_user(payload)?));
                }
                Some("pending_login") => {
                    let ticket = text(&message, "ticket")?.to_string();
                    return Ok(RemoteAuthEvent::Token(self.exchange(&ticket).await?));
                }
                Some("cancel") => return Ok(RemoteAuthEvent::Cancelled),
                _ => {}
            }
        }
    }

    async fn exchange(&self, ticket: &str) -> BoxedResult<String> {
        #[derive(Serialize, Clone)]
        struct Ticket<'t> {
            ticket: &'t str,
        }
        #[derive(Deserialize, Default)]
        struct Login {
            encrypted_token: String,
        }
        let login: Login = self
            .client
            .post("users/@me/remote-auth/login", Some(Ticket { ticket }), None)
            .await?;
        Ok(String::from_utf8(
            self.keys.decrypt(&login.encrypted_token)?,
        )?)
    }
}

// id:discriminator:avatar:username
fn parse_user(payload: Vec<u8>) -> BoxedResult<RemoteAuthUser> {
    let payload = String::from_utf8(payload)?;
    let mut parts = payload.splitn(4, ':');
    let mut next = || parts.next().ok_or("invalid remote auth user");
    Ok(RemoteAuthUser {
        id: next()?.parse()?,
        discriminator: next()?.to_string(),
        avatar: next()?.to_string(),
        username: next()?.to_string(),
    })
}
