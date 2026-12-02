use crate::events::structs::gateway::GatewayPayload;
use crate::utils::*;
use crate::zstd_stream::ZstdStream;
use crate::{BoxedError, BoxedResult};
use discord_client_network::headers::gateway_headers;
use discord_client_network::tungstenite::Message;
use discord_client_network::ws::{WebSocket, WsClient};
use discord_client_structs::parser::parse_id_from_token;
use discord_client_structs::structs::client::{BuildNumbers, ClientSession};
use discord_client_structs::structs::user::activity::Activity;
use discord_client_structs::structs::user::status::StatusType;
use discord_client_structs::structs::user::status::StatusType::Unknown;
use discord_client_utils::phoenix::{NATIVE_BUILD_NUMBER, build_numbers, identify_properties};
use futures_util::stream::{SplitSink, SplitStream};
use futures_util::{SinkExt, StreamExt, TryStreamExt};
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::Mutex;

// shared so that reconnections resume the TLS session
async fn open_websocket(url: String) -> BoxedResult<WebSocket> {
    static CLIENT: OnceLock<WsClient> = OnceLock::new();
    let client = CLIENT.get_or_init(WsClient::new);
    Ok(client.connect(&url, gateway_headers()).await?.0)
}

fn gateway_url(base: &str) -> String {
    format!("{base}?encoding=json&v=9&compress=zstd-stream")
}

fn encode_frame(payload: String) -> Message {
    Message::Text(payload.into())
}

fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

const QOS_VERSION: u32 = 31;
const NO_VOICE: &str = r#"{"op":4,"d":{"guild_id":null,"channel_id":null,"self_mute":false,"self_deaf":false,"self_video":false,"flags":2}}"#;

