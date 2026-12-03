use super::GatewayClient;
use super::builder::{GatewayClientBuilder, Previous};
use crate::payloads::*;
use crate::zstd_stream::ZstdStream;
use crate::{BoxedError, BoxedResult};
use discord_client_network::headers::gateway_headers;
use discord_client_network::tungstenite::Message;
use discord_client_network::tungstenite::protocol::CloseFrame;
use discord_client_network::ws::{WebSocket, WsClient};
use discord_client_structs::parser::parse_id_from_token;
use discord_client_structs::structs::client::{BuildNumbers, ClientSession};
use discord_client_structs::structs::user::status::StatusType::Unknown;
use discord_client_utils::{NATIVE_BUILD_NUMBER, build_numbers};
use futures_util::stream::{SplitSink, SplitStream};
use futures_util::{SinkExt, StreamExt, TryStreamExt};
use serde_json::Value;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::{Mutex, Notify};
use tokio::time::{Duration, Instant, sleep_until, timeout};

const MIN_BACKOFF: u64 = 1_000;
const MAX_BACKOFF: u64 = 60_000;
const MAX_RESUME_ATTEMPTS: u32 = 4;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const SEND_TIMEOUT: Duration = Duration::from_secs(10);
const CLOSE_TIMEOUT: Duration = Duration::from_secs(2);
pub type Sink = Arc<Mutex<SplitSink<WebSocket, Message>>>;

// shared so that reconnections resume the TLS session
async fn open_websocket(url: String) -> BoxedResult<WebSocket> {
    static CLIENT: OnceLock<WsClient> = OnceLock::new();
    let client = CLIENT.get_or_init(WsClient::new);
    limit(CONNECT_TIMEOUT, async {
        Ok(client.connect(&url, gateway_headers()).await?.0)
    })
    .await
}

fn gateway_url(base: &str) -> String {
    format!("{base}?encoding=json&v=9&compress=zstd-stream")
}

fn encode_frame(payload: String) -> Message {
    Message::Text(payload.into())
}

async fn limit<T>(
    duration: Duration,
    future: impl Future<Output = BoxedResult<T>>,
) -> BoxedResult<T> {
    timeout(duration, future)
        .await
        .unwrap_or_else(|_| Err("Timed out".into()))
}

async fn send_frame(tx: &Sink, frame: Message) -> BoxedResult<()> {
    Ok(tx.lock().await.send(frame).await?)
}

// 1 to 3 times the last delay, like Phoenix
fn next_backoff(last: u64) -> u64 {
    let random = (uuid::Uuid::new_v4().as_u128() % 2001) as u64;
    (last + last * random / 1000).min(MAX_BACKOFF)
}

async fn read_hello(
    rx: &mut SplitStream<WebSocket>,
    decompress: &mut ZstdStream,
) -> BoxedResult<u64> {
    match rx.try_next().await? {
        Some(Message::Binary(bin)) => {
            let vec = decompress.decompress(&bin)?;
            let json: Value = serde_json::from_slice(&vec)
                .map_err(|e| BoxedError::from(format!("Failed to parse hello payload: {}", e)))?;
            json["d"]["heartbeat_interval"]
                .as_u64()
                .ok_or_else(|| "No heartbeat interval".into())
        }
        Some(Message::Close(frame)) => Err(format!("Closed before hello: {:?}", frame).into()),
        _ => Err("No hello received".into()),
    }
}

