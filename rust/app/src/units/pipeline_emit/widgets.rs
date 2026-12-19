use super::*;

fn href(slug: &str, target: &str) -> String {
    resolve_relative(slug.into(), target.into()).unwrap_or_else(|_| target.into())
}

pub(super) fn tag_list(doc: &SiteDoc, pages: &[DocSummary<'_>], prefix: &str) -> Value {
    let mut items = Vec::with_capacity(doc.tags.len());
    for tag in &doc.tags {
        let label = match tag_page_for(pages, tag, prefix) {
            Some(target) => json!({
                "t": "a", "p": {"href": href(&doc.slug, target), "className": "internal tag-link"}, "c": tag
            }),
            None => json!({"t":"span","p":{"className":"tag-link"},"c":tag}),
        };
        items.push(json!({"t":"li","c":label}));
    }
    with_attr(
        json!({"t":"ul","p":{"className":"tags"},"c":items}),
        "tag-list",
        "TagList",
    )
}

// Only visible rows participate in the incremental page fingerprint.
#[derive(serde::Serialize)]
pub(super) struct Recent<'a> {
    rows: Vec<Row<'a>>,
    remaining: usize,
}

#[derive(serde::Serialize)]
struct Row<'a> {
    slug: &'a str,
    title: &'a str,
    date: Option<i64>,
    tags: Option<&'a [String]>,
}

impl<'a> Recent<'a> {
    pub(super) fn new(docs: &'a [SiteDoc], opts: &Value) -> Self {
        let mut rows: Vec<_> = docs
            .iter()
            .filter(|d| !d.unlisted)
            .filter(|d| {
                opts["hideTagPages"] != true || !(d.slug == "tags" || d.slug.starts_with("tags/"))
            })
            .filter(|d| {
                opts["hideFolderPages"] != true
                    || !(d.slug == "index" || d.slug.ends_with("/index") || d.slug.ends_with('/'))
            })
            .map(|d| Row {
                slug: &d.slug,
                title: d
                    .frontmatter
                    .get("title")
                    .and_then(Value::as_str)
                    .unwrap_or("Untitled"),
                date: (!d.is_folder_or_tag_virtual).then_some(match d.default_date_type.as_str() {
                    "created" => d.created_ms,
                    "published" => d.published_ms,
                    _ => d.modified_ms,
                }),
                tags: (opts["showTags"] != false).then_some(&d.tags),
            })
            .collect();
        rows.sort_by(|a, b| match (a.date, b.date) {
            (None, None) => a.title.to_lowercase().cmp(&b.title.to_lowercase()),
            _ => b.date.cmp(&a.date),
        });
        let limit = opts["limit"].as_u64().unwrap_or(3) as usize;
        let remaining = if opts["linkToMore"].is_string() {
            rows.len().saturating_sub(limit)
        } else {
            0
        };
        rows.truncate(limit);
        Self { rows, remaining }
    }

    pub(super) fn node(&self, slug: &str, opts: &Value, locale: &str, dates: bool) -> Value {
        let title = opts["title"]
            .as_str()
            .unwrap_or_else(|| label(locale, "recent"));
        let mut rows = Vec::with_capacity(self.rows.len());
        for row in &self.rows {
            let link = json!({"t":"a","p":{"href":href(slug,row.slug),"className":"internal"},"c":row.title});
            let mut section =
                vec![json!({"t":"div","p":{"className":"desc"},"c":{"t":"h3","c":link}})];
            if dates && let Some(date) = row.date {
                let (iso, label) = format_short_date(date, locale);
                section.push(json!({
                    "t":"p", "p":{"className":"meta"},
                    "c":{"t":"time","p":{"datetime":iso},"c":label}
                }));
            }
            if let Some(tags) = row.tags {
                let mut items = Vec::with_capacity(tags.len());
                for tag in tags {
                    let target = href(slug, &format!("tags/{tag}"));
                    items.push(json!({"t":"li","c":{
                        "t":"a","p":{"className":"internal tag-link","href":target},"c":tag
                    }}));
                }
                section.push(json!({"t":"ul","p":{"className":"tags"},"c":items}));
            }
            rows.push(json!({
                "t":"li","p":{"className":"recent-li"},
                "c":{"t":"div","p":{"className":"section"},"c":section}
            }));
        }
        let mut children = vec![
            json!({"t":"h3","c":title}),
            json!({"t":"ul","p":{"className":"recent-ul"},"c":rows}),
        ];
        if self.remaining > 0
            && let Some(target) = opts["linkToMore"].as_str().filter(|s| !s.is_empty())
        {
            let label = counted(locale, "remaining", self.remaining);
            children.push(json!({"t":"p","c":{"t":"a","p":{"href":href(slug,target)},"c":label}}));
        }
        with_attr(
            json!({"t":"div","p":{"className":"recent-notes"},"c":children}),
            "recent-notes",
            "RecentNotes",
        )
    }
}
