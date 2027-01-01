use std::fmt;
use std::process::{Command, Stdio};

use anyhow::{Result, anyhow};

use super::Config;

#[derive(Clone)]
pub struct Token(String);

impl Token {
    pub fn new(s: impl Into<String>) -> Self {
        Self(s.into())
    }

    pub fn expose(&self) -> &str {
        &self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl fmt::Debug for Token {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = &self.0;
        if s.is_empty() {
            return f.write_str("Token(<empty>)");
        }
        // Only show a short prefix when the token is clearly longer than the
        // prefix — otherwise we'd expose the whole secret. Real GitHub tokens
        // are >=40 chars, so anything shorter is either a placeholder or noise
        // and gets fully redacted.
        if s.len() <= 8 {
            return write!(f, "Token(***[{} chars])", s.len());
        }
        write!(f, "Token({}***[{} chars])", &s[..4], s.len())
    }
}

impl fmt::Display for Token {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("<redacted>")
    }
}

/// The token of `gh auth login`, wherever gh keeps it (its config file or the
/// system keyring). `None` when gh is not installed or nobody is signed in.
pub fn from_gh_cli() -> Option<Token> {
    read_token_from(Command::new("gh").args(["auth", "token", "--hostname", "github.com"]))
}

fn read_token_from(command: &mut Command) -> Option<Token> {
    let output = command
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()
        .filter(|output| output.status.success())?;
    let token = String::from_utf8(output.stdout).ok()?;
    Some(Token::new(token.trim())).filter(|token| !token.is_empty())
}

/// Where a token came from, for messages that must not show the token itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Flag,
    GhfsEnv,
    GithubEnv,
    ConfigFile,
    GhCli,
}

impl fmt::Display for Source {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Flag => "--token",
            Self::GhfsEnv => "GHFS_TOKEN env var",
            Self::GithubEnv => "GITHUB_TOKEN env var",
            Self::ConfigFile => "config file",
            Self::GhCli => "GitHub CLI",
        })
    }
}

/// The token to use and its source: `--token`, then env vars and config file
/// (already merged in `cfg`), then the GitHub CLI. gh comes last, so that a
/// token chosen for ghfs, perhaps with fewer rights, is never replaced by gh's.
pub fn find(cli: Option<String>, cfg: &Config) -> Option<(Token, Source)> {
    find_with(cli, cfg, from_gh_cli)
}

fn find_with(
    cli: Option<String>,
    cfg: &Config,
    gh: impl FnOnce() -> Option<Token>,
) -> Option<(Token, Source)> {
    if let Some(token) = cli.filter(|s| !s.is_empty()) {
        return Some((Token::new(token), Source::Flag));
    }
    if let Some(token) = &cfg.token {
        return Some((token.clone(), configured_source()));
    }
    gh().map(|token| (token, Source::GhCli))
}

/// Mirrors the precedence in `config::resolve` (GHFS_TOKEN > GITHUB_TOKEN > file).
fn configured_source() -> Source {
    let is_set = |name| std::env::var(name).is_ok_and(|v| !v.is_empty());
    if is_set("GHFS_TOKEN") {
        Source::GhfsEnv
    } else if is_set("GITHUB_TOKEN") {
        Source::GithubEnv
    } else {
        Source::ConfigFile
    }
}

pub fn require(cli: Option<String>, cfg: &Config) -> Result<Token> {
    find(cli, cfg)
        .map(|(token, _)| token)
        .ok_or_else(|| missing(cfg))
}