impl GatewayClient {
    pub async fn connect_with(builder: GatewayClientBuilder) -> BoxedResult<Self> {
        let GatewayClientBuilder {
            token,
            automatic_reconnect,
            capabilities,
            client_build_number,
            native_build_number,
            client_session,
            subscriptions,
            previous,
        } = builder;
        let user_id = parse_id_from_token(&token).map_err(|_| BoxedError::from("Invalid token"))?;

        let client_session = client_session.unwrap_or_else(ClientSession::new);
        let build = BuildNumbers::new(
            client_build_number.unwrap_or(build_numbers().client_build_number),
            Some(native_build_number.unwrap_or(NATIVE_BUILD_NUMBER)),
        );
        let build_number = build.client_build_number;

        let websocket = open_websocket(gateway_url("wss://gateway.discord.gg/")).await?;
        let (mut tx, mut rx) = websocket.split();

        // Phoenix does not wait for hello
        let identify = create_identify(
            &token,
            capabilities,
            &build,
            &client_session,
            create_presence(
                previous.idling_millis,
                &previous.activities,
                match previous.status {
                    Unknown => previous.account_status.unwrap_or(Unknown),
                    status => status,
                },
                previous.afk,
            ),
            &previous.client_state,
            previous.active.load(Ordering::Relaxed),
        );
        limit(SEND_TIMEOUT, async {
            Ok(tx.send(encode_frame(identify)).await?)
        })
        .await
        .map_err(|e| BoxedError::from(format!("Failed to send identify: {}", e)))?;

        let mut decompress = ZstdStream::new()?;
        let heartbeat_interval =
            limit(CONNECT_TIMEOUT, read_hello(&mut rx, &mut decompress)).await?;
        let tx = Arc::new(Mutex::new(tx));

        let last_sequence = Arc::new(AtomicU32::new(0));
        let heartbeat_ack = Arc::new(AtomicBool::new(true));
        let dead = Arc::new(Notify::new());

        let heartbeat_handle = Self::spawn_heartbeat(
            Arc::clone(&tx),
            Arc::clone(&last_sequence),
            Arc::clone(&heartbeat_ack),
            Arc::clone(&dead),
            Arc::clone(&previous.active),
            heartbeat_interval,
        );

        Ok(Self {
            token,
            user_id,
            rx: Arc::new(Mutex::new(rx)),
            tx,
            decompressor: Arc::new(Mutex::new(decompress)),
            heartbeat_interval,
            session_id: None,
            analytics_token: None,
            auth_session_id_hash: None,
            resume_gateway_url: None,
            capabilities,
            subscriptions,
            build_number,
            native_build_number,
            last_sequence,
            heartbeat_ack,
            dead,
            automatic_reconnect,
            heartbeat_handle: Some(heartbeat_handle),
            status: previous.status,
            activities: previous.activities,
            idling_millis: previous.idling_millis,
            afk: previous.afk,
            client_session,
            client_state: previous.client_state,
            active: previous.active,
            account_status: previous.account_status,
            invalid_sessions: 0,
            identify_at: None,
            reconnect_at: None,
            auth_failed: false,
            backoff: MIN_BACKOFF,
            failed_resumes: 0,
            last_voice_state: NO_VOICE.to_string(),
        })
    }