fn create_identify(
    token: &str,
    capabilities: u32,
    build: &BuildNumbers,
    session: &ClientSession,
) -> String {
    let d = json!({
        "token": token,
        "capabilities": capabilities,
        "properties": identify_properties(build, session),
        "presence": { "status": "unknown", "since": 0, "activities": [], "afk": false },
        "compress": false,
        "client_state": { "guild_versions": {} },
        // protobuf for "client is active"
        "qos_token": "CgIIAQ==",
    });
    json!({ "op": 2, "d": d }).to_string()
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

#[derive(Clone, Debug)]
pub struct GatewayClientBuilder {
    token: String,
    automatic_reconnect: bool,
    capabilities: u32,
    client_build_number: Option<u32>,
    native_build_number: Option<u32>,
    client_session: Option<ClientSession>,
}

impl GatewayClientBuilder {
    // use the same session as the REST client
    pub fn client_session(mut self, client_session: ClientSession) -> Self {
        self.client_session = Some(client_session);
        self
    }

    pub fn automatic_reconnect(mut self, automatic_reconnect: bool) -> Self {
        self.automatic_reconnect = automatic_reconnect;
        self
    }

    pub fn capabilities(mut self, capabilities: u32) -> Self {
        self.capabilities = capabilities;
        self
    }

    pub fn client_build_number(mut self, client_build_number: u32) -> Self {
        self.client_build_number = Some(client_build_number);
        self
    }

    pub fn native_build_number(mut self, native_build_number: u32) -> Self {
        self.native_build_number = Some(native_build_number);
        self
    }

    pub async fn connect(self) -> BoxedResult<GatewayClient> {
        GatewayClient::connect_with(self).await
    }
}

pub struct GatewayClient {
    token: String,
    pub user_id: u64,
    rx: Arc<Mutex<SplitStream<WebSocket>>>,
    tx: Arc<Mutex<SplitSink<WebSocket, Message>>>,
    decompressor: Arc<Mutex<ZstdStream>>,
    pub heartbeat_interval: u64,
    pub session_id: Option<String>,
    pub analytics_token: Option<String>,
    pub auth_session_id_hash: Option<String>,
    resume_gateway_url: Option<String>,
    capabilities: u32,
    build_number: u32,
    native_build_number: Option<u32>,
    last_sequence: Arc<AtomicU32>,
    heartbeat_ack: Arc<AtomicBool>,
    automatic_reconnect: bool,
    heartbeat_handle: Option<tokio::task::JoinHandle<()>>,
    pub status: StatusType,
    pub activities: Vec<Activity>,
    pub idling_millis: u64,
    pub afk: bool,
    client_session: ClientSession,
    connected_at: u64,
    last_voice_state: String,
}

impl GatewayClient {
    pub async fn connect(
        token: String,
        automatic_reconnect: bool,
        capabilities: u32,
        client_build_number: Option<u32>,
    ) -> BoxedResult<Self> {
        let mut builder = Self::builder(token)
            .automatic_reconnect(automatic_reconnect)
            .capabilities(capabilities);
        builder.client_build_number = client_build_number;
        builder.connect().await
    }

    pub fn builder(token: impl Into<String>) -> GatewayClientBuilder {
        GatewayClientBuilder {
            token: token.into(),
            automatic_reconnect: true,
            capabilities: 1767421,
            client_build_number: None,
            native_build_number: None,
            client_session: None,
        }
    }

    async fn connect_with(builder: GatewayClientBuilder) -> BoxedResult<Self> {
        let GatewayClientBuilder {
            token,
            automatic_reconnect,
            capabilities,
            client_build_number,
            native_build_number,
            client_session,
        } = builder;
        let user_id = parse_id_from_token(&token).map_err(|_| BoxedError::from("Invalid token"))?;

        let client_session = client_session.unwrap_or_else(ClientSession::new);
        let build = BuildNumbers::new(
            client_build_number.unwrap_or(build_numbers().client_build_number),
            Some(native_build_number.unwrap_or(NATIVE_BUILD_NUMBER)),
        );
        let build_number = build.client_build_number;

        let connected_at = now_millis();
        let websocket = open_websocket(gateway_url("wss://gateway.discord.gg/")).await?;
        let (mut tx, mut rx) = websocket.split();

        // Phoenix does not wait for hello
        let identify = create_identify(&token, capabilities, &build, &client_session);
        tx.send(encode_frame(identify))
            .await
            .map_err(|e| BoxedError::from(format!("Failed to send identify: {}", e)))?;

        let mut decompress = ZstdStream::new()?;
        let heartbeat_interval = read_hello(&mut rx, &mut decompress).await?;
        let tx = Arc::new(Mutex::new(tx));

        let last_sequence = Arc::new(AtomicU32::new(0));
        let heartbeat_ack = Arc::new(AtomicBool::new(true));

        let heartbeat_handle = Self::spawn_heartbeat(
            Arc::clone(&tx),
            Arc::clone(&last_sequence),
            Arc::clone(&heartbeat_ack),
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
            build_number,
            native_build_number,
            last_sequence,
            heartbeat_ack,
            automatic_reconnect,
            heartbeat_handle: Some(heartbeat_handle),
            status: Unknown,
            activities: Vec::new(),
            idling_millis: 0,
            afk: false,
            client_session,
            connected_at,
            last_voice_state: NO_VOICE.to_string(),
        })
    }

    fn spawn_heartbeat(
        tx: Arc<Mutex<SplitSink<WebSocket, Message>>>,
        last_sequence: Arc<AtomicU32>,
        heartbeat_ack: Arc<AtomicBool>,
        heartbeat_interval: u64,
    ) -> tokio::task::JoinHandle<()> {
        tokio::spawn(async move {
            let jitter = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.subsec_nanos() as u64 % 1000)
                .unwrap_or(0);

            let mut delay = heartbeat_interval * jitter / 1000;

            loop {
                tokio::time::sleep(tokio::time::Duration::from_millis(delay)).await;
                delay = heartbeat_interval;

                if !heartbeat_ack.swap(false, Ordering::AcqRel) {
                    let _ = tx.lock().await.close().await;
                    break;
                }

                let seq = match last_sequence.load(Ordering::Relaxed) {
                    0 => None,
                    seq => Some(seq),
                };
                let payload =
                    create_op_40(seq, QOS_VERSION, true, vec!["foregrounded".to_string()]);

                if tx.lock().await.send(encode_frame(payload)).await.is_err() {
                    break;
                }
            }
        })
    }

    async fn teardown_connection(&mut self) {
        if let Some(handle) = self.heartbeat_handle.take() {
            handle.abort();
        }
        let _ = self.tx.lock().await.close().await;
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
        tx.send(encode_frame(payload)).await?;

        let mut decompress = ZstdStream::new()?;
        let heartbeat_interval = read_hello(&mut rx, &mut decompress).await?;
        let tx = Arc::new(Mutex::new(tx));

        self.teardown_connection().await;

        self.tx = tx;
        self.rx = Arc::new(Mutex::new(rx));
        self.decompressor = Arc::new(Mutex::new(decompress));
        self.heartbeat_interval = heartbeat_interval;
        self.heartbeat_ack = Arc::new(AtomicBool::new(true));
        self.heartbeat_handle = Some(Self::spawn_heartbeat(
            Arc::clone(&self.tx),
            Arc::clone(&self.last_sequence),
            Arc::clone(&self.heartbeat_ack),
            heartbeat_interval,
        ));
        Ok(())
    }

    async fn resume_or_reconnect(&mut self) -> BoxedResult<()> {
        if self.session_id.is_some()
            && self.resume_gateway_url.is_some()
            && self.resume().await.is_ok()
        {
            return Ok(());
        }
        self.reconnect().await
    }

    pub async fn next_event(&mut self) -> BoxedResult<crate::events::Event> {
        loop {
            let message = {
                let mut rx_guard = self.rx.lock().await;
                rx_guard.next().await
            };

            let message = match message {
                Some(msg) => msg,
                None => {
                    if self.automatic_reconnect {
                        self.resume_or_reconnect().await?;
                        continue;
                    } else {
                        return Err("Connection closed".into());
                    }
                }
            };

            let message = match message {
                Ok(message) => message,
                Err(_) if self.automatic_reconnect => {
                    self.resume_or_reconnect().await?;
                    continue;
                }
                Err(e) => return Err(e.into()),
            };

            match message {
                Message::Text(text) => {
                    let payload: GatewayPayload = serde_json::from_str(&text).map_err(|e| {
                        BoxedError::from(format!("Failed to deserialize payload: {}", e))
                    })?;
                    return Ok(crate::events::parse_gateway_payload(payload)?);
                }
                Message::Binary(bin) => {
                    let mut decompress = self.decompressor.lock().await;

                    let vec = match decompress.decompress(&bin) {
                        Ok(vec) => vec,
                        Err(_) => {
                            drop(decompress);
                            if self.automatic_reconnect {
                                self.reconnect().await?;
                                continue;
                            }
                            return Err("Broken frame".into());
                        }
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

                    let event = crate::events::parse_gateway_payload(payload)?;

                    #[cfg(feature = "debug_events")]
                    if let crate::events::Event::ParseError(ref e) = event {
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
                        crate::events::Event::Ready(ready) => {
                            self.session_id = Some(ready.session_id.clone());
                            self.analytics_token = Some(ready.analytics_token.clone());
                            self.auth_session_id_hash = Some(ready.auth_session_id_hash.clone());
                            self.resume_gateway_url = Some(ready.resume_gateway_url.clone());
                            self.heartbeat_ack.store(true, Ordering::Release);
                            drop(decompress);
                            self.after_ready().await?;
                        }
                        crate::events::Event::Resumed(_) => {
                            drop(decompress);
                            self.after_resumed().await?;
                        }
                        crate::events::Event::HeartbeatAck(_) => {
                            self.heartbeat_ack.store(true, Ordering::Release);
                        }
                        crate::events::Event::AuthSessionChange(session_change) => {
                            self.auth_session_id_hash =
                                Some(session_change.auth_session_id_hash.clone());
                        }
                        crate::events::Event::InvalidSession(invalid) => {
                            if self.automatic_reconnect {
                                let resumable = invalid.resumable;
                                drop(decompress);
                                if resumable {
                                    self.resume().await?;
                                } else {
                                    self.reconnect().await?;
                                }
                            }
                        }
                        crate::events::Event::GatewayReconnect(_) => {
                            if self.automatic_reconnect {
                                drop(decompress);
                                self.resume_or_reconnect().await?;
                            }
                        }
                        _ => {}
                    }

                    return Ok(event);
                }
                Message::Close(frame) => {
                    if self.automatic_reconnect {
                        self.resume_or_reconnect().await?;
                        continue;
                    } else {
                        self.tx.lock().await.close().await?;
                        return Err(format!("Closed: {:?}", frame).into());
                    }
                }
                _ => {}
            }
        }
    }

    async fn after_ready(&mut self) -> BoxedResult<()> {
        self.last_voice_state = NO_VOICE.to_string();
        self.send_text(create_op_41(
            self.connected_at,
            &self.client_session.client_heartbeat_session_id.to_string(),
            &self.client_session.client_launch_id.to_string(),
        ))
        .await?;
        self.send_text(NO_VOICE.to_string()).await
    }

    async fn after_resumed(&mut self) -> BoxedResult<()> {
        self.send_text(self.last_voice_state.clone()).await?;
        if self.status != Unknown {
            self.send_text(create_op_3(
                self.idling_millis,
                self.activities.clone(),
                self.status,
                self.afk,
            ))
            .await?;
        }
        Ok(())
    }

    pub async fn graceful_shutdown(&mut self) -> BoxedResult<()> {
        if let Some(handle) = self.heartbeat_handle.take() {
            handle.abort();
        }
        let mut tx = self.tx.lock().await;
        tx.send(Message::Close(None)).await?;
        tx.close().await?;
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
        })
        .await?;
        new_client.status = self.status.clone();
        new_client.activities = self.activities.clone();
        new_client.idling_millis = self.idling_millis;
        new_client.afk = self.afk;

        self.teardown_connection().await;
        *self = new_client;
        Ok(())
    }

    pub async fn subscribe_member_list(
        &mut self,
        guild_id: u64,
        channels: &[(u64, Vec<[u32; 2]>)],
    ) -> BoxedResult<()> {
        let payload = create_op_14(guild_id, channels, true, false, true);

        self.tx.lock().await.send(encode_frame(payload)).await?;
        Ok(())
    }

    pub async fn bulk_guild_subscribe(&mut self, guild_ids: Vec<u64>) -> BoxedResult<()> {
        let payload = create_op_37(guild_ids);

        self.tx.lock().await.send(encode_frame(payload)).await?;
        Ok(())
    }

    pub async fn update_voice_state(
        &mut self,
        guild_id: Option<u64>,
        channel_id: Option<u64>,
        self_mute: bool,
        self_deaf: bool,
        self_video: Option<bool>,
    ) -> BoxedResult<()> {
        let payload = create_op_4(guild_id, channel_id, self_mute, self_deaf, self_video);
        self.last_voice_state = payload.clone();

        self.tx.lock().await.send(encode_frame(payload)).await?;
        Ok(())
    }

    pub async fn create_stream(
        &mut self,
        stream_type: &str,
        guild_id: Option<u64>,
        channel_id: u64,
        preferred_region: Option<&str>,
    ) -> BoxedResult<()> {
        let payload = create_op_18(stream_type, guild_id, channel_id, preferred_region);

        self.tx.lock().await.send(encode_frame(payload)).await?;
        Ok(())
    }

    pub async fn delete_stream(&mut self, stream_key: &str) -> BoxedResult<()> {
        let payload = create_stream_key_op(19, stream_key);

        self.tx.lock().await.send(encode_frame(payload)).await?;
        Ok(())
    }

    pub async fn watch_stream(&mut self, stream_key: &str) -> BoxedResult<()> {
        let payload = create_stream_key_op(20, stream_key);

        self.tx.lock().await.send(encode_frame(payload)).await?;
        Ok(())
    }

    pub async fn ping_stream_server(&mut self, stream_key: &str) -> BoxedResult<()> {
        let payload = create_stream_key_op(21, stream_key);

        self.tx.lock().await.send(encode_frame(payload)).await?;
        Ok(())
    }

    pub async fn set_stream_paused(&mut self, stream_key: &str, paused: bool) -> BoxedResult<()> {
        let payload = create_op_22(stream_key, paused);

        self.tx.lock().await.send(encode_frame(payload)).await?;
        Ok(())
    }

    async fn send_text(&mut self, payload: String) -> BoxedResult<()> {
        self.tx.lock().await.send(encode_frame(payload)).await?;
        Ok(())
    }

    pub async fn update_lobby_voice_states(
        &mut self,
        lobby_id: u64,
        self_mute: bool,
        self_deaf: bool,
        self_video: Option<bool>,
        preferred_region: Option<&str>,
    ) -> BoxedResult<()> {
        self.send_text(create_op_17(
            lobby_id,
            self_mute,
            self_deaf,
            self_video,
            preferred_region,
        ))
        .await
    }

    pub async fn ping_lobby_voice_server(&mut self, lobby_id: u64) -> BoxedResult<()> {
        self.send_text(create_op_42(lobby_id)).await
    }

    pub async fn request_forum_unreads(&mut self, payload: Value) -> BoxedResult<()> {
        self.send_text(create_op_28(payload)).await
    }

    pub async fn get_deleted_entity_ids_not_matching_hash(
        &mut self,
        guild_id: u64,
        channel_ids_hash: Option<&str>,
        role_ids_hash: Option<&str>,
        emoji_ids_hash: Option<&str>,
        sticker_ids_hash: Option<&str>,
    ) -> BoxedResult<()> {
        self.send_text(create_op_30(
            guild_id,
            channel_ids_hash,
            role_ids_hash,
            emoji_ids_hash,
            sticker_ids_hash,
        ))
        .await
    }

    pub async fn request_channel_info(
        &mut self,
        guild_id: u64,
        fields: Vec<String>,
    ) -> BoxedResult<()> {
        self.send_text(create_op_43(guild_id, fields)).await
    }

    pub async fn ping_voice_server(&mut self) -> BoxedResult<()> {
        self.send_text(create_op_5()).await
    }

    pub async fn request_call_connect(&mut self, channel_id: u64) -> BoxedResult<()> {
        self.send_text(create_op_13(channel_id)).await
    }

    pub async fn create_speed_test(&mut self, preferred_region: Option<&str>) -> BoxedResult<()> {
        self.send_text(create_op_32(preferred_region)).await
    }

    pub async fn delete_speed_test(&mut self) -> BoxedResult<()> {
        self.send_text(create_op_33()).await
    }

    pub async fn resync_guild_channels(
        &mut self,
        guild_id: u64,
        obfuscated_channel_ids: Vec<u64>,
    ) -> BoxedResult<()> {
        self.send_text(create_op_38(guild_id, obfuscated_channel_ids))
            .await
    }

    pub async fn request_channel_member_count(
        &mut self,
        guild_id: u64,
        channel_id: u64,
    ) -> BoxedResult<()> {
        self.send_text(create_op_39(guild_id, channel_id)).await
    }

    pub async fn update_time_spent_session_id(
        &mut self,
        initialization_timestamp: u64,
        session_id: &str,
        client_launch_id: &str,
    ) -> BoxedResult<()> {
        self.send_text(create_op_41(
            initialization_timestamp,
            session_id,
            client_launch_id,
        ))
        .await
    }

    pub async fn qos_heartbeat(
        &mut self,
        seq: Option<u32>,
        ver: u32,
        active: bool,
        reasons: Vec<String>,
    ) -> BoxedResult<()> {
        self.send_text(create_op_40(seq, ver, active, reasons))
            .await
    }

    pub async fn request_channel_statuses(&mut self, guild_id: u64) -> BoxedResult<()> {
        let payload = create_op_36(guild_id);

        self.tx.lock().await.send(encode_frame(payload)).await?;
        Ok(())
    }

    pub async fn request_last_messages(
        &mut self,
        guild_id: u64,
        channel_ids: Vec<u64>,
    ) -> BoxedResult<()> {
        let payload = create_op_34(guild_id, channel_ids);

        self.tx.lock().await.send(encode_frame(payload)).await?;
        Ok(())
    }

    pub async fn search_recent_members(
        &mut self,
        guild_id: u64,
        query: &str,
        continuation_token: Option<u64>,
        nonce: Option<&str>,
    ) -> BoxedResult<()> {
        let payload = create_op_35(guild_id, query, continuation_token, nonce);

        self.tx.lock().await.send(encode_frame(payload)).await?;
        Ok(())
    }

    pub async fn request_guild_members(
        &mut self,
        guild_id: u64,
        query: Option<&str>,
        limit: Option<u64>,
        presences: Option<bool>,
        user_ids: Option<Vec<u64>>,
        nonce: Option<&str>,
    ) -> BoxedResult<()> {
        if let Some(user_ids) = &user_ids {
            if user_ids.len() > 100 {
                return Err("User IDs can't be more than 100".into());
            }
        }

        let payload = create_op_8(guild_id, query, limit, presences, user_ids, nonce);

        self.tx.lock().await.send(encode_frame(payload)).await?;
        Ok(())
    }

    pub async fn send_remote_command<T: serde::Serialize>(
        &mut self,
        target_session_id: &str,
        payload: T,
    ) -> BoxedResult<()> {
        let payload = create_op_29(target_session_id, payload);

        self.tx.lock().await.send(encode_frame(payload)).await?;
        Ok(())
    }

    pub async fn request_soundboard_sounds(&mut self, guild_ids: Vec<u64>) -> BoxedResult<()> {
        let payload = create_op_31(guild_ids);

        self.tx.lock().await.send(encode_frame(payload)).await?;
        Ok(())
    }

    pub async fn update_presence(&mut self) -> BoxedResult<()> {
        let payload = create_op_3(
            self.idling_millis,
            self.activities.clone(),
            self.status,
            self.afk,
        );

        println!("Payload: {}", payload);

        self.tx.lock().await.send(encode_frame(payload)).await?;
        Ok(())
    }

    fn background_status(&self) -> StatusType {
        match self.status {
            StatusType::Unknown => StatusType::AFK,
            status => status,
        }
    }

    pub async fn set_game_activity(
        &mut self,
        name: &str,
        application_id: u64,
        state: Option<&str>,
    ) -> BoxedResult<()> {
        let status = self.background_status();
        self.send_text(create_game_presence(
            status,
            Some((name, application_id, state)),
        ))
        .await
    }

    pub async fn clear_game_activity(&mut self) -> BoxedResult<()> {
        let status = self.background_status();
        self.send_text(create_game_presence(status, None)).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identify_matches_phoenix() {
        let identify = create_identify("token", 1767421, &build_numbers(), &ClientSession::new());
        let json: Value = serde_json::from_str(&identify).unwrap();
        let keys = |v: &Value| v.as_object().unwrap().keys().cloned().collect::<Vec<_>>();
        assert_eq!(keys(&json), ["op", "d"]);
        assert_eq!(
            keys(&json["d"]).join(" "),
            "token capabilities properties presence compress client_state qos_token"
        );
        assert_eq!(
            keys(&json["d"]["properties"]).join(" "),
            "os browser release_channel client_version os_version os_version_is_release os_arch \
             app_arch system_locale has_client_mods design_id client_launch_id browser_user_agent \
             browser_version window_manager distro runtime_environment display_server \
             client_build_number native_build_number client_event_source launch_signature \
             client_heartbeat_session_id client_app_state is_fast_connect gateway_connect_reasons"
        );
    }
}