pub fn missing(cfg: &Config) -> anyhow::Error {
    let hint = if cfg.config_file_present {
        "config file is present but no `token` key was set"
    } else {
        "no config file found"
    };
    anyhow!(
        "no GitHub token available ({hint}). \
         Sign in with `ghfs auth login`, pass --token, set GHFS_TOKEN or GITHUB_TOKEN, \
         or add `token = \"ghp_...\"` to ~/.config/ghfs/config.toml"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_does_not_leak_full_token() {
        let t = Token::new("ghp_abcdef1234567890");
        let d = format!("{t:?}");
        assert!(!d.contains("abcdef"), "Debug leaked secret: {d}");
        assert!(!d.contains("1234567890"), "Debug leaked secret: {d}");
        assert!(
            d.contains("ghp_"),
            "Debug should keep short prefix for debugging: {d}"
        );
        assert!(d.contains("20"), "Debug should report length: {d}");
    }

    #[test]
    fn debug_handles_empty() {
        let t = Token::new("");
        let d = format!("{t:?}");
        assert!(d.contains("empty"), "got {d}");
    }

    #[test]
    fn debug_fully_redacts_short_tokens() {
        // Anything <= 8 chars never shows even a prefix — short strings are
        // typically placeholders or test values; protecting them costs us
        // nothing and avoids accidental leaks.
        let t = Token::new("ab");
        let d = format!("{t:?}");
        assert!(!d.contains("ab"), "short token leaked: {d}");
        assert!(d.contains("2 chars"));
    }

    #[test]
    fn debug_realistic_token_keeps_prefix_only() {
        // 40-char fake — typical PAT length.
        let t = Token::new("ghp_abcdefghijklmnopqrstuvwxyz0123456789AB");
        let d = format!("{t:?}");
        assert!(d.contains("ghp_"));
        assert!(!d.contains("abcdefghij"), "secret leaked: {d}");
        assert!(!d.contains("0123456789"), "secret leaked: {d}");
    }

    #[test]
    fn display_fully_redacts() {
        let t = Token::new("ghp_secret_value");
        let d = format!("{t}");
        assert!(!d.contains("secret"), "Display leaked secret: {d}");
        assert!(!d.contains("ghp_"), "Display leaked secret: {d}");
        assert_eq!(d, "<redacted>");
    }

    #[test]
    fn expose_returns_underlying_value() {
        let t = Token::new("ghp_x");
        assert_eq!(t.expose(), "ghp_x");
    }

    fn cfg_with(token: Option<&str>) -> Config {
        Config {
            token: token.map(Token::new),
            ..crate::config::resolve(Default::default(), &Default::default(), false)
        }
    }

    fn gh_token() -> Option<Token> {
        Some(Token::new("from-gh"))
    }

    #[test]
    fn flag_wins_over_config_and_gh() {
        let cfg = cfg_with(Some("from-cfg"));
        let (token, source) = find_with(Some("from-cli".into()), &cfg, gh_token).unwrap();
        assert_eq!(token.expose(), "from-cli");
        assert_eq!(source, Source::Flag);
    }

    #[test]
    fn configured_token_wins_without_asking_gh() {
        let cfg = cfg_with(Some("from-cfg"));
        // An empty --token counts as absent.
        for cli in [None, Some(String::new())] {
            let (token, _) = find_with(cli, &cfg, || panic!("gh must not run")).unwrap();
            assert_eq!(token.expose(), "from-cfg");
        }
    }

    #[test]
    fn gh_is_used_when_nothing_else_is_set() {
        let (token, source) = find_with(None, &cfg_with(None), gh_token).unwrap();
        assert_eq!(token.expose(), "from-gh");
        assert_eq!(source, Source::GhCli);
    }

    #[test]
    fn none_when_nothing_available() {
        assert!(find_with(None, &cfg_with(None), || None).is_none());
    }

    #[test]
    fn command_output_is_trimmed() {
        let token = read_token_from(Command::new("sh").args(["-c", "echo gho_x"])).unwrap();
        assert_eq!(token.expose(), "gho_x");
    }

    #[test]
    fn failed_empty_or_missing_command_gives_no_token() {
        for script in ["echo gho_x; exit 1", "echo"] {
            assert!(read_token_from(Command::new("sh").args(["-c", script])).is_none());
        }
        assert!(read_token_from(&mut Command::new("ghfs-no-such-program")).is_none());
    }
}
