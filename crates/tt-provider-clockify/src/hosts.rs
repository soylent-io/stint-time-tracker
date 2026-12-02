//! Clockify API base URLs per data region (docs.clockify.me, "Regional server
//! prefixes"). A workspace lives in one region; its users' API keys work only
//! there.

/// Region code of the global (default) host.
pub const GLOBAL: &str = "global";

/// Region codes, names and API bases, global first.
pub const REGIONS: [(&str, &str, &str); 5] = [
    (GLOBAL, "Global", "https://api.clockify.me/api/v1"),
    ("euc1", "EU (Germany)", "https://euc1.clockify.me/api/v1"),
    ("use2", "USA", "https://use2.clockify.me/api/v1"),
    ("euw2", "UK", "https://euw2.clockify.me/api/v1"),
    ("apse2", "Australia", "https://apse2.clockify.me/api/v1"),
];

/// API base per region code, global first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hosts {
    bases: Vec<(String, String)>,
}

impl Hosts {
    /// Clockify's hosts.
    pub fn clockify() -> Self {
        Self {
            bases: REGIONS
                .iter()
                .map(|(code, _, base)| ((*code).to_owned(), (*base).to_owned()))
                .collect(),
        }
    }

    /// Every region under one server (wiremock tests): global at
    /// `{base}/api/v1`, the others at `{base}/{code}/api/v1`.
    pub fn local(base: &str) -> Self {
        Self {
            bases: REGIONS
                .iter()
                .map(|(code, _, _)| {
                    let url = if *code == GLOBAL {
                        format!("{base}/api/v1")
                    } else {
                        format!("{base}/{code}/api/v1")
                    };
                    ((*code).to_owned(), url)
                })
                .collect(),
        }
    }

    /// The API base of a region code.
    pub fn base(&self, region: &str) -> Option<&str> {
        self.bases
            .iter()
            .find(|(code, _)| code == region)
            .map(|(_, base)| base.as_str())
    }

    /// Region codes and API bases, global first.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.bases.iter().map(|(c, b)| (c.as_str(), b.as_str()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_region_maps_to_its_host() {
        let hosts = Hosts::clockify();
        for (code, want) in [
            ("global", "https://api.clockify.me/api/v1"),
            ("euc1", "https://euc1.clockify.me/api/v1"),
            ("use2", "https://use2.clockify.me/api/v1"),
            ("euw2", "https://euw2.clockify.me/api/v1"),
            ("apse2", "https://apse2.clockify.me/api/v1"),
        ] {
            assert_eq!(hosts.base(code), Some(want), "{code}");
        }
        assert_eq!(hosts.base("mars"), None);
        assert_eq!(
            hosts.iter().map(|(c, _)| c).collect::<Vec<_>>(),
            ["global", "euc1", "use2", "euw2", "apse2"]
        );
    }

    #[test]
    fn local_puts_regions_under_one_server() {
        let hosts = Hosts::local("http://127.0.0.1:1");
        assert_eq!(hosts.base("global"), Some("http://127.0.0.1:1/api/v1"));
        assert_eq!(hosts.base("euc1"), Some("http://127.0.0.1:1/euc1/api/v1"));
    }
}
