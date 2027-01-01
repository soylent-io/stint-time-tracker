//! App updates: versions and the signed update manifest. Fetching and
//! verifying (feature `update`) is for the desktop apps; mobile has stores.

use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

#[cfg(feature = "update")]
pub mod fetch;

/// File name of the manifest in a release.
pub const MANIFEST: &str = "latest.json";
/// Appended to the manifest's name (and URL) for its signature.
pub const SIGNATURE_SUFFIX: &str = ".minisig";

/// `X.Y.Z` or, for a release candidate, `X.Y.Z-rcN`. Ordered with `N` as a
/// number, unlike `SemVer`, and candidates before their final release.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Version {
    numbers: [u32; 3],
    stage: Stage,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Stage {
    Candidate(u32),
    Final,
}

impl Version {
    /// This app's (all crates share the workspace's version).
    pub fn current() -> Self {
        env!("CARGO_PKG_VERSION")
            .parse()
            .expect("X.Y.Z or X.Y.Z-rcN")
    }

    pub fn is_prerelease(self) -> bool {
        self.stage != Stage::Final
    }
}

impl FromStr for Version {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, String> {
        let parse = || {
            // `u32` also parses "+1".
            let number = |s: &str| {
                s.bytes()
                    .all(|b| b.is_ascii_digit())
                    .then(|| s.parse().ok())?
            };
            let (numbers, stage) = match s.split_once('-') {
                Some((numbers, rc)) => (numbers, Stage::Candidate(number(rc.strip_prefix("rc")?)?)),
                None => (s, Stage::Final),
            };
            let numbers: Vec<u32> = numbers.split('.').map(number).collect::<Option<_>>()?;
            Some(Self {
                numbers: numbers.try_into().ok()?,
                stage,
            })
        };
        parse().ok_or_else(|| format!("unreadable version {s:?}"))
    }
}

impl TryFrom<String> for Version {
    type Error = String;

    fn try_from(s: String) -> Result<Self, String> {
        s.parse()
    }
}

impl From<Version> for String {
    fn from(version: Version) -> Self {
        version.to_string()
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [major, minor, patch] = self.numbers;
        write!(f, "{major}.{minor}.{patch}")?;
        match self.stage {
            Stage::Candidate(n) => write!(f, "-rc{n}"),
            Stage::Final => Ok(()),
        }
    }
}

/// `latest.json` of a release.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub version: Version,
    pub pub_date: String,
    /// The release page.
    pub notes_url: String,
    /// By installer: `darwin-aarch64`, `windows-x86_64`, `linux-x86_64-deb`, …
    pub platforms: BTreeMap<String, Artifact>,
}

/// An installer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Artifact {
    pub url: String,
    pub size: u64,
    /// The minisign signature file's text.
    pub signature: String,
}

/// A newer version for this installation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offer {
    pub version: Version,
    pub notes_url: String,
    pub artifact: Artifact,
}

impl Manifest {
    /// The version in it, with the installer `platform`, if it is newer than
    /// `current`. Pre-releases only with `prereleases`.
    pub fn offer(
        &self,
        current: Version,
        platform: &str,
        prereleases: bool,
    ) -> Result<Option<Offer>, String> {
        let version = self.version;
        if version <= current || (version.is_prerelease() && !prereleases) {
            return Ok(None);
        }
        let artifact = self
            .platforms
            .get(platform)
            .ok_or_else(|| format!("version {version} has no installer for {platform}"))?;
        Ok(Some(Offer {
            version,
            notes_url: self.notes_url.clone(),
            artifact: artifact.clone(),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &str) -> Version {
        s.parse().unwrap()
    }

    #[test]
    fn versions_are_ordered_with_candidates_as_numbers() {
        let ordered = [
            "26.9.9",
            "26.12.0-rc0",
            "26.12.0-rc9",
            "26.12.0-rc10",
            "26.12.0",
            "26.12.1-rc1",
            "26.12.1",
            "27.1.0",
        ];
        assert!(ordered.map(v).is_sorted_by(|a, b| a < b));
        for s in ordered {
            assert_eq!(v(s).to_string(), s);
            assert_eq!(v(s).is_prerelease(), s.contains('-'), "{s}");
        }
        for s in [
            "",
            "26.12",
            "26.12.0.1",
            "26.12.x",
            "26.12.0-beta1",
            "26.12.0-rc",
            "26.12.0-rc-1",
            "v26.12.0",
            "+26.12.0",
            "26..0",
        ] {
            assert!(s.parse::<Version>().is_err(), "{s}");
        }
        Version::current();
    }

    fn manifest(version: &str) -> Manifest {
        let artifact = |name: &str| Artifact {
            url: format!("https://example.com/{name}"),
            size: 1,
            signature: String::new(),
        };
        Manifest {
            version: v(version),
            pub_date: "2026-12-01T00:00:00Z".into(),
            notes_url: "https://example.com/notes".into(),
            platforms: [
                "darwin-aarch64",
                "darwin-x86_64",
                "windows-x86_64",
                "linux-x86_64-deb",
                "linux-x86_64-rpm",
            ]
            .map(|k| (k.to_owned(), artifact(k)))
            .into(),
        }
    }

    #[test]
    fn only_newer_final_versions_are_offered() {
        let offer = |latest, current, pre| {
            manifest(latest)
                .offer(v(current), "windows-x86_64", pre)
                .unwrap()
                .map(|o| o.version.to_string())
        };
        assert_eq!(
            offer("26.12.1", "26.12.0", false).as_deref(),
            Some("26.12.1")
        );
        assert_eq!(
            offer("26.12.0", "26.12.0-rc13", false).as_deref(),
            Some("26.12.0")
        );
        assert_eq!(offer("26.12.0", "26.12.0", false), None);
        assert_eq!(offer("26.11.9", "26.12.0", false), None);
        assert_eq!(offer("26.12.1-rc1", "26.12.0", false), None);
        assert_eq!(
            offer("26.12.1-rc1", "26.12.0", true).as_deref(),
            Some("26.12.1-rc1")
        );
        assert_eq!(offer("26.12.0-rc9", "26.12.0-rc10", true), None);
    }

    #[test]
    fn the_installer_matches_the_installation() {
        let offer = |version: &str, platform| manifest(version).offer(v("1.0.0"), platform, false);
        let deb = offer("2.0.0", "linux-x86_64-deb").unwrap().unwrap();
        assert_eq!(deb.artifact.url, "https://example.com/linux-x86_64-deb");
        assert_eq!(
            offer("2.0.0", "windows-aarch64").unwrap_err(),
            "version 2.0.0 has no installer for windows-aarch64"
        );
        assert!(serde_json::from_str::<Version>("\"two\"").is_err());
    }
}
