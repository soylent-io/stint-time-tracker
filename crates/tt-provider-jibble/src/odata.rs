//! `OData` query URLs (`$filter`, `$select`, `$expand`, `$orderby`, paging).

use reqwest::Url;

/// Page size for collection reads.
pub const PAGE: u32 = 100;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Query {
    base: String,
    params: Vec<(&'static str, String)>,
}

impl Query {
    /// `base` is a service root like `https://…/v1`, `path` an entity set or key.
    pub fn new(base: &str, path: &str) -> Self {
        Self {
            base: format!(
                "{}/{}",
                base.trim_end_matches('/'),
                path.trim_start_matches('/')
            ),
            params: Vec::new(),
        }
    }

    fn with(mut self, key: &'static str, value: impl Into<String>) -> Self {
        self.params.retain(|(k, _)| *k != key);
        self.params.push((key, value.into()));
        self
    }

    #[must_use]
    pub fn filter(self, expr: impl Into<String>) -> Self {
        self.with("$filter", expr)
    }

    #[must_use]
    pub fn select(self, fields: &[&str]) -> Self {
        self.with("$select", fields.join(","))
    }

    #[must_use]
    pub fn expand(self, expr: impl Into<String>) -> Self {
        self.with("$expand", expr)
    }

    #[must_use]
    pub fn orderby(self, expr: impl Into<String>) -> Self {
        self.with("$orderby", expr)
    }

    #[must_use]
    pub fn page(self, skip: u32) -> Self {
        self.with("$top", PAGE.to_string())
            .with("$skip", skip.to_string())
    }

    /// The encoded URL.
    pub fn url(&self) -> Url {
        let mut url = Url::parse(&self.base).expect("valid base URL");
        if !self.params.is_empty() {
            url.query_pairs_mut()
                .extend_pairs(self.params.iter().map(|(k, v)| (*k, v.as_str())));
        }
        url
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_encoded_urls() {
        let q = Query::new("https://time-tracking.test.jibble.io/v1/", "/TimeEntries")
            .filter("belongsToDate ge 2026-11-01 and personId eq 1f2e")
            .select(&["id", "type", "time"])
            .orderby("time asc")
            .page(200);
        assert_eq!(
            q.url().as_str(),
            "https://time-tracking.test.jibble.io/v1/TimeEntries?%24filter=belongsToDate+ge+2026-11-01+and+personId+eq+1f2e&%24select=id%2Ctype%2Ctime&%24orderby=time+asc&%24top=100&%24skip=200"
        );
    }

    #[test]
    fn plain_path_and_repeated_option() {
        assert_eq!(
            Query::new("https://x/v1", "People(abc)/LatestTimeEntry")
                .url()
                .as_str(),
            "https://x/v1/People(abc)/LatestTimeEntry"
        );
        let q = Query::new("https://x/v1", "Projects")
            .expand("client($select=id,name)")
            .page(0)
            .page(100);
        assert_eq!(
            q.url().query(),
            Some("%24expand=client%28%24select%3Did%2Cname%29&%24top=100&%24skip=100")
        );
    }
}
