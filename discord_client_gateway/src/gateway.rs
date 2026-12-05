mod actions;
mod builder;
mod connection;

pub use builder::GatewayClientBuilder;

use crate::client_state::ClientState;
use crate::events::structs::gateway::GatewayPayload;
use crate::events::{Event, parse_gateway_payload};
use crate::payloads::*;
use crate::settings::AccountPresence;
use crate::subscriptions::Subscriptions;
use crate::zstd_stream::ZstdStream;
use crate::{BoxedError, BoxedResult};
use builder::Previous;
use connection::Sink;
use discord_client_network::tungstenite::Message;
use discord_client_network::tungstenite::protocol::CloseFrame;
use discord_client_network::ws::WebSocket;
use discord_client_structs::structs::client::{ClientProfile, ClientSession};
use discord_client_structs::structs::user::activity::Activity;
use discord_client_structs::structs::user::status::StatusType::{self, Unknown};
use futures_util::StreamExt;
use futures_util::stream::SplitStream;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use tokio::sync::{Mutex, Notify};
use tokio::time::{Duration, Instant};

pub struct GatewayClient {
    token: String,
    pub user_id: u64,
    rx: Arc<Mutex<SplitStream<WebSocket>>>,
    tx: Sink,
    decompressor: Arc<Mutex<ZstdStream>>,
    pub heartbeat_interval: u64,
    pub session_id: Option<String>,
    pub analytics_token: Option<String>,
    pub auth_session_id_hash: Option<String>,
    resume_gateway_url: Option<String>,
    subscriptions: Subscriptions,
    profile: ClientProfile,
    proxy: Option<String>,
    last_sequence: Arc<AtomicU32>,
    heartbeat_ack: Arc<AtomicBool>,
    // no heartbeat answer
    dead: Arc<Notify>,
    automatic_reconnect: bool,
    heartbeat_handle: Option<tokio::task::JoinHandle<()>>,
    pub status: StatusType,
    pub activities: Vec<Activity>,
    pub idling_millis: u64,
    pub afk: bool,
    client_session: ClientSession,
    client_state: ClientState,
    active: Arc<AtomicBool>,
    account: AccountPresence,
    invalid_sessions: u32,
    identify_at: Option<Instant>,
    reconnect_at: Option<Instant>,
    auth_failed: bool,
    backoff: u64,
    failed_resumes: u32,
    last_voice_state: String,
}

impl GatewayClient {
    pub fn client_session(&self) -> &ClientSession {
        &self.client_session
    }

    pub fn builder(token: impl Into<String>) -> GatewayClientBuilder {
        GatewayClientBuilder {
            token: token.into(),
            automatic_reconnect: true,
            profile: ClientProfile::default(),
            capabilities: None,
            client_build_number: None,
            native_build_number: None,
            client_session: None,
            proxy: None,
            subscriptions: Subscriptions::default(),
            previous: Previous::default(),
        }
    }

    pub async fn next_event(&mut self) -> BoxedResult<Event> {
        loop {
            // Phoenix stops after a 4004
            if self.auth_failed {
                return Err("Authentication failed".into());
            }
            self.run_scheduled().await?;
            if self.reconnect_at.is_some() {
                continue;
            }

            let event = match self.read_message().await? {
                Some(Message::Text(text)) => {
                    let payload: GatewayPayload = serde_json::from_str(&text).map_err(|e| {
                        BoxedError::from(format!("Failed to deserialize payload: {}", e))
                    })?;
                    Some(parse_gateway_payload(payload)?)
                }
                Some(Message::Binary(bin)) => self.handle_binary(&bin).await?,
                Some(Message::Close(frame)) => {
                    self.handle_close(frame).await?;
                    None
                }
                _ => None,
            };
            if let Some(event) = event {
                return Ok(event);
            }
        }
    }

    // None when a reconnection was planned
    async fn read_message(&mut self) -> BoxedResult<Option<Message>> {
        let message = {
            let mut rx_guard = self.rx.lock().await;
            tokio::select! {
                biased;
                message = rx_guard.next() => Some(message),
                _ = self.dead.notified() => None,
            }
        };

        let Some(message) = message else {
            if self.automatic_reconnect {
                self.plan_reconnect();
                self.close_for_reconnect().await;
                return Ok(None);
            }
            self.dead.notify_one();
            self.teardown_connection().await;
            return Err("Connection lost".into());
        };

        match message {
            Some(Ok(message)) => Ok(Some(message)),
            _ if self.automatic_reconnect => {
                self.schedule_reconnect().await;
                Ok(None)
            }
            Some(Err(e)) => Err(e.into()),
            None => Err("Connection closed".into()),
        }
    }

