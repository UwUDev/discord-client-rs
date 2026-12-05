#[tokio::main]
async fn main() -> Result<(), reqwest::Error> {
    let client = discord_client_network::http::client_builder().build()?;
    let body = client
        .get("https://pingly.us.kg/api/all")
        .send()
        .await?
        .text()
        .await?;
    println!("{body}");
    Ok(())
}
