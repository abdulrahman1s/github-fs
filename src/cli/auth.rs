use std::process::Command;

use anyhow::{Context, Result, anyhow};

use crate::config::{
    Config,
    token::{self, Source},
};
use crate::github::GithubClient;

/// `ghfs auth login`: sign in through the GitHub CLI. gh keeps the token, so
/// ghfs has no credential of its own to store, renew or protect.
pub async fn login(cfg: Config) -> Result<()> {
    if token::from_gh_cli().is_none() {
        let status = Command::new("gh")
            .args(["auth", "login", "--hostname", "github.com", "--web"])
            .status()
            .context(
                "cannot run the GitHub CLI; install `gh` (https://cli.github.com) \
                 or set a token instead",
            )?;
        if !status.success() {
            return Err(anyhow!("`gh auth login` did not finish"));
        }
    }

    status(None, cfg).await
}

/// `ghfs auth status`: who ghfs is signed in as, and which source won.
pub async fn status(cli_token: Option<String>, cfg: Config) -> Result<()> {
    let (token, source) = token::find(cli_token, &cfg).ok_or_else(|| token::missing(&cfg))?;
    let user = GithubClient::new(token)?
        .whoami()
        .await
        .with_context(|| format!("GitHub did not accept the token from: {source}"))?;

    println!("Logged in as: {}", user.login);
    println!("Token from:   {source}");
    if source != Source::GhCli && token::from_gh_cli().is_some() {
        println!("The GitHub CLI is signed in too, but is only used when no other token is set.");
    }
    Ok(())
}
