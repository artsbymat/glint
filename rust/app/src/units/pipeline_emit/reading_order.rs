use super::super::multilingual::invalid;
use super::links::LinkCheck;
use super::*;

pub(super) const PROPERTY: &str = "reading-order";

#[derive(Clone, Copy, serde::Serialize)]
struct Neighbor<'a> {
    slug: &'a str,
    title: &'a str,
}

#[derive(Default, serde::Serialize)]
pub(super) struct Position<'a> {
    previous: Option<Neighbor<'a>>,
    next: Option<Neighbor<'a>>,
}

pub(super) type Positions<'a> = HashMap<&'a str, Position<'a>>;

fn source(doc: &SiteDoc) -> &str {
    doc.relative_path.as_deref().unwrap_or(&doc.slug)
}

fn targets(doc: &SiteDoc) -> io::Result<Vec<&str>> {
    let fail = |got: &Value| {
        invalid(format!(
            "{}: {PROPERTY} must be a list of quoted links such as \"[[Note]]\", got {got}",
            source(doc)
        ))
    };
    let items = match doc.frontmatter.get(PROPERTY) {
        None | Some(Value::Null) => return Ok(Vec::new()),
        Some(Value::Array(items)) => items,
        Some(other) => return Err(fail(other)),
    };
    items
        .iter()
        .map(|item| {
            let target = item
                .as_str()
                .and_then(|text| text.trim().strip_prefix("[[")?.strip_suffix("]]"))
                .and_then(|inner| inner.split('|').next())
                .ok_or_else(|| fail(item))?;
            Ok(doc
                .property_links
                .get(target)
                .map_or(target, |link| link.slug.as_str()))
        })
        .collect()
}

fn pages(docs: &[SiteDoc]) -> HashMap<&str, &SiteDoc> {
    docs.iter().map(|doc| (doc.slug.as_str(), doc)).collect()
}

pub(super) fn load<'a>(docs: &'a [SiteDoc], cfg: &PipelineConfig) -> io::Result<Positions<'a>> {
    let mut positions = Positions::new();
    if cfg.plugin_options("reading-order").is_none() {
        return Ok(positions);
    }
    let pages = pages(docs);
    let mut owners: HashMap<&str, &SiteDoc> = HashMap::new();
    for owner in docs {
        let mut notes: Vec<Neighbor<'a>> = Vec::new();
        for target in targets(owner)? {
            let Some(doc) = pages.get(target).filter(|doc| !doc.unlisted) else {
                continue;
            };
            if let Some(first) = owners.insert(&doc.slug, owner) {
                return Err(invalid(format!(
                    "{} is listed twice in {PROPERTY}: in {} and {}",
                    source(doc),
                    source(first),
                    source(owner)
                )));
            }
            notes.push(Neighbor {
                slug: &doc.slug,
                title: doc_title(doc),
            });
        }
        for (at, note) in notes.iter().enumerate() {
            positions.insert(
                note.slug,
                Position {
                    previous: at.checked_sub(1).map(|at| notes[at]),
                    next: notes.get(at + 1).copied(),
                },
            );
        }
    }
    Ok(positions)
}

pub(super) fn check(
    check: &mut LinkCheck,
    docs: &[SiteDoc],
    cfg: &PipelineConfig,
) -> io::Result<()> {
    if cfg.plugin_options("reading-order").is_none() {
        return Ok(());
    }
    let pages = pages(docs);
    for owner in docs {
        for target in targets(owner)? {
            if pages.get(target).is_none_or(|doc| !doc.unlisted) {
                check.link(&owner.slug, target);
            }
        }
    }
    Ok(())
}

pub(super) fn node(
    position: &Position<'_>,
    slug: &str,
    cfg: &PipelineConfig,
    locale: &str,
) -> Option<Value> {
    let links: Vec<Value> = [
        ("prev", "previous", position.previous),
        ("next", "next", position.next),
    ]
    .into_iter()
    .filter_map(|(rel, key, note)| {
        let note = note?;
        let href = resolve_relative(slug.into(), note.slug.into()).ok()?;
        Some(json!({
            "t": "a",
            "p": {"href": href, "rel": rel, "className": format!("internal reading-order-{rel}")},
            "c": [
                {"t": "span", "p": {"className": "reading-order-label"}, "c": cfg.markup.label(locale, key)},
                {"t": "span", "p": {"className": "reading-order-title"}, "c": note.title}
            ]
        }))
    })
    .collect();
    (!links.is_empty()).then(|| {
        with_attr(
            json!({"t": "nav", "p": {"className": "reading-order"}, "c": links}),
            "reading-order",
            "ReadingOrder",
        )
    })
}