    pub fn spawn_heartbeat(
        tx: Sink,
        last_sequence: Arc<AtomicU32>,
        heartbeat_ack: Arc<AtomicBool>,
        dead: Arc<Notify>,
        active: Arc<AtomicBool>,
        heartbeat_interval: u64,
    ) -> tokio::task::JoinHandle<()> {
        tokio::spawn(async move {
            let jitter = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.subsec_nanos() as u64 % 1000)
                .unwrap_or(0);

            let mut delay = heartbeat_interval * jitter / 1000;

            loop {
                tokio::time::sleep(Duration::from_millis(delay)).await;
                delay = heartbeat_interval;

                if !heartbeat_ack.swap(false, Ordering::AcqRel) {
                    dead.notify_one();
                    break;
                }

                let payload = create_heartbeat(&last_sequence, active.load(Ordering::Relaxed));

                let sent = limit(SEND_TIMEOUT, send_frame(&tx, encode_frame(payload))).await;
                if sent.is_err() {
                    dead.notify_one();
                    break;
                }
            }
        })
    }

    pub async fn teardown_connection(&mut self) {
        if let Some(handle) = self.heartbeat_handle.take() {
            handle.abort();
        }
        let _ = timeout(CLOSE_TIMEOUT, async { self.tx.lock().await.close().await }).await;
    }

    pub async fn resume(&mut self) -> BoxedResult<()> {
        let session_id = self.session_id.as_ref().ok_or("No session ID")?;
        let url = self
            .resume_gateway_url
            .as_ref()
            .ok_or("No resume gateway URL")?;
        let sequence = self.last_sequence.load(Ordering::Relaxed);
        let payload = create_op_6(self.token.as_str(), session_id, sequence);

        let websocket =
            open_websocket(gateway_url(&format!("{}/", url.trim_end_matches('/')))).await?;
        let (mut tx, mut rx) = websocket.split();
        limit(SEND_TIMEOUT, async {
            Ok(tx.send(encode_frame(payload)).await?)
        })
        .await?;

        let mut decompress = ZstdStream::new()?;
        let heartbeat_interval =
            limit(CONNECT_TIMEOUT, read_hello(&mut rx, &mut decompress)).await?;
        let tx = Arc::new(Mutex::new(tx));

        self.teardown_connection().await;

        self.tx = tx;
        self.rx = Arc::new(Mutex::new(rx));
        self.decompressor = Arc::new(Mutex::new(decompress));
        self.heartbeat_interval = heartbeat_interval;
        self.heartbeat_ack = Arc::new(AtomicBool::new(true));
        self.dead = Arc::new(Notify::new());
        self.heartbeat_handle = Some(Self::spawn_heartbeat(
            Arc::clone(&self.tx),
            Arc::clone(&self.last_sequence),
            Arc::clone(&self.heartbeat_ack),
            Arc::clone(&self.dead),
            Arc::clone(&self.active),
            heartbeat_interval,
        ));
        Ok(())
    }

    pub fn plan_reconnect(&mut self) {
        self.backoff = next_backoff(self.backoff);
        self.reconnect_at = Some(Instant::now() + Duration::from_millis(self.backoff));
        self.identify_at = None;
    }

    pub async fn schedule_reconnect(&mut self) {
        self.plan_reconnect();
        self.teardown_connection().await;
    }

    // keeps its state in self so that next_event can be cancelled while waiting
    pub async fn run_scheduled(&mut self) -> BoxedResult<()> {
        while let Some(at) = self.reconnect_at {
            sleep_until(at).await;
            let resumable = self.session_id.is_some()
                && self.resume_gateway_url.is_some()
                && self.failed_resumes < MAX_RESUME_ATTEMPTS;
            let result = match resumable {
                true => self.resume().await,
                false => self.reconnect().await,
            };
            match result {
                Ok(()) => self.reconnect_at = None,
                Err(_) => {
                    if resumable {
                        self.failed_resumes += 1;
                    }
                    self.schedule_reconnect().await;
                }
            }
        }
        if let Some(at) = self.identify_at {
            sleep_until(at).await;
            self.identify_at = None;
            if let Err(e) = self.identify_again().await {
                if !self.automatic_reconnect {
                    return Err(e);
                }
                self.schedule_reconnect().await;
            }
        }
        Ok(())
    }

    pub async fn reconnect(&mut self) -> BoxedResult<()> {
        let mut new_client = Self::connect_with(GatewayClientBuilder {
            token: self.token.clone(),
            automatic_reconnect: self.automatic_reconnect,
            capabilities: self.capabilities,
            client_build_number: Some(self.build_number),
            native_build_number: self.native_build_number,
            client_session: Some(self.client_session.clone()),
            subscriptions: self.subscriptions.clone(),
            previous: Previous {
                client_state: self.client_state.clone(),
                active: Arc::clone(&self.active),
                status: self.status,
                account_status: self.account_status,
                activities: self.activities.clone(),
                idling_millis: self.idling_millis,
                afk: self.afk,
            },
        })
        .await?;

        new_client.backoff = self.backoff;
        new_client.invalid_sessions = self.invalid_sessions;
        self.teardown_connection().await;
        *self = new_client;
        Ok(())
    }

    pub async fn identify_again(&mut self) -> BoxedResult<()> {
        let build = BuildNumbers::new(
            self.build_number,
            Some(self.native_build_number.unwrap_or(NATIVE_BUILD_NUMBER)),
        );
        let identify = create_identify(
            &self.token,
            self.capabilities,
            &build,
            &self.client_session,
            create_presence(
                self.idling_millis,
                &self.activities,
                self.current_status(),
                self.afk,
            ),
            &self.client_state,
            self.is_active(),
        );
        self.send_text(identify).await
    }

    pub async fn close_for_reconnect(&mut self) {
        if let Some(handle) = self.heartbeat_handle.take() {
            handle.abort();
        }
        let frame = CloseFrame {
            code: 4000.into(),
            reason: "reconnect".into(),
        };
        let _ = timeout(
            CLOSE_TIMEOUT,
            send_frame(&self.tx, Message::Close(Some(frame))),
        )
        .await;
    }

    pub async fn graceful_shutdown(&mut self) -> BoxedResult<()> {
        if let Some(handle) = self.heartbeat_handle.take() {
            handle.abort();
        }
        limit(CLOSE_TIMEOUT, async {
            let mut tx = self.tx.lock().await;
            tx.send(Message::Close(None)).await?;
            tx.close().await?;
            Ok(())
        })
        .await
    }

    pub fn reset_backoff(&mut self) {
        self.backoff = MIN_BACKOFF;
        self.failed_resumes = 0;
    }

    pub async fn send_heartbeat(&mut self) -> BoxedResult<()> {
        let payload = create_heartbeat(&self.last_sequence, self.is_active());
        self.send_text(payload).await
    }

    pub async fn send_text(&mut self, payload: String) -> BoxedResult<()> {
        limit(SEND_TIMEOUT, send_frame(&self.tx, encode_frame(payload))).await
    }
}
