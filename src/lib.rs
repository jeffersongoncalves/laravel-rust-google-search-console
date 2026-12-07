//! Google Search Console API client for Laravel for Rust: search analytics by query, page and
//! country, URL inspection, and listing, submitting and deleting sitemaps.

use std::fmt;
use std::fmt::Write as _;
use std::time::Duration;

use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;
use laravel::http::client::{self, PendingRequest};
use laravel::time::ToSpan;
use serde_json::{Value, json};

/// Package config, read from `GOOGLE_SEARCH_CONSOLE_*` env vars.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GoogleSearchConsoleConfig {
    /// OAuth access token with the `webmasters` scope, `GOOGLE_SEARCH_CONSOLE_ACCESS_TOKEN`.
    pub access_token: Option<String>,
    /// Default property (`https://example.com/` or `sc-domain:example.com`),
    /// `GOOGLE_SEARCH_CONSOLE_SITE_URL`.
    pub site_url: Option<String>,
    /// `GOOGLE_SEARCH_CONSOLE_TIMEOUT` (seconds), default 8.
    pub timeout: Duration,
    pub base_url: String,
}

impl Default for GoogleSearchConsoleConfig {
    fn default() -> Self {
        Self {
            access_token: None,
            site_url: None,
            timeout: Duration::from_secs(8),
            base_url: "https://searchconsole.googleapis.com".into(),
        }
    }
}

/// A failed call.
#[derive(Debug)]
pub enum GoogleSearchConsoleError {
    /// No site URL given or configured; nothing was sent.
    MissingSiteUrl,
    /// Google refused the call: its `error.message`, the HTTP status and the whole body.
    Api {
        status: u16,
        message: String,
        body: Value,
    },
    Http(client::Error),
}

impl fmt::Display for GoogleSearchConsoleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingSiteUrl => f.write_str(
                "No Google Search Console site URL provided. Pass one or set GOOGLE_SEARCH_CONSOLE_SITE_URL.",
            ),
            Self::Api { message, .. } => f.write_str(message),
            Self::Http(error) => write!(f, "Google Search Console request failed: {error}"),
        }
    }
}

impl std::error::Error for GoogleSearchConsoleError {}

pub type Result<T> = std::result::Result<T, GoogleSearchConsoleError>;

/// A search analytics query. `None` dates mean the 28 days ending 3 days ago (Search Console's
/// data lag).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Range<'a> {
    /// Property; the configured one when `None`.
    pub site_url: Option<&'a str>,
    /// `YYYY-MM-DD`.
    pub start_date: Option<&'a str>,
    pub end_date: Option<&'a str>,
    pub limit: u32,
}

impl Default for Range<'_> {
    fn default() -> Self {
        Self {
            site_url: None,
            start_date: None,
            end_date: None,
            limit: 100,
        }
    }
}

/// PHP `rawurlencode`: everything but `A-Z a-z 0-9 - _ . ~`.
fn encode(value: &str) -> String {
    value.bytes().fold(String::new(), |mut out, b| {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(char::from(b));
        } else {
            let _ = write!(out, "%{b:02X}");
        }
        out
    })
}

/// Google Search Console API client.
#[derive(Debug, Clone, Default)]
pub struct GoogleSearchConsole {
    config: GoogleSearchConsoleConfig,
}

#[allow(clippy::missing_errors_doc)]
impl GoogleSearchConsole {
    #[must_use]
    pub fn new(config: GoogleSearchConsoleConfig) -> Self {
        Self { config }
    }

    fn site(&self, site_url: Option<&str>) -> Result<String> {
        site_url
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .or_else(|| self.config.site_url.clone().filter(|s| !s.is_empty()))
            .ok_or(GoogleSearchConsoleError::MissingSiteUrl)
    }

    fn sitemaps_path(&self, site_url: Option<&str>) -> Result<String> {
        Ok(format!(
            "/webmasters/v3/sites/{}/sitemaps",
            encode(&self.site(site_url)?)
        ))
    }

