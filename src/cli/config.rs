use anyhow::Result;

use crate::config::{CloneTrigger, CloneUrlProtocol, Config, GistVisibility, Owners, Visibility};

/// `ghfs config` — print the resolved configuration: effective values after
/// merging the config file, environment variables, and built-in defaults.
/// Shows the token source so the user can tell which credential won without
/// exposing the token value.
pub fn run(cfg: Config) -> Result<()> {
    let path_status = match Config::file_path() {
        Some(p) if p.exists() => format!("{} (found)", p.display()),
        Some(p) => format!("{} (not found, using defaults)", p.display()),
        None => "(XDG dirs unavailable, using defaults)".to_owned(),
    };

    let token_status = if cfg.token.is_some() {
        // Re-check env vars to surface which source won; mirrors the
        // precedence in config::resolve (GHFS_TOKEN > GITHUB_TOKEN > file).
        if std::env::var("GHFS_TOKEN").is_ok_and(|v| !v.is_empty()) {
            "set (GHFS_TOKEN env var)"
        } else if std::env::var("GITHUB_TOKEN").is_ok_and(|v| !v.is_empty()) {
            "set (GITHUB_TOKEN env var)"
        } else {
            "set (config file)"
        }
    } else {
        "(not set)"
    };

    let owners_str = match &cfg.owners {
        Owners::SelfOnly => "self-only".to_owned(),
        Owners::All => "all".to_owned(),
        Owners::List(list) => list.join(", "),
    };

    let visibility_str = match cfg.visibility {
        Visibility::All => "all",
        Visibility::PublicOnly => "public",
        Visibility::PrivateOnly => "private",
    };

    let trigger_str = match cfg.clone.trigger {
        CloneTrigger::Never => "never",
        CloneTrigger::OnList => "on_list",
        CloneTrigger::OnRead => "on_read",
        CloneTrigger::OnAccess => "on_access",
    };

    let depth_str = match cfg.clone.fetch_depth {
        Some(d) => format!("{d} commits"),
        None => "full history".to_owned(),
    };

    let protocol_str = match cfg.clone.url_protocol {
        CloneUrlProtocol::Https => "https",
        CloneUrlProtocol::Ssh => "ssh",
    };

    let refresh_str = match cfg.auto_refresh_interval_secs {
        Some(s) => format!("{s}s"),
        None => "disabled".to_owned(),
    };

    let mount_str = cfg
        .mount_path
        .as_deref()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| "(not set)".to_owned());

    let log_str = cfg
        .log_level
        .as_deref()
        .unwrap_or("(not set, default: ghfs=info,warn)");

    let gists_path_str = cfg
        .gists_path
        .as_deref()
        .unwrap_or("(disabled — set gists_path to enable)");

    let gists_visibility_str = match cfg.gists_visibility {
        GistVisibility::All => "all",
        GistVisibility::Public => "public",
        GistVisibility::Secret => "secret",
    };

    println!("config file:       {path_status}");
    println!("token:             {token_status}");
    println!("cache dir:         {}", cfg.cache_dir.display());
    println!("mount path:        {mount_str}");
    println!("log level:         {log_str}");
    println!("cache TTL:         {}s", cfg.cache_ttl_secs);
    println!("auto-refresh:      {refresh_str}");
    println!("owners:            {owners_str}");
    println!("include forks:     {}", cfg.include_forks);
    println!("visibility:        {visibility_str}");
    println!("gists path:        {gists_path_str}");
    println!("gists visibility:  {gists_visibility_str}");
    println!("clone trigger:     {trigger_str}");
    println!("clone depth:       {depth_str}");
    println!("clone protocol:    {protocol_str}");

    Ok(())
}
