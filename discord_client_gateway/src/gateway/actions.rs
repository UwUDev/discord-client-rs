use super::GatewayClient;
use crate::BoxedResult;
use crate::payloads::*;
use discord_client_structs::structs::user::status::StatusType;
use serde_json::Value;
use std::sync::atomic::Ordering;

impl GatewayClient {
    // window is focused or not
    pub async fn set_active(&mut self, active: bool) -> BoxedResult<()> {
        let was_active = self.active.swap(active, Ordering::Relaxed);
        if active && !was_active {
            self.send_heartbeat().await?;
        }
        Ok(())
    }

    pub fn is_active(&self) -> bool {
        self.active.load(Ordering::Relaxed)
    }

    pub async fn subscribe_member_list(
        &mut self,
        guild_id: u64,
        channels: &[(u64, Vec<[u32; 2]>)],
    ) -> BoxedResult<()> {
        let payload = create_op_14(guild_id, channels, true, false, true);

        self.send_text(payload).await
    }

    pub async fn bulk_guild_subscribe(&mut self, guild_ids: Vec<u64>) -> BoxedResult<()> {
        for payload in self.subscriptions.payloads(&guild_ids) {
            self.send_text(payload).await?;
        }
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

        self.send_text(payload).await
    }

    pub async fn create_stream(
        &mut self,
        stream_type: &str,
        guild_id: Option<u64>,
        channel_id: u64,
        preferred_region: Option<&str>,
    ) -> BoxedResult<()> {
        let payload = create_op_18(stream_type, guild_id, channel_id, preferred_region);

        self.send_text(payload).await
    }

    pub async fn delete_stream(&mut self, stream_key: &str) -> BoxedResult<()> {
        let payload = create_stream_key_op(19, stream_key);

        self.send_text(payload).await
    }

    pub async fn watch_stream(&mut self, stream_key: &str) -> BoxedResult<()> {
        let payload = create_stream_key_op(20, stream_key);

        self.send_text(payload).await
    }

    pub async fn ping_stream_server(&mut self, stream_key: &str) -> BoxedResult<()> {
        let payload = create_stream_key_op(21, stream_key);

        self.send_text(payload).await
    }

    pub async fn set_stream_paused(&mut self, stream_key: &str, paused: bool) -> BoxedResult<()> {
        let payload = create_op_22(stream_key, paused);

        self.send_text(payload).await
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

        self.send_text(payload).await
    }

    pub async fn request_last_messages(
        &mut self,
        guild_id: u64,
        channel_ids: Vec<u64>,
    ) -> BoxedResult<()> {
        let payload = create_op_34(guild_id, channel_ids);

        self.send_text(payload).await
    }

    pub async fn search_recent_members(
        &mut self,
        guild_id: u64,
        query: &str,
        continuation_token: Option<u64>,
        nonce: Option<&str>,
    ) -> BoxedResult<()> {
        let payload = create_op_35(guild_id, query, continuation_token, nonce);

        self.send_text(payload).await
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

        self.send_text(payload).await
    }

    pub async fn send_remote_command<T: serde::Serialize>(
        &mut self,
        target_session_id: &str,
        payload: T,
    ) -> BoxedResult<()> {
        let payload = create_op_29(target_session_id, payload);

        self.send_text(payload).await
    }

    pub async fn request_soundboard_sounds(&mut self, guild_ids: Vec<u64>) -> BoxedResult<()> {
        let payload = create_op_31(guild_ids);

        self.send_text(payload).await
    }

    pub async fn update_presence(&mut self) -> BoxedResult<()> {
        let payload = create_op_3(
            self.idling_millis,
            self.presence_activities(),
            self.status,
            self.afk,
        );

        self.send_text(payload).await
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
