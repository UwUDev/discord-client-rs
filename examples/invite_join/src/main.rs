use discord_client_gateway::gateway::GatewayClient;
use discord_client_gateway::subscriptions::GuildSelection;
use discord_client_rest::captcha::{CaptchaRequiredError, SolvedCaptcha};
use discord_client_rest::rest::RestClient;
use discord_client_structs::structs::client::ClientSession;
use std::sync::Arc;
use tokio::sync::Mutex;

fn main() {
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .thread_stack_size(16 * 1024 * 1024)
        .build()
        .unwrap()
        .block_on(run());
}

async fn run() {
    let token = std::fs::read_to_string("token.txt").unwrap();

    let client_session = ClientSession::new();

    let rest_client = RestClient::connect(token.clone(), None, None, Some(client_session), None)
        .await
        .unwrap();

    let gateway_client = Arc::new(Mutex::new(
        GatewayClient::builder(token)
            .automatic_reconnect(false)
            .client_build_number(rest_client.build_numbers.client_build_number)
            .subscribe_guilds(GuildSelection::None)
            .follow_new_guilds(false)
            .connect()
            .await
            .unwrap(),
    ));

    let user_id = rest_client.user_id;
    println!("User ID: {}", user_id);

    for _ in 0..2 {
        let _ = gateway_client.lock().await.next_event().await.unwrap();
    }

    let session_id = gateway_client.lock().await.session_id.clone().unwrap();

    let gateway_client_clone = Arc::clone(&gateway_client);
    tokio::spawn(async move {
        loop {
            let _ = gateway_client_clone
                .lock()
                .await
                .next_event()
                .await
                .unwrap();
        }
    });

    //ask console for invite code
    let mut invite_code = String::new();
    println!("Enter invite code:");
    std::io::stdin().read_line(&mut invite_code).unwrap();
    invite_code = invite_code.trim().to_string();

    //get invite
    let invite = rest_client.invite().get_invite(invite_code).await.unwrap();
    println!(
        "Invite channel name: {}",
        invite.channel.clone().unwrap().name.unwrap()
    );

    //join invite
    match rest_client
        .invite()
        .join_invite(invite.clone(), session_id.clone(), None)
        .await
    {
        Ok(_) => {
            println!("Joined invite");
        }
        Err(err) => {
            if let Some(captcha) = err.downcast_ref::<CaptchaRequiredError>() {
                println!("Captcha required");
                println!("- Sitekey: {}", captcha.captcha_sitekey);
                println!("- URL: https://discord.com/channels/@me");
                println!("- RQ Data: {}", captcha.captcha_rqdata);
                let rqtoken = captcha.captcha_rqtoken.clone();

                let mut key = String::new();
                println!("Enter captcha key:");
                std::io::stdin().read_line(&mut key).unwrap();
                key = key.trim().to_string();

                let solved_captcha = SolvedCaptcha::new(key, rqtoken);

                match rest_client
                    .invite()
                    .join_invite(invite, session_id, Some(solved_captcha))
                    .await
                {
                    Ok(_) => {
                        println!("Joined invite");
                    }
                    Err(err) => {
                        println!("Error joining invite: {:?}", err);
                    }
                }
            } else {
                println!("Error joining invite: {:?}", err);
            }
        }
    }

    gateway_client
        .lock()
        .await
        .graceful_shutdown()
        .await
        .unwrap();
}
