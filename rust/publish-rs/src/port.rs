#![forbid(unsafe_code)]
use base64::{Engine, engine::general_purpose::STANDARD};
use chrono::{DateTime, SecondsFormat, Utc};
use ring::{aead, pbkdf2};
use serde_json::{Value as V, json};

fn string(x: &V) -> &str {
    x.as_str().unwrap_or_default()
}
fn truth(x: &V) -> bool {
    x == true || x == "true"
}
fn html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#039;")
}
fn bytes<const N: usize>(x: &V) -> Option<[u8; N]> {
    let s = x.as_str()?;
    if s.len() != 2 * N || s.bytes().any(|b| b.is_ascii_uppercase()) {
        return None;
    }
    hex::decode(s).ok()?.try_into().ok()
}
fn key(d: &V) -> Option<V> {
    let salt = bytes::<16>(&d["salt"])?;
    let rounds = d["rounds"].as_f64()?;
    if rounds.fract() != 0.0 || !(1.0..=600000.0).contains(&rounds) {
        return None;
    }
    let mut key = [0; 32];
    pbkdf2::derive(
        pbkdf2::PBKDF2_HMAC_SHA256,
        std::num::NonZeroU32::new(rounds as u32)?,
        &salt,
        d["password"].as_str()?.as_bytes(),
        &mut key,
    );
    Some(json!(hex::encode(key)))
}
fn seal(d: &V) -> Option<V> {
    let key = aead::UnboundKey::new(&aead::AES_256_GCM, &bytes::<32>(&d["key"])?).ok()?;
    let salt = bytes::<16>(&d["salt"])?;
    let iv = bytes::<12>(&d["iv"])?;
    let mut body = d["text"].as_str()?.as_bytes().to_vec();
    let tag = aead::LessSafeKey::new(key)
        .seal_in_place_separate_tag(
            aead::Nonce::assume_unique_for_key(iv),
            aead::Aad::empty(),
            &mut body,
        )
        .ok()?;
    // Quartz's browser decryptor expects the authentication tag before ciphertext.
    Some(json!(
        STANDARD.encode([&salt[..], &iv[..], tag.as_ref(), &body].concat())
    ))
}
fn item(d: &V, opt: &V) -> Option<V> {
    if d["unlisted"] == true || opt["includeEmptyFiles"] == false && string(&d["text"]).is_empty() {
        return None;
    }
    let fm = &d["frontmatter"];
    let mut v = json!({"slug":d["slug"]});
    if d.get("slug").is_none() {
        v.as_object_mut()?.shift_remove("slug");
    }
    if let Some(path) = d.get("relativePath") {
        v["filePath"] = path.clone()
    }
    for (name, value, fallback) in [
        ("title", &fm["title"], json!("")),
        ("links", &d["links"], json!([])),
        ("tags", &fm["tags"], json!([])),
        ("content", &d["text"], json!("")),
    ] {
        v[name] = if value.is_null() {
            fallback
        } else {
            value.clone()
        };
    }
    if opt["rssFullHtml"] == true && d["encrypted"] != true {
        v["richContent"] = json!(html(d["html"].as_str()?))
    }
    if let Some(date) = d.get("date") {
        v["date"] = date.clone()
    }
    v["description"] = if d["description"].is_null() {
        json!("")
    } else {
        d["description"].clone()
    };
    Some(v)
}
fn url(base: &str, slug: &str) -> Option<String> {
    let slug = quartz_path_core::simplify_slug(slug.into()).ok()?;
    let mut encoded = String::new();
    for b in slug.bytes() {
        if b.is_ascii_alphanumeric() || b";,/?:@&=+$-_.!~*'()#".contains(&b) {
            encoded.push(b as char)
        } else {
            encoded.push_str(&format!("%{b:02X}"))
        }
    }
    quartz_path_core::join_segments(vec![base.into(), encoded]).ok()
}
fn index(op: &str, d: &V) -> Option<V> {
    let base = string(&d["baseUrl"]);
    let scheme = d.get("scheme").and_then(V::as_str).unwrap_or("https");
    let mut result = json!({});
    let mut xml = String::new();
    let mut entries = Vec::new();
    for row in d["rows"].as_array()? {
        let v = &row[0];
        let slug = v["slug"].as_str()?;
        let date = v["date"]
            .as_str()
            .and_then(|s| s.parse::<DateTime<Utc>>().ok());
        let fallback = row[1] == true;
        match op {
            "json" => {
                let mut entry = v.as_object()?.clone();
                entry.shift_remove("description");
                entry.shift_remove("date");
                if !fallback && let Some(date) = date {
                    entry.insert(
                        "date".into(),
                        json!(date.to_rfc3339_opts(SecondsFormat::Millis, true)),
                    );
                    if row[2] == true {
                        entry.insert("dateFromFrontmatter".into(), json!(true));
                    }
                }
                result[slug] = V::Object(entry);
            }
            "site" => {
                let date = date?.to_rfc3339_opts(SecondsFormat::Millis, true);
                xml.push_str(&format!(
                    "<url>\n    <loc>{scheme}://{}</loc>\n    <lastmod>{date}</lastmod>\n  </url>",
                    html(&url(base, slug)?)
                ))
            }
            _ => entries.push((v, if fallback { None } else { date }, date, row[3].as_u64())),
        }
    }
    if op == "json" {
        return Some(json!(result.to_string()));
    }
    if op == "site" {
        return Some(json!(format!(
            r#"<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9" xmlns:xhtml="http://www.w3.org/1999/xhtml">{xml}</urlset>"#
        )));
    }
    // Undated rows carry their localeCompare rank from the locale adapter.
    entries.sort_by(|a, b| {
        b.1.cmp(&a.1).then_with(|| {
            if a.1.is_none() {
                a.3.cmp(&b.3)
                    .then_with(|| string(&a.0["title"]).cmp(string(&b.0["title"])))
            } else {
                std::cmp::Ordering::Equal
            }
        })
    });
    // Array.slice truncates fractional limits and counts negative limits from the end.
    let limit = d["limit"].as_f64().map_or(entries.len(), |n| {
        let end = n.trunc();
        if end < 0.0 {
            entries.len().saturating_sub((-end) as usize)
        } else {
            end as usize
        }
    });
    for (v, _, date, _) in entries.into_iter().take(limit) {
        let link = html(&url(base, v["slug"].as_str()?)?);
        let title = html(v["title"].as_str()?);
        let desc = v["richContent"]
            .as_str()
            .or_else(|| v["description"].as_str())
            .unwrap_or("undefined")
            .replace("]]>", "]]]]><![CDATA[>");
        let stamp = date.map_or("Invalid Date".to_owned(), |d| {
            d.format("%a, %d %b %Y %H:%M:%S GMT").to_string()
        });
        xml.push_str(&format!(
            "<item>
    <title>{title}</title>
    <link>{scheme}://{link}</link>
    <guid>{scheme}://{link}</guid>
    <description><![CDATA[ {desc} ]]></description>
    <pubDate>{stamp}</pubDate>
  </item>"
        ))
    }
    let title = html(string(&d["pageTitle"]));
    let label = d["locale"].as_str().unwrap_or("undefined");
    let link = html(&match d["slug"].as_str() {
        Some(slug) => url(base, slug)?,
        None => base.to_owned(),
    });
    Some(json!(format!(
        r#"<?xml version="1.0" encoding="UTF-8" ?>
<rss version="2.0">
    <channel>
      <title>{title}</title>
      <link>{scheme}://{link}</link>
      <description>{label} on {title}</description>
      <generator>Quartz -- quartz.jzhao.xyz</generator>
      {xml}
    </channel>
  </rss>"#
    )))
}
fn apply(raw: &str) -> Option<V> {
    let a: V = serde_json::from_str(raw).ok()?;
    let op = a[0].as_str()?;
    let d = &a[1];
    d.as_object()?;
    let fm = &d["frontmatter"];
    match op {
        "explicit" => Some(json!(
            truth(&fm["publish"])
                || d["relativePath"]
                    .as_str()
                    .is_some_and(|p| !p.to_ascii_lowercase().ends_with(".md"))
                    && d["referencedBy"].as_array().is_some_and(|r| !r.is_empty())
        )),
        "draft" => Some(json!(truth(&fm["draft"]))),
        "unlisted" => Some(if fm["unlisted"].is_boolean() {
            fm["unlisted"].clone()
        } else {
            d["unlisted"].clone()
        }),
        "encrypted" => {
            let mut v = json!({"encrypted":true,"text":"","description":""});
            if d["unlisted"].is_boolean() {
                v["unlisted"] = d["unlisted"].clone()
            } else if a[2] == true {
                v["unlisted"] = json!(true)
            }
            if d["stealth"] == true {
                v["stealth"] = json!(true);
                v["unlisted"] = json!(true)
            }
            Some(v)
        }
        "shadow" => {
            let slug = d["slug"].as_str().filter(|v| !v.is_empty())?;
            let strings = |v: &V| {
                v.as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(V::as_str)
                    .map(str::to_owned)
                    .collect::<Vec<_>>()
            };
            Some(
                json!({"slug":slug,"entry":{"slug":slug,"filePath":string(&d["relativePath"]),"title":string(&fm["title"]),"links":strings(&d["links"]),"tags":strings(&fm["tags"]),"content":"","description":""}}),
            )
        }
        "key" => key(d),
        "seal" => seal(d),
        "entry" => item(d, &a[2]),
        "site" | "rss" | "json" => index(op, d),
        _ => None,
    }
}
pub fn publish(raw: String) -> Result<String, String> {
    Ok(apply(&raw).unwrap_or(V::Null).to_string())
}
