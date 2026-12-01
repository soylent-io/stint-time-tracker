//! Test-only access to secrets in `.env` (API spikes and `#[ignore]`d contract
//! tests). The file lives in the main clone; worktrees find it through
//! `git rev-parse --git-common-dir` and fall back to their own `.env`.
//! Values are never printed: a missing key skips the test with its *name*.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The `.env` to read when running in `dir`: the main clone's (parent of the
/// git common dir), else one in `dir`'s worktree root.
pub fn find_env_file(dir: &Path) -> Option<PathBuf> {
    let git = |args: &[&str]| {
        let out = Command::new("git")
            .args(args)
            .current_dir(dir)
            .output()
            .ok()?;
        out.status
            .success()
            .then(|| PathBuf::from(String::from_utf8_lossy(&out.stdout).trim()))
    };
    let main = git(&["rev-parse", "--path-format=absolute", "--git-common-dir"])
        .and_then(|common| common.parent().map(|p| p.join(".env")));
    let worktree = git(&["rev-parse", "--show-toplevel"]).map(|top| top.join(".env"));
    [main, worktree, Some(dir.join(".env"))]
        .into_iter()
        .flatten()
        .find(|p| p.is_file())
}

/// `KEY=value` lines; `#` comments, blank lines and surrounding quotes ignored.
pub fn parse(text: &str) -> HashMap<String, String> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| {
            let v = v.trim();
            let v = v
                .strip_prefix('"')
                .and_then(|v| v.strip_suffix('"'))
                .unwrap_or(v);
            (k.trim().to_owned(), v.to_owned())
        })
        .collect()
}

/// A variable from the process environment or `.env`; empty counts as missing.
pub fn var(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .or_else(|| {
            let dir = std::env::current_dir().ok()?;
            let text = std::fs::read_to_string(find_env_file(&dir)?).ok()?;
            parse(&text).remove(name)
        })
        .filter(|v| !v.is_empty())
}

/// The values of `names`, or `None` after printing which names are missing.
pub fn require(names: &[&str]) -> Option<Vec<String>> {
    let values: Vec<_> = names.iter().map(|n| var(n)).collect();
    let missing: Vec<_> = names
        .iter()
        .zip(&values)
        .filter(|(_, v)| v.is_none())
        .map(|(n, _)| *n)
        .collect();
    if missing.is_empty() {
        Some(values.into_iter().flatten().collect())
    } else {
        eprintln!("skipped: {} not set (see dot.env)", missing.join(", "));
        None
    }
}

/// Values of the named variables, or returns from the test with a skip message.
///
/// ```ignore
/// let [id, secret] = require_env!("JIBBLE_CLIENT_ID", "JIBBLE_CLIENT_SECRET");
/// ```
#[macro_export]
macro_rules! require_env {
    ($($name:literal),+ $(,)?) => {{
        let Some(values) = $crate::test_env::require(&[$($name),+]) else { return };
        let Ok(values) = values.try_into() else { unreachable!() };
        values
    }};
}

#[cfg(test)]
mod tests {
    use super::*;

    fn git(dir: &Path, args: &[&str]) {
        let ok = Command::new("git")
            .args(args)
            .current_dir(dir)
            .env("GIT_AUTHOR_NAME", "t")
            .env("GIT_AUTHOR_EMAIL", "t@example.com")
            .env("GIT_COMMITTER_NAME", "t")
            .env("GIT_COMMITTER_EMAIL", "t@example.com")
            .output()
            .unwrap()
            .status
            .success();
        assert!(ok, "git {args:?}");
    }

    /// A main clone with one commit and a linked worktree.
    fn repo() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let main = tmp.path().join("main");
        std::fs::create_dir(&main).unwrap();
        git(&main, &["init", "-q"]);
        std::fs::write(main.join("README"), "x").unwrap();
        git(&main, &["add", "README"]);
        git(&main, &["commit", "-q", "-m", "init"]);
        let wt = tmp.path().join("wt");
        git(&main, &["worktree", "add", "-q", wt.to_str().unwrap()]);
        (tmp, main, wt)
    }

    #[test]
    fn worktree_finds_main_clone_env() {
        let (_tmp, main, wt) = repo();
        std::fs::write(main.join(".env"), "A=1\n").unwrap();
        std::fs::write(wt.join(".env"), "A=2\n").unwrap();
        let sub = wt.join("crates");
        std::fs::create_dir(&sub).unwrap();
        let found = find_env_file(&sub).unwrap();
        assert_eq!(
            found.canonicalize().unwrap(),
            main.join(".env").canonicalize().unwrap()
        );
    }

    #[test]
    fn falls_back_to_worktree_env() {
        let (_tmp, _main, wt) = repo();
        std::fs::write(wt.join(".env"), "A=2\n").unwrap();
        let found = find_env_file(&wt).unwrap();
        assert_eq!(
            found.canonicalize().unwrap(),
            wt.join(".env").canonicalize().unwrap()
        );
    }

    #[test]
    fn no_env_file() {
        let (_tmp, _main, wt) = repo();
        assert_eq!(find_env_file(&wt), None);
    }

    #[test]
    fn parses_comments_quotes_and_empty_values() {
        let vars = parse("# c\nA=1\n\nB=\"two words\"\nC=\n  D = x=y \n");
        assert_eq!(vars["A"], "1");
        assert_eq!(vars["B"], "two words");
        assert_eq!(vars["C"], "");
        assert_eq!(vars["D"], "x=y");
    }

    #[test]
    fn missing_names_are_reported_without_values() {
        assert_eq!(require(&["STINT_TEST_SURELY_UNSET_VAR"]), None);
    }

    #[test]
    fn macro_returns_early_when_missing() {
        fn run() -> Option<bool> {
            let mut reached = None;
            (|| {
                let [_v] = require_env!("STINT_TEST_SURELY_UNSET_VAR");
                reached = Some(true);
            })();
            reached
        }
        assert_eq!(run(), None);
    }
}
