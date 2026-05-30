use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::config::Config;

/// `ghfs list` — list all locally cloned repos in the clone store with their
/// checked-out branch and disk footprint.
pub fn run(cfg: Config, cache_dir_override: Option<PathBuf>) -> Result<()> {
    let cache_dir = cache_dir_override.unwrap_or_else(|| cfg.cache_dir.clone());
    let clone_root = cache_dir.join("clones");

    if !clone_root.exists() {
        println!(
            "no local clones (clone store not yet created at {})",
            clone_root.display()
        );
        return Ok(());
    }

    let mut entries = collect_clones(&clone_root)
        .with_context(|| format!("reading clone store at {}", clone_root.display()))?;

    if entries.is_empty() {
        println!("no local clones in {}", clone_root.display());
        return Ok(());
    }

    entries.sort_by(|a, b| a.owner.cmp(&b.owner).then(a.repo.cmp(&b.repo)));

    let repo_col = entries
        .iter()
        .map(|e| e.owner.len() + 1 + e.repo.len())
        .max()
        .unwrap_or(0)
        .max(4); // at least "repo" header width
    let branch_col = entries
        .iter()
        .map(|e| e.branch.len())
        .max()
        .unwrap_or(0)
        .max(6); // at least "branch" header width

    println!(
        "{:<repo_col$}  {:<branch_col$}  {:>9}",
        "REPO", "BRANCH", "SIZE",
    );
    println!("{}", "-".repeat(repo_col + 2 + branch_col + 2 + 9));

    for e in &entries {
        let repo = format!("{}/{}", e.owner, e.repo);
        println!(
            "{:<repo_col$}  {:<branch_col$}  {:>9}",
            repo,
            e.branch,
            humanize_bytes(e.size),
        );
    }

    let total: u64 = entries.iter().map(|e| e.size).sum();
    println!(
        "\n{} clone{}, {} total",
        entries.len(),
        if entries.len() == 1 { "" } else { "s" },
        humanize_bytes(total)
    );

    Ok(())
}

struct CloneEntry {
    owner: String,
    repo: String,
    branch: String,
    size: u64,
}

fn collect_clones(clone_root: &Path) -> std::io::Result<Vec<CloneEntry>> {
    let mut out = Vec::new();
    for owner_entry in std::fs::read_dir(clone_root)? {
        let owner_entry = owner_entry?;
        if !owner_entry.file_type()?.is_dir() {
            continue;
        }
        let owner = owner_entry.file_name().to_string_lossy().into_owned();
        for repo_entry in std::fs::read_dir(owner_entry.path())? {
            let repo_entry = repo_entry?;
            if !repo_entry.file_type()?.is_dir() {
                continue;
            }
            let path = repo_entry.path();
            // Skip partial or non-clone directories (same sentinel as CloneStore::has_clone).
            if !path.join(".git").join("HEAD").exists() {
                continue;
            }
            let repo = repo_entry.file_name().to_string_lossy().into_owned();
            let branch = read_head_branch(&path.join(".git").join("HEAD"))
                .unwrap_or_else(|| "(detached)".to_owned());
            let size = dir_size(&path).unwrap_or(0);
            out.push(CloneEntry {
                owner: owner.clone(),
                repo,
                branch,
                size,
            });
        }
    }
    Ok(out)
}

/// Read the checked-out branch name from `.git/HEAD`. Returns `None` for
/// detached HEADs (where the file contains a bare commit SHA instead of
/// `ref: refs/heads/<branch>`).
fn read_head_branch(head_path: &Path) -> Option<String> {
    let contents = std::fs::read_to_string(head_path).ok()?;
    let line = contents.trim();
    let branch = line.strip_prefix("ref: refs/heads/")?;
    Some(branch.to_owned())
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
    use std::fs;
    use tempfile::tempdir;

    fn make_fake_clone(clone_root: &Path, owner: &str, repo: &str, branch: &str) {
        let repo_dir = clone_root.join(owner).join(repo);
        let git_dir = repo_dir.join(".git");
        fs::create_dir_all(&git_dir).unwrap();
        fs::write(git_dir.join("HEAD"), format!("ref: refs/heads/{branch}\n")).unwrap();
        fs::write(repo_dir.join("file.txt"), b"hello").unwrap();
    }

    #[test]
    fn collect_clones_finds_valid_clones() {
        let root = tempdir().unwrap();
        make_fake_clone(root.path(), "acme", "widgets", "main");
        make_fake_clone(root.path(), "acme", "api", "dev");

        let mut clones = collect_clones(root.path()).unwrap();
        clones.sort_by(|a, b| a.repo.cmp(&b.repo));
        assert_eq!(clones.len(), 2);
        assert_eq!(clones[0].repo, "api");
        assert_eq!(clones[0].branch, "dev");
        assert_eq!(clones[1].repo, "widgets");
        assert_eq!(clones[1].branch, "main");
    }

    #[test]
    fn collect_clones_skips_dirs_without_git_head() {
        let root = tempdir().unwrap();
        // Create an owner dir with a repo dir that has no .git/HEAD
        fs::create_dir_all(root.path().join("acme").join("partial")).unwrap();
        let clones = collect_clones(root.path()).unwrap();
        assert!(clones.is_empty());
    }

    #[test]
    fn read_head_branch_parses_ref_line() {
        let dir = tempdir().unwrap();
        let p = dir.path().join("HEAD");
        fs::write(&p, "ref: refs/heads/main\n").unwrap();
        assert_eq!(read_head_branch(&p), Some("main".to_owned()));
    }

    #[test]
    fn read_head_branch_returns_none_for_detached() {
        let dir = tempdir().unwrap();
        let p = dir.path().join("HEAD");
        fs::write(&p, "abc123def456abc123def456abc123def456abc1\n").unwrap();
        assert_eq!(read_head_branch(&p), None);
    }

    #[test]
    fn humanize_bytes_picks_unit() {
        assert_eq!(humanize_bytes(0), "0 B");
        assert_eq!(humanize_bytes(1023), "1023 B");
        assert_eq!(humanize_bytes(1024), "1.0 KiB");
        assert_eq!(humanize_bytes(5 * 1024 * 1024), "5.0 MiB");
    }
}
