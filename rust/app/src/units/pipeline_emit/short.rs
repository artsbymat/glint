use super::*;
use sha2::{Digest, Sha256};
use unicode_normalization::UnicodeNormalization;

fn generated(path: &str, length: usize) -> String {
    let path = path.replace('\\', "/");
    let digest = Sha256::digest(path.trim_start_matches('/').nfc().collect::<String>());
    // Keep only the low base-36 digits, including for IDs wider than u128.
    let mut digits = vec![0u16; length];
    for byte in digest {
        let mut carry = u16::from(byte);
        for d in digits.iter_mut().rev() {
            let n = *d * 256 + carry;
            *d = n % 36;
            carry = n / 36;
        }
    }
    digits
        .into_iter()
        .map(|d| char::from_digit(d.into(), 36).unwrap())
        .collect()
}

pub(super) fn assign(
    cfg: &PipelineConfig,
    docs: &mut [ParsedDocMeta],
) -> io::Result<HashMap<String, String>> {
    let mut links = HashMap::new();
    let Some(opts) = cfg.plugin_options("short-permalinks") else {
        return Ok(links);
    };
    let invalid =
        || io::Error::other("Invalid short-permalinks prefix, property, optIn or idLength");
    let length = match opts.get("idLength").or_else(|| opts.get("hashLength")) {
        None => 8,
        Some(n) => n
            .as_u64()
            .filter(|v| (4..=32).contains(v))
            .ok_or_else(invalid)? as usize,
    };
    let prefix = opts
        .get("prefix")
        .map_or(Some("s"), Value::as_str)
        .ok_or_else(invalid)?
        .split(['/', '\\'])
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>();
    if prefix.is_empty()
        || prefix.iter().any(|p| {
            matches!(*p, "." | "..")
                || !p
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b))
        })
    {
        return Err(invalid());
    }
    let prefix = prefix.join("/");
    let opt_in = opts
        .get("optIn")
        .map_or(Some(false), Value::as_bool)
        .ok_or_else(invalid)?;
    let property = match opts.get("property").or_else(|| opts.get("frontmatterKey")) {
        None => "shortlink",
        Some(Value::Bool(false)) => "",
        Some(v) => v.as_str().ok_or_else(invalid)?,
    };
    if opt_in && property.is_empty() {
        return Err(invalid());
    }
    for doc in docs {
        let value = (!property.is_empty())
            .then(|| doc.frontmatter.get(property))
            .flatten();
        let value = match value {
            Some(Value::String(s)) => s.clone(),
            Some(Value::Number(n)) => n.to_string(),
            Some(Value::Bool(b)) => b.to_string(),
            _ => String::new(),
        };
        let id = match value.as_str() {
            "false" => continue,
            "true" => generated(&doc.relative_path, length),
            s if s.as_bytes().first().is_some_and(u8::is_ascii_alphanumeric)
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b)) =>
            {
                value
            }
            _ if opt_in => continue,
            _ => generated(&doc.relative_path, length),
        };
        let slug = format!("{prefix}/{id}");
        let slug = if let Some(settings) = &cfg.multilingual {
            let language_prefix = settings.prefix(settings.for_path(&doc.path_slug));
            if !language_prefix.is_empty() && !slug.starts_with(&format!("{language_prefix}/")) {
                route(language_prefix, &slug)
            } else {
                slug
            }
        } else {
            slug
        };
        if !doc.alias_slugs.contains(&slug) {
            doc.alias_slugs.push(slug.clone());
        }
        links.insert(doc.relative_path.clone(), slug);
    }
    Ok(links)
}

pub(super) fn button(
    cfg: &PipelineConfig,
    doc: &SiteDoc,
    slug: &str,
    head: &mut Value,
) -> io::Result<Value> {
    let href = resolve_relative(doc.slug.clone(), slug.into()).map_err(io::Error::other)?;
    let url = cfg.raw_config["configuration"]["baseUrl"]
        .as_str()
        .map(|_| format!("{}/{slug}", cfg.public_url()));
    let title = url.clone().unwrap_or_else(|| format!("/{slug}"));
    head["c"]
        .as_array_mut()
        .ok_or(io::ErrorKind::InvalidData)?
        .push(json!({"t":"link","p":{"rel":"shortlink","href":url.as_ref().unwrap_or(&href)}}));
    let locale = ListingScope::new(Some(cfg), &doc.slug, &cfg.locale).locale;
    let copy = cfg.markup.label(locale, "copy");
    let icon = r#"<svg aria-hidden="true" viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71"></path><path d="M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71"></path></svg>"#;
    let mut children = vec![json!({"t":"button","p":{
        "type":"button","className":"short-permalink-copy","data-url":url,"data-href":href,
        "data-copied":cfg.markup.label(locale,"copied"),"title":title,"aria-label":copy,
        "dangerouslySetInnerHTML":{"__html":format!(r#"{icon}<span class="short-permalink-label">{}</span>"#,html_escape(copy))}
    }})];
    if cfg
        .plugin_options("short-permalinks")
        .is_some_and(|p| p["showUrl"] == true)
    {
        children.push(json!({"t":"code","p":{"className":"short-permalink-url"},"c":title}));
    }
    Ok(with_attr(
        json!({"t":"p","p":{"className":"short-permalink"},"c":children}),
        "short-permalinks",
        "ShortPermalink",
    ))
}

#[test]
fn stable_ids() {
    assert_eq!(generated("plugins/ShortPermalinks.md", 8), "lyu5eyof");
    assert_eq!(
        generated("/a\\café.md", 32),
        generated("a/cafe\u{301}.md", 32)
    );
}
