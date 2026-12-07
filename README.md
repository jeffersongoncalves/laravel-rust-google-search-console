![Laravel Rust Google Search Console](banners/laravel-rust-google-search-console.png)

# Laravel Rust Google Search Console

[![Release](https://img.shields.io/github/v/release/jeffersongoncalves/laravel-rust-google-search-console?style=flat-square)](https://github.com/jeffersongoncalves/laravel-rust-google-search-console/releases)
[![Tests](https://img.shields.io/github/actions/workflow/status/jeffersongoncalves/laravel-rust-google-search-console/tests.yml?branch=main&label=tests&style=flat-square)](https://github.com/jeffersongoncalves/laravel-rust-google-search-console/actions/workflows/tests.yml)
[![License](https://img.shields.io/github/license/jeffersongoncalves/laravel-rust-google-search-console?style=flat-square)](LICENSE.md)

[Google Search Console API](https://developers.google.com/webmaster-tools) client for [Laravel for Rust](https://laravel.com/rust): search analytics by query, page and country, URL inspection, and listing, submitting and deleting sitemaps.

Rust port of [jeffersongoncalves/laravel-google-search-console](https://github.com/jeffersongoncalves/laravel-google-search-console). The PHP package logs and returns `[]`, `null` or `false` on failure; here a failed call is an `Err` carrying Google's status and message.

> Laravel for Rust is in beta (0.x). This crate follows it and may break with it until 1.0.

## Installation

```toml
[dependencies]
laravel-rust-google-search-console = { git = "https://github.com/jeffersongoncalves/laravel-rust-google-search-console" }
```

```rust
providers.add(laravel_rust_google_search_console::GoogleSearchConsoleServiceProvider);
```

| Env | Default | |
|---|---|---|
| `GOOGLE_SEARCH_CONSOLE_ACCESS_TOKEN` | unset | OAuth token with the `webmasters` scope (bearer) |
| `GOOGLE_SEARCH_CONSOLE_SITE_URL` | unset | Default property: `https://example.com/` or `sc-domain:example.com` |
| `GOOGLE_SEARCH_CONSOLE_TIMEOUT` | `8` | Seconds |

## Usage

```rust
use laravel::container::Inject;
use laravel_rust_google_search_console::{GoogleSearchConsole, Range};

async fn seo(gsc: Inject<GoogleSearchConsole>) -> laravel::Result<()> {
    // last 28 days of data (Search Console lags ~3 days), top 100 queries
    let queries = gsc.search_analytics_by_query(&Range::default()).await?;
    let pages = gsc
        .search_analytics_by_page(&Range { start_date: Some("2026-11-01"), end_date: Some("2026-11-30"), limit: 50, ..Range::default() })
        .await?;
    let status = gsc.inspect_url("https://example.com/blog/post", None).await?;
    gsc.submit_sitemap("https://example.com/sitemap.xml", None).await?;
    Ok(())
}
```

| Call | Returns |
|---|---|
| `search_analytics_by_query/page/country(&Range)`, `search_analytics(dimension, &Range)` | rows (`keys`, `clicks`, `impressions`, `ctr`, `position`) |
| `inspect_url(url, site)` | inspection result |
| `sitemaps(site)` | sitemap entries |
| `submit_sitemap(url, site)`, `delete_sitemap(url, site)` | `()` |

A `None` site uses `GOOGLE_SEARCH_CONSOLE_SITE_URL`.

## Errors

`Result<_, GoogleSearchConsoleError>`: `MissingSiteUrl` (nothing was sent), `Api { status, message, body }` with Google's `error.message`, `Http(..)`.

## Testing

```bash
cargo test
```

## License

The MIT License (MIT). See [LICENSE](LICENSE.md).
