use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow};

use crate::cli::promote::parse_fuse_path;
use crate::config::Config;

/// `ghfs rm <owner>/<repo>` — remove a locally cloned repo from the clone
/// store, freeing disk space. Database metadata (branch overrides, cached
/// repo list, tree cache) is left intact so a future `ghfs promote` or
/// mount can re-materialize without losing the configured branch preference.
pub fn run(cfg: Config, path_spec: PathBuf, cache_dir_override: Option<PathBuf>) -> Result<()> {
    let (owner, name) = parse_repo_spec(&path_spec)?;

    let cache_dir = cache_dir_override.unwrap_or_else(|| cfg.cache_dir.clone());
    let clone_path = cache_dir.join("clones").join(&owner).join(&name);

    // Use `.git/HEAD` as the sentinel — same check `CloneStore::has_clone` uses.
    if !clone_path.join(".git").join("HEAD").exists() {
        println!(
            "no local clone for {owner}/{name} (expected at {})",
            clone_path.display()
        );
        return Ok(());
    }

    let freed = dir_size(&clone_path).unwrap_or(0);
    std::fs::remove_dir_all(&clone_path)
        .with_context(|| format!("removing clone at {}", clone_path.display()))?;

    println!("removed {owner}/{name} ({})", humanize_bytes(freed));
    Ok(())
}

/// Accept either a path inside an active ghfs FUSE mount or a bare
/// `<owner>/<repo>` string. The FUSE-path branch lets the user tab-complete
/// the path; the `owner/repo` branch works when no mount is running.
fn parse_repo_spec(path: &Path) -> Result<(String, String)> {
    if let Ok(pair) = parse_fuse_path(path) {
        return Ok(pair);
    }

    let s = path.to_string_lossy();
    let s = s.trim_start_matches('/');
    let mut parts = s.splitn(3, '/');
    match (parts.next(), parts.next(), parts.next()) {
        (Some(owner), Some(repo), None) if !owner.is_empty() && !repo.is_empty() => {
            Ok((owner.to_owned(), repo.to_owned()))
        }
        _ => Err(anyhow!(
            "{} is neither inside an active ghfs mount nor a valid <owner>/<repo> pair",
            path.display()
        )),
    }
}

fn dir_size(path: &Path) -> std::io::Result<u64> {
    let mut total = 0u64;
    for entry in std::fs::read_dir(path)? {
        let entry = entry?;
        let meta = entry.metadata()?;
        if meta.is_dir() {
            total += dir_size(&entry.path())?;
        } else {
            total += meta.len();
        }
    }
    Ok(total)
}

fn humanize_bytes(n: u64) -> String {
    const UNITS: &[&str] = &["B", "KiB", "MiB", "GiB"];
    let mut size = n as f64;
    let mut unit = 0;
    while size >= 1024.0 && unit + 1 < UNITS.len() {
        size /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{n} B")
    } else {
        format!("{size:.1} {}", UNITS[unit])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_repo_spec_bare_owner_repo() {
        let (owner, repo) = parse_repo_spec(Path::new("acme/widgets")).unwrap();
        assert_eq!(owner, "acme");
        assert_eq!(repo, "widgets");
    }

    #[test]
    fn parse_repo_spec_rejects_too_many_components() {
        // Three components can't be parsed as owner/repo (and the path won't
        // be inside an active mount in tests, so the FUSE branch also fails).
        let result = parse_repo_spec(Path::new("a/b/c"));
        assert!(result.is_err());
    }

    #[test]
    fn parse_repo_spec_rejects_single_component() {
        let result = parse_repo_spec(Path::new("acme"));
        assert!(result.is_err());
    }

    #[test]
    fn humanize_bytes_picks_unit() {
        assert_eq!(humanize_bytes(0), "0 B");
        assert_eq!(humanize_bytes(512), "512 B");
        assert_eq!(humanize_bytes(2048), "2.0 KiB");
        assert_eq!(humanize_bytes(5 * 1024 * 1024), "5.0 MiB");
    }
}