    async fn handle_binary(&mut self, bin: &[u8]) -> BoxedResult<Option<Event>> {
        let decompressed = self.decompressor.lock().await.decompress(bin);
        let Ok(vec) = decompressed else {
            if self.automatic_reconnect {
                self.session_id = None;
                self.schedule_reconnect().await;
                return Ok(None);
            }
            return Err("Broken frame".into());
        };
        let text = String::from_utf8(vec)
            .map_err(|e| BoxedError::from(format!("Invalid utf8 payload: {}", e)))?;

        let jd = &mut serde_json::Deserializer::from_str(&text);
        let result: Result<GatewayPayload, _> = serde_path_to_error::deserialize(jd);
        let payload = match result {
            Ok(payload) => payload,
            Err(err) => {
                return Err(BoxedError::from(format!(
                    "Failed to deserialize payload: {}",
                    err
                )));
            }
        };

        if let Some(sequence) = payload.s {
            self.last_sequence.store(sequence, Ordering::Relaxed);
        }

        // GW asks for a heartbeat
        if payload.op == 1 {
            self.send_heartbeat().await?;
            return Ok(None);
        }

        if payload.t.as_deref() == Some("READY") {
            self.client_state.update(&payload.d);
            self.account = payload.d["user_settings_proto"]
                .as_str()
                .and_then(AccountPresence::from_proto)
                .unwrap_or_default();
            self.account.status.get_or_insert(StatusType::Online);
        }

        if payload.t.as_deref() == Some("USER_SETTINGS_PROTO_UPDATE")
            && payload.d["settings"]["type"] == 1
            && let Some(account) = payload.d["settings"]["proto"]
                .as_str()
                .and_then(AccountPresence::from_proto)
        {
            self.account = AccountPresence {
                status: account.status.or(self.account.status),
                custom_status: account.custom_status,
            };
        }

        let new_guilds = self.subscriptions.update(payload.t.as_deref(), &payload.d);

        let event = parse_gateway_payload(payload)?;

        #[cfg(feature = "debug_events")]
        if let Event::ParseError(ref e) = event {
            match e.dump_to("failed_events") {
                Ok(path) => eprintln!(
                    "[debug_events] {} failed to parse ({} at '{}') -> {}",
                    e.event_type,
                    e.error,
                    e.path,
                    path.display()
                ),
                Err(io) => eprintln!(
                    "[debug_events] {} failed to parse and could not be dumped: {}",
                    e.event_type, io
                ),
            }
        }

        match &event {
            Event::Ready(ready) => {
                self.session_id = Some(ready.session_id.clone());
                self.analytics_token = Some(ready.analytics_token.clone());
                self.auth_session_id_hash = Some(ready.auth_session_id_hash.clone());
                self.resume_gateway_url = Some(ready.resume_gateway_url.clone());
                self.heartbeat_ack.store(true, Ordering::Release);
                self.after_ready().await?;
            }
            Event::Resumed(_) => {
                self.after_resumed().await?;
            }
            Event::HeartbeatAck(_) => {
                self.heartbeat_ack.store(true, Ordering::Release);
            }
            Event::AuthSessionChange(session_change) => {
                self.auth_session_id_hash = Some(session_change.auth_session_id_hash.clone());
            }
            Event::InvalidSession(_) => {
                if self.automatic_reconnect {
                    // Phoenix never waits, this avoids an endless identify loop
                    let wait = if self.invalid_sessions > 0 { 5 } else { 0 };
                    self.invalid_sessions += 1;
                    self.identify_at = Some(Instant::now() + Duration::from_secs(wait));
                }
            }
            Event::GatewayReconnect(_) => {
                if self.automatic_reconnect {
                    self.close_for_reconnect().await;
                    self.reconnect_at = Some(Instant::now());
                }
            }
            _ => {}
        }
        self.bulk_guild_subscribe(new_guilds).await?;

        Ok(Some(event))
    }

    async fn handle_close(&mut self, frame: Option<CloseFrame>) -> BoxedResult<()> {
        let code = frame.as_ref().map(|frame| u16::from(frame.code));
        if code == Some(4004) {
            self.auth_failed = true;
            self.teardown_connection().await;
            return Ok(());
        }
        if self.automatic_reconnect {
            // invalid seq and session timeout, Phoenix identifies again
            if matches!(code, Some(4007 | 4009)) {
                self.session_id = None;
            }
            self.schedule_reconnect().await;
            return Ok(());
        }
        self.teardown_connection().await;
        Err(format!("Closed: {:?}", frame).into())
    }

    async fn after_ready(&mut self) -> BoxedResult<()> {
        self.invalid_sessions = 0;
        self.reset_backoff();
        self.last_voice_state = NO_VOICE.to_string();
        self.send_text(create_op_41(
            self.client_session.heartbeat_started_at.timestamp_millis() as u64,
            &self.client_session.client_heartbeat_session_id.to_string(),
            &self.client_session.client_launch_id.to_string(),
        ))
        .await?;
        self.send_heartbeat().await?;
        self.send_text(NO_VOICE.to_string()).await?;
        // Phoenix only sends it when the account is not "plain" online
        let activities = self.presence_activities();
        let status = self.current_status();
        if status == StatusType::Online && activities.is_empty() {
            return Ok(());
        }
        self.send_text(create_op_3(
            self.idling_millis,
            activities,
            status,
            self.afk,
        ))
        .await
    }

    async fn after_resumed(&mut self) -> BoxedResult<()> {
        self.reset_backoff();
        self.send_text(self.last_voice_state.clone()).await?;
        self.send_text(create_op_3(
            self.idling_millis,
            self.presence_activities(),
            self.current_status(),
            self.afk,
        ))
        .await
    }

    // the status you chose, or the one saved in the account
    fn current_status(&self) -> StatusType {
        match self.status {
            Unknown => self.account.status.unwrap_or(Unknown),
            status => status,
        }
    }

    fn presence_activities(&self) -> Vec<PresenceActivity<'_>> {
        presence_activities(&self.account, &self.activities)
    }
}

impl Drop for GatewayClient {
    fn drop(&mut self) {
        if let Some(handle) = self.heartbeat_handle.take() {
            handle.abort();
        }
    }
}