    async fn send(&self, request: impl FnOnce(PendingRequest) -> PendingRequest) -> Result<Value> {
        let mut pending = PendingRequest::new()
            .base_url(self.config.base_url.trim_end_matches('/'))
            .timeout(self.config.timeout)
            .accept_json();
        if let Some(token) = self.config.access_token.as_ref().filter(|t| !t.is_empty()) {
            pending = pending.token(token);
        }
        let response = request(pending)
            .send()
            .await
            .map_err(GoogleSearchConsoleError::Http)?;
        let body: Value = response.json().unwrap_or(Value::Null);
        if response.failed() {
            let status = response.status().as_u16();
            let message = body["error"]["message"].as_str().map_or_else(
                || format!("Google Search Console API error (HTTP {status})."),
                str::to_owned,
            );
            return Err(GoogleSearchConsoleError::Api {
                status,
                message,
                body,
            });
        }
        Ok(body)
    }

    /// Rows (`keys`, `clicks`, `impressions`, `ctr`, `position`) grouped by `dimension`
    /// (`query`, `page`, `country`, `device`, `date`, `searchAppearance`).
    pub async fn search_analytics(&self, dimension: &str, range: &Range<'_>) -> Result<Vec<Value>> {
        let path = format!(
            "/webmasters/v3/sites/{}/searchAnalytics/query",
            encode(&self.site(range.site_url)?)
        );
        let end = laravel::time::today().saturating_sub(3.days());
        let start = end.saturating_sub(28.days());
        let body = json!({
            "startDate": range.start_date.map_or_else(|| start.to_string(), str::to_owned),
            "endDate": range.end_date.map_or_else(|| end.to_string(), str::to_owned),
            "rowLimit": range.limit,
            "dimensions": [dimension],
        });
        let data = self.send(|r| r.post(path).json(body)).await?;
        Ok(data["rows"].as_array().cloned().unwrap_or_default())
    }

    pub async fn search_analytics_by_query(&self, range: &Range<'_>) -> Result<Vec<Value>> {
        self.search_analytics("query", range).await
    }

    pub async fn search_analytics_by_page(&self, range: &Range<'_>) -> Result<Vec<Value>> {
        self.search_analytics("page", range).await
    }

    pub async fn search_analytics_by_country(&self, range: &Range<'_>) -> Result<Vec<Value>> {
        self.search_analytics("country", range).await
    }

    /// Index status of one URL of the property.
    pub async fn inspect_url(&self, url: &str, site_url: Option<&str>) -> Result<Value> {
        let body = json!({ "inspectionUrl": url, "siteUrl": self.site(site_url)? });
        self.send(|r| r.post("/v1/urlInspection/index:inspect").json(body))
            .await
    }

    pub async fn sitemaps(&self, site_url: Option<&str>) -> Result<Vec<Value>> {
        let path = self.sitemaps_path(site_url)?;
        let data = self.send(|r| r.get(path)).await?;
        Ok(data["sitemap"].as_array().cloned().unwrap_or_default())
    }

    pub async fn submit_sitemap(&self, sitemap_url: &str, site_url: Option<&str>) -> Result<()> {
        let path = format!("{}/{}", self.sitemaps_path(site_url)?, encode(sitemap_url));
        self.send(|r| r.put(path)).await.map(drop)
    }

    pub async fn delete_sitemap(&self, sitemap_url: &str, site_url: Option<&str>) -> Result<()> {
        let path = format!("{}/{}", self.sitemaps_path(site_url)?, encode(sitemap_url));
        self.send(|r| r.delete(path)).await.map(drop)
    }
}

/// Reads `GOOGLE_SEARCH_CONSOLE_*` and registers a shared [`GoogleSearchConsole`]
/// (`Inject<GoogleSearchConsole>`).
pub struct GoogleSearchConsoleServiceProvider;

impl ServiceProvider for GoogleSearchConsoleServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        let defaults = GoogleSearchConsoleConfig::default();
        let filled = |key: &str| env.get::<String>(key).filter(|v| !v.is_empty());
        config.set(GoogleSearchConsoleConfig {
            access_token: filled("GOOGLE_SEARCH_CONSOLE_ACCESS_TOKEN"),
            site_url: filled("GOOGLE_SEARCH_CONSOLE_SITE_URL"),
            timeout: env
                .get::<u64>("GOOGLE_SEARCH_CONSOLE_TIMEOUT")
                .map_or(defaults.timeout, Duration::from_secs),
            ..defaults
        });
    }

    fn register(&self, app: &mut Registrar) {
        let config = app.config().section::<GoogleSearchConsoleConfig>().clone();
        app.instance(GoogleSearchConsole::new(config));
    }
}
