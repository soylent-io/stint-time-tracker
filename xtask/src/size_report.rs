//! `cargo xtask size-report`: one binary's or installer's size against its
//! target, for CI job summaries. A miss is a warning, never a failure.

use std::io::Write;
use std::path::Path;

use crate::targets::{Targets, fmt_mb};

/// What is measured; selects the target and the wording.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Binary,
    Installer,
}

impl Kind {
    const fn title(self) -> &'static str {
        match self {
            Self::Binary => "Binary size",
            Self::Installer => "Installer size",
        }
    }

    const fn target(self, targets: &Targets) -> u64 {
        match self {
            Self::Binary => targets.binary,
            Self::Installer => targets.installer,
        }
    }
}

pub fn run(kind: Kind, file: &Path, label: Option<&str>) -> Result<(), String> {
    let target = kind.target(&crate::load_targets()?);
    let size = std::fs::metadata(file)
        .map_err(|e| format!("{}: {e}", file.display()))?
        .len();
    let label = label.map_or_else(|| file.display().to_string(), str::to_owned);
    let summary = summary(kind, &label, size, target);
    match std::env::var_os("GITHUB_STEP_SUMMARY") {
        Some(path) => std::fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(&path)
            .and_then(|mut f| f.write_all(summary.as_bytes()))
            .map_err(|e| format!("writing job summary: {e}"))?,
        None => print!("{summary}"),
    }
    if let Some(warning) = warning(&label, size, target) {
        // GitHub Actions turns `::warning` lines into annotations.
        if std::env::var_os("GITHUB_ACTIONS").is_some() {
            println!("::warning title={}::{warning}", kind.title());
        } else {
            println!("warning: {warning}");
        }
    }
    Ok(())
}

fn summary(kind: Kind, label: &str, size: u64, target: u64) -> String {
    format!(
        "### {}: {label}\n\n| Size | Target |\n|---|---|\n| {} ({size} B) | ~{} |\n",
        kind.title(),
        fmt_mb(size),
        fmt_mb(target)
    )
}

fn warning(label: &str, size: u64, target: u64) -> Option<String> {
    (size > target).then(|| {
        format!(
            "{label} is {}, above the ~{} target",
            fmt_mb(size),
            fmt_mb(target)
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::targets::MB;

    #[test]
    fn summary_shows_size_and_target() {
        assert_eq!(
            summary(Kind::Binary, "stint", 5 * MB, 20 * MB),
            "### Binary size: stint\n\n| Size | Target |\n|---|---|\n| 5.0 MB (5242880 B) | ~20.0 MB |\n"
        );
    }

    #[test]
    fn installer_summary_has_its_title() {
        assert!(
            summary(Kind::Installer, "x.dmg", MB, 25 * MB).starts_with("### Installer size: x.dmg")
        );
    }

    #[test]
    fn warns_only_above_target() {
        assert_eq!(warning("stint", 20 * MB, 20 * MB), None);
        assert_eq!(
            warning("stint", 21 * MB, 20 * MB).as_deref(),
            Some("stint is 21.0 MB, above the ~20.0 MB target")
        );
    }
}
