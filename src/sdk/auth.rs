use std::env;

use base64::{Engine, engine::general_purpose::STANDARD};
use reqwest::{Url, header::HeaderValue};

pub(super) fn authorization(
    email: &str,
    token: &str,
) -> Result<HeaderValue, reqwest::header::InvalidHeaderValue> {
    let encoded = STANDARD.encode(format!("{email}:{token}"));
    let mut header = HeaderValue::from_str(&format!("Basic {encoded}"))?;
    header.set_sensitive(true);
    Ok(header)
}

/// Parse a Jira Cloud hostname into an HTTPS site URL.
pub fn parse_domain(domain: &str) -> Result<Url, String> {
    let is_hostname = domain.len() <= 253
        && domain.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        });

    if !is_hostname {
        return Err("expected a hostname such as example.atlassian.net".into());
    }

    Url::parse(&format!("https://{domain}/")).map_err(|error| error.to_string())
}

pub(super) fn required_env(name: &str) -> Result<String, String> {
    env::var(name)
        .ok()
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| format!("set the {name} environment variable to a non-empty value"))
}
