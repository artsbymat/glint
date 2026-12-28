use super::super::multilingual::invalid;
use super::*;

pub(in crate::units) struct FeedOptions {
    enabled: bool,
    limit: usize,
    tags: bool,
    folders: bool,
    languages: bool,
}

impl FeedOptions {
    pub(in crate::units) fn load(config: &Value) -> io::Result<Self> {
        let options = &config["contentIndex"];
        let limit = match &options["rssLimit"] {
            Value::Null => 10,
            value => value
                .as_u64()
                .filter(|limit| *limit > 0)
                .and_then(|limit| usize::try_from(limit).ok())
                .ok_or_else(|| {
                    invalid(format!(
                        "configuration.contentIndex.rssLimit must be a positive whole number, got {value}"
                    ))
                })?,
        };
        let mut feeds = Self {
            enabled: options["enableRSS"] != false,
            limit,
            tags: false,
            folders: false,
            languages: false,
        };
        let names = match &options["rssFeeds"] {
            Value::Null => &[][..],
            Value::Array(names) => names,
            value => {
                return Err(invalid(format!(
                    "configuration.contentIndex.rssFeeds must be a list, got {value}"
                )));
            }
        };
        for name in names {
            match name.as_str() {
                Some("tags") => feeds.tags = true,
                Some("folders") => feeds.folders = true,
                Some("languages") if config["multilingual"].is_null() => {
                    return Err(invalid(
                        "configuration.contentIndex.rssFeeds: 'languages' needs configuration.multilingual".into(),
                    ));
                }
                Some("languages") => feeds.languages = true,
                _ => {
                    return Err(invalid(format!(
                        "configuration.contentIndex.rssFeeds: expected 'tags', 'folders' or 'languages', got {name}"
                    )));
                }
            }
        }
        Ok(feeds)
    }
}

fn listing_feed(cfg: &PipelineConfig, doc: &SiteDoc) -> Option<String> {
    if !cfg.feeds.enabled || doc.unlisted {
        return None;
    }
    let scope = ListingScope::new(Some(cfg), &doc.slug, &cfg.locale);
    let local = scope.local_slug(&doc.slug);
    let listed = match markdown_page_type(cfg, &doc.slug) {
        "tag" => cfg.feeds.tags && !matches!(local, "tags" | "tags/index"),
        "folder" => cfg.feeds.folders,
        _ => false,
    };
    listed.then(|| {
        let base = doc.slug.strip_suffix("/index").unwrap_or(&doc.slug);
        format!("{base}/index.xml")
    })
}

fn page_feed(cfg: &PipelineConfig, doc: &SiteDoc) -> Option<String> {
    let scope = ListingScope::new(Some(cfg), &doc.slug, &cfg.locale);
    if cfg.feeds.enabled && cfg.feeds.languages && scope.local_slug(&doc.slug) == "index" {
        return Some(route(scope.prefix, "index.xml"));
    }
    listing_feed(cfg, doc)
}

pub(super) fn add_link(
    cfg: &PipelineConfig,
    doc: &SiteDoc,
    title: &str,
    head: &mut Value,
) -> io::Result<()> {
    let Some(path) = page_feed(cfg, doc) else {
        return Ok(());
    };
    let href = join_segments(vec![cfg.public_url(), path]).map_err(io::Error::other)?;
    head["c"]
        .as_array_mut()
        .ok_or(io::ErrorKind::InvalidData)?
        .push(json!({"t": "link", "p": {
            "rel": "alternate", "type": "application/rss+xml", "title": title, "href": href
        }}));
    Ok(())
}

fn write(
    cfg: &PipelineConfig,
    output_dir: &Path,
    path: &str,
    title: &str,
    slug: Option<&str>,
    locale: &str,
    rows: &[&Value],
) -> io::Result<()> {
    let limit = cfg.feeds.limit;
    let xml = call_json(publish(
        json!(["rss", {
            "baseUrl": cfg.base_url, "scheme": cfg.url_scheme, "pageTitle": title, "slug": slug,
            "locale": label(locale, "rss").replace("10", &limit.to_string()),
            "limit": limit, "rows": rows
        }])
        .to_string(),
    ))?;
    write_slug_file(output_dir, path, xml.as_str().unwrap_or("").as_bytes())
}

pub(super) fn emit(
    cfg: &PipelineConfig,
    docs: &[SiteDoc],
    rows: &[Value],
    output_dir: &Path,
) -> io::Result<usize> {
    let options = &cfg.feeds;
    if !options.enabled {
        return Ok(0);
    }
    let source = |row: &Value| row[3].as_u64().and_then(|idx| docs.get(idx as usize));
    let notes: Vec<(&Value, &SiteDoc)> = rows
        .iter()
        .filter_map(|row| Some((row, source(row)?)))
        .filter(|(_, doc)| !doc.is_folder_or_tag_virtual)
        .collect();
    let mut count = 0;

    if let Some(settings) = cfg.multilingual.as_ref().filter(|_| options.languages) {
        for language in settings.languages() {
            let prefix = settings.prefix(language);
            let rows: Vec<_> = notes
                .iter()
                .filter(|(_, doc)| settings.for_path(&doc.slug).code == language.code)
                .map(|(row, _)| *row)
                .collect();
            write(
                cfg,
                output_dir,
                &route(prefix, "index.xml"),
                &format!("{} - {}", cfg.page_title, language.label),
                Some(&route(prefix, "index")),
                &language.locale,
                &rows,
            )?;
            count += 1;
        }
    } else {
        let rows: Vec<_> = rows.iter().collect();
        write(
            cfg,
            output_dir,
            "index.xml",
            &cfg.page_title,
            None,
            &cfg.locale,
            &rows,
        )?;
        count += 1;
    }
    if !options.tags && !options.folders {
        return Ok(count);
    }

    let mut members: HashMap<String, Vec<&Value>> = HashMap::new();
    for (row, doc) in &notes {
        let mut bases = HashSet::new();
        if options.folders {
            bases.extend(
                doc.slug
                    .match_indices('/')
                    .map(|(at, _)| doc.slug[..at].to_owned()),
            );
        }
        if options.tags {
            let scope = ListingScope::new(Some(cfg), &doc.slug, &cfg.locale);
            for tag in &doc.tags {
                let ends = tag.match_indices('/').map(|(at, _)| at).chain([tag.len()]);
                bases.extend(ends.map(|end| route(scope.prefix, &format!("tags/{}", &tag[..end]))));
            }
        }
        for base in bases {
            if doc.slug != base && doc.slug.strip_suffix("/index") != Some(&base) {
                members.entry(base).or_default().push(row);
            }
        }
    }
    for doc in docs {
        let Some(path) = listing_feed(cfg, doc) else {
            continue;
        };
        let base = path.strip_suffix("/index.xml").unwrap_or(&path);
        let title = doc
            .frontmatter
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or(base);
        write(
            cfg,
            output_dir,
            &path,
            &format!("{title} - {}", cfg.page_title),
            Some(&doc.slug),
            ListingScope::new(Some(cfg), &doc.slug, &cfg.locale).locale,
            members.get(base).map_or(&[], Vec::as_slice),
        )?;
        count += 1;
    }
    Ok(count)
}
