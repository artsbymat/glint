//! The Rust port of `cname.ts`.

#![forbid(unsafe_code)]

/// Port of `extractDomainFromBaseUrl` (`cname.ts:1`).
pub fn extract_domain_from_base_url(base_url: String) -> Result<String, String> {
    url::Url::parse(&format!("https://{base_url}"))
        .ok()
        .and_then(|url| url.host_str().map(str::to_owned))
        .ok_or_else(|| "TypeError: Invalid URL".to_owned())
}
