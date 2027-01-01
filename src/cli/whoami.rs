use anyhow::Result;
use tracing::info;

use crate::config::{Config, token};
use crate::github::GithubClient;

pub async fn run(cli_token: Option<String>, cfg: Config) -> Result<()> {
    let token = token::require(cli_token, &cfg)?;

    info!("calling GET /user");
    let client = GithubClient::new(token)?;
    let user = client.whoami().await?;

    println!("Logged in as: {} (id={})", user.login, user.id);
    if let Some(name) = &user.name {
        println!("Name:         {name}");
    }
    if let Some(email) = &user.email {
        println!("Email:        {email}");
    }
    println!("Profile:      {}", user.html_url);
    Ok(())
}
