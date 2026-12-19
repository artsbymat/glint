//! Quartz renders oEmbed HTML before extracting page text and building its search index.
use serde_json::Value;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::process::Command;
use std::sync::{LazyLock, Mutex};

fn encode_uri_component_bytes(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for b in input.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

fn inject_tweet_oembed_classes(html: &str) -> String {
    let trimmed = html.trim();
    let starts_tag = trimmed.starts_with('<')
        && trimmed
            .as_bytes()
            .get(1)
            .is_some_and(u8::is_ascii_alphabetic);
    if starts_tag && let Some(gt) = trimmed.find('>') {
        let open = &trimmed[..gt];
        if let Some(pos) = open.find("class=\"") {
            let val_start = pos + 7;
            if let Some(end_rel) = open[val_start..].find('"') {
                let insert_at = val_start + end_rel;
                return format!(
                    "{} external-embed twitter{}",
                    &trimmed[..insert_at],
                    &trimmed[insert_at..]
                );
            }
        } else if let Some(pos) = open.find("class='") {
            let val_start = pos + 7;
            if let Some(end_rel) = open[val_start..].find('\'') {
                let insert_at = val_start + end_rel;
                return format!(
                    "{} external-embed twitter{}",
                    &trimmed[..insert_at],
                    &trimmed[insert_at..]
                );
            }
        }
        let insert_at = if open.ends_with('/') { gt - 1 } else { gt };
        return format!(
            "{} class=\"external-embed twitter\"{}",
            &trimmed[..insert_at],
            &trimmed[insert_at..]
        );
    }
    format!(r#"<div class="external-embed twitter">{trimmed}</div>"#)
}

static TWEET_OEMBED_CACHE: LazyLock<Mutex<HashMap<String, Option<String>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

pub(super) fn fetch_tweet_oembed_html(url: &str) -> Option<String> {
    if cfg!(test) || std::env::var_os("QUARTZ_OFFLINE").is_some() {
        return None;
    }
    if let Ok(guard) = TWEET_OEMBED_CACHE.lock()
        && let Some(cached) = guard.get(url)
    {
        return cached.clone();
    }
    let endpoint = format!(
        "https://publish.twitter.com/oembed?url={}&omit_script=true&dnt=true",
        encode_uri_component_bytes(url)
    );
    let fetched = Command::new("curl")
        .args(["-fsSL", "--max-time", "3", &endpoint])
        .output()
        .ok()
        .filter(|out| out.status.success())
        .and_then(|out| serde_json::from_slice::<Value>(&out.stdout).ok())
        .and_then(|json| json["html"].as_str().map(inject_tweet_oembed_classes));
    if let Ok(mut guard) = TWEET_OEMBED_CACHE.lock() {
        guard.insert(url.to_string(), fetched.clone());
    }
    fetched
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_quartz_embed_classes() {
        assert_eq!(
            inject_tweet_oembed_classes(
                r#"<blockquote class="twitter-tweet"><p>hi</p></blockquote>"#
            ),
            r#"<blockquote class="twitter-tweet external-embed twitter"><p>hi</p></blockquote>"#
        );
    }
}
