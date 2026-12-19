use super::locales;
use serde::Deserialize;
use serde_json::Value;
use std::collections::HashSet;
use std::io;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Multilingual {
    default_language: String,
    languages: Vec<Language>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Language {
    pub code: String,
    pub locale: String,
    pub label: String,
}

impl Multilingual {
    pub fn load(value: &Value) -> io::Result<Option<Self>> {
        if value.is_null() {
            return Ok(None);
        }
        let settings: Self = serde_json::from_value(value.clone())
            .map_err(|err| invalid(format!("multilingual: {err}")))?;
        let mut codes = HashSet::new();
        for language in &settings.languages {
            let code = language.code.as_str();
            if code.is_empty()
                || !code.split('-').all(|part| {
                    !part.is_empty()
                        && part
                            .bytes()
                            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
                })
                || matches!(code, "static" | "tags" | "index" | "404")
            {
                return Err(invalid(format!(
                    "multilingual: invalid language code {code:?}"
                )));
            }
            if !codes.insert(code) {
                return Err(invalid(format!(
                    "multilingual: duplicate language code {code:?}"
                )));
            }
            if !locales::supports(&language.locale) {
                return Err(invalid(format!(
                    "multilingual: unsupported locale {:?}",
                    language.locale
                )));
            }
            if language.label.trim().is_empty() {
                return Err(invalid(format!("multilingual: empty label for {code:?}")));
            }
        }
        if !codes.contains(settings.default_language.as_str()) {
            return Err(invalid(format!(
                "multilingual: default language {:?} is not configured",
                settings.default_language
            )));
        }
        Ok(Some(settings))
    }

    pub fn default_language(&self) -> &Language {
        self.language(&self.default_language)
    }

    pub fn language(&self, code: &str) -> &Language {
        self.languages
            .iter()
            .find(|language| language.code == code)
            .expect("configured language")
    }

    pub fn for_path(&self, path: &str) -> &Language {
        if let Some((first, _)) = path.split_once('/')
            && let Some(language) = self
                .languages
                .iter()
                .find(|language| language.code == first)
        {
            return language;
        }
        self.default_language()
    }

    pub fn prefix<'a>(&self, language: &'a Language) -> &'a str {
        if language.code == self.default_language {
            ""
        } else {
            &language.code
        }
    }

    pub fn languages(&self) -> &[Language] {
        &self.languages
    }
}

pub(super) fn route(prefix: &str, slug: &str) -> String {
    if prefix.is_empty() {
        slug.to_owned()
    } else {
        format!("{prefix}/{slug}")
    }
}

pub(super) fn invalid(message: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}
