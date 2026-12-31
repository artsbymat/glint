use super::super::multilingual::{Language, invalid};
use super::*;

struct Translation<'a> {
    slug: &'a str,
    source: &'a str,
    language: &'a Language,
}

#[derive(Default)]
pub(super) struct Translations<'a> {
    groups: HashMap<&'a str, Vec<Translation<'a>>>,
}

impl<'a> Translations<'a> {
    pub(super) fn new(
        docs: &'a [SiteDoc],
        cfg: &'a PipelineConfig,
        listings: &HashMap<&str, String>,
    ) -> io::Result<Self> {
        let Some(settings) = &cfg.multilingual else {
            return Ok(Self::default());
        };
        let mut translations = Self::default();
        let content_enabled = cfg.plugin_options("content-page").is_some();
        for doc in docs {
            let Some(source) = doc
                .relative_path
                .as_deref()
                .filter(|path| path.ends_with(".md"))
            else {
                continue;
            };
            let Some(value) = doc.frontmatter.get("translationKey") else {
                continue;
            };
            let key = value
                .as_str()
                .map(str::trim)
                .filter(|key| !key.is_empty())
                .ok_or_else(|| {
                    invalid(format!(
                        "{source}: translationKey must be a nonempty string"
                    ))
                })?;
            let group = translations.groups.entry(key).or_default();
            let language = settings.for_path(&doc.slug);
            if let Some(other) = group
                .iter()
                .find(|other| other.language.code == language.code)
            {
                return Err(invalid(format!(
                    "duplicate translationKey {key:?} for {} in {} and {source}",
                    language.code, other.source,
                )));
            }
            group.push(Translation {
                slug: &doc.slug,
                source,
                language,
            });
        }
        let hidden: HashSet<_> = docs
            .iter()
            .filter(|doc| {
                doc.unlisted || (!content_enabled && !listings.contains_key(doc.slug.as_str()))
            })
            .map(|doc| doc.slug.as_str())
            .collect();
        for group in translations.groups.values_mut() {
            group.retain(|translation| !hidden.contains(translation.slug));
            group.sort_by_key(|translation| &translation.language.code);
        }
        Ok(translations)
    }

    pub(super) fn render(
        &self,
        cfg: &PipelineConfig,
        doc: &SiteDoc,
        head: &mut Value,
    ) -> io::Result<Option<Value>> {
        let Some(group) = doc
            .frontmatter
            .get("translationKey")
            .and_then(Value::as_str)
            .and_then(|key| self.groups.get(key.trim()))
            .filter(|group| group.len() > 1 && group.iter().any(|other| other.slug == doc.slug))
        else {
            return Ok(None);
        };
        let children = head["c"].as_array_mut().ok_or(io::ErrorKind::InvalidData)?;
        let mut items = Vec::new();
        for translation in group {
            let slug = simplify_slug(translation.slug.to_owned()).map_err(io::Error::other)?;
            let canonical =
                join_segments(vec![cfg.public_url(), slug]).map_err(io::Error::other)?;
            let locale = &translation.language.locale;
            let label = &translation.language.label;
            children.push(json!({"t": "link", "p": {
                "rel": "alternate", "hreflang": locale, "href": canonical
            }}));
            let current = translation.slug == doc.slug;
            let href = if current {
                String::new()
            } else {
                resolve_relative(doc.slug.clone(), translation.slug.to_owned())
                    .map_err(io::Error::other)?
            };
            items.push(json!({
                "t": "option",
                "p": {
                    "value": href,
                    "selected": current,
                    "aria-label": label,
                    "lang": locale
                },
                "c": translation.language.code.to_ascii_uppercase()
            }));
        }
        Ok(Some(json!({
            "t": "span",
            "p": {"style": "position: relative; display: inline-grid; width: max-content; flex: none; color: var(--color-heading);"},
            "c": [
                {
                    "t": "select",
                    "p": {
                        "className": "language-switcher",
                        "aria-label": "Language",
                        "style": "appearance: none; box-sizing: border-box; min-height: 44px; min-width: 44px; padding-inline: 0.75rem 2rem; border: 1px solid var(--color-border); border-radius: 6px; background: var(--color-background); color: inherit; font: inherit; font-size: 16px;"
                    },
                    "c": items
                },
                {
                    "t": "span",
                    "p": {
                        "aria-hidden": "true",
                        "style": "position: absolute; pointer-events: none; inset-inline-end: 0.75rem; top: 50%; width: 0.4rem; height: 0.4rem; border: solid currentColor; border-width: 0 2px 2px 0; transform: translateY(-65%) rotate(45deg);"
                    }
                }
            ]
        })))
    }
}
