use laravel::config::Env;
use laravel::http::client;
use laravel::testing::prelude::*;
use laravel_rust_google_search_console::{
    GoogleSearchConsole, GoogleSearchConsoleConfig, GoogleSearchConsoleError, Range,
};
use serde_json::{Value, json};

fn gsc(site: Option<&str>) -> GoogleSearchConsole {
    GoogleSearchConsole::new(GoogleSearchConsoleConfig {
        access_token: Some("ya29".into()),
        site_url: site.map(str::to_owned),
        ..GoogleSearchConsoleConfig::default()
    })
}

fn app() -> Application {
    Application::configure()
        .replace_env(Env::default())
        .create()
}

#[tokio::test]
async fn queries_and_sitemaps() {
    app()
        .scope(async || {
            let http = client::fake()
                .with("*/searchAnalytics/*", json!({ "rows": [{ "keys": ["laravel"], "clicks": 10 }] }))
                .with("*/sitemaps", json!({ "sitemap": [{ "path": "https://acme.com/sitemap.xml" }] }))
                .with("*", json!({}));
            let gsc = gsc(Some("https://acme.com/"));
            let rows = gsc
                .search_analytics_by_query(&Range { start_date: Some("2026-11-01"), end_date: Some("2026-11-28"), limit: 10, ..Range::default() })
                .await?;
            assert_eq!(rows[0]["clicks"], 10);
            assert_eq!(gsc.sitemaps(None).await?.len(), 1);
            gsc.submit_sitemap("https://acme.com/sitemap.xml", Some("sc-domain:acme.com")).await?;
            gsc.search_analytics_by_page(&Range::default()).await?;

            let sent = http.sent();
            assert_eq!(
                sent[0].url(),
                "https://searchconsole.googleapis.com/webmasters/v3/sites/https%3A%2F%2Facme.com%2F/searchAnalytics/query"
            );
            assert_eq!(sent[0].header("authorization"), Some("Bearer ya29"));
            assert_eq!(
                sent[0].json::<Value>().unwrap(),
                json!({ "startDate": "2026-11-01", "endDate": "2026-11-28", "rowLimit": 10, "dimensions": ["query"] })
            );
            assert_eq!(sent[2].method(), "PUT");
            assert_eq!(
                sent[2].url(),
                "https://searchconsole.googleapis.com/webmasters/v3/sites/sc-domain%3Aacme.com/sitemaps/https%3A%2F%2Facme.com%2Fsitemap.xml"
            );
            let defaults: Value = sent[3].json().unwrap();
            assert_eq!(defaults["startDate"].as_str().unwrap().len(), 10);
            assert_eq!(defaults["rowLimit"], 100);
            Ok::<(), laravel::Error>(())
        })
        .await
        .unwrap();
}

#[tokio::test]
async fn errors() {
    app()
        .scope(async || {
            let _http = client::fake().with(
                "*",
                client::response()
                    .status(403)
                    .json(json!({ "error": { "code": 403, "message": "User does not have sufficient permission" } })),
            );
            assert!(matches!(gsc(None).sitemaps(None).await, Err(GoogleSearchConsoleError::MissingSiteUrl)));
            match gsc(Some("https://acme.com/")).inspect_url("https://acme.com/a", None).await {
                Err(GoogleSearchConsoleError::Api { status, message, .. }) => {
                    assert_eq!((status, message.as_str()), (403, "User does not have sufficient permission"));
                }
                other => panic!("{other:?}"),
            }
            Ok::<(), laravel::Error>(())
        })
        .await
        .unwrap();
}
