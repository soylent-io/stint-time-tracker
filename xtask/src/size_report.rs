//! `cargo xtask size-report`: one binary's size against the target, for CI job
//! summaries. A miss is a warning, never a failure.

use std::io::Write;
use std::path::Path;

use crate::targets::fmt_mb;

pub fn run(bin: &Path, label: Option<&str>) -> Result<(), String> {
    let target = crate::load_targets()?.binary;
    let size = std::fs::metadata(bin)
        .map_err(|e| format!("{}: {e}", bin.display()))?
        .len();
    let label = label.map_or_else(|| bin.display().to_string(), str::to_owned);
    let summary = summary(&label, size, target);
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
            println!("::warning title=Binary size::{warning}");
        } else {
            println!("warning: {warning}");
        }
    }
    Ok(())
}

fn summary(label: &str, size: u64, target: u64) -> String {
    format!(
        "### Binary size: {label}\n\n| Size | Target |\n|---|---|\n| {} ({size} B) | ~{} |\n",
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
            summary("stint", 5 * MB, 20 * MB),
            "### Binary size: stint\n\n| Size | Target |\n|---|---|\n| 5.0 MB (5242880 B) | ~20.0 MB |\n"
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
