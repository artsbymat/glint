use super::assets::local::{LocalPlugin, validate};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::{
    io,
    path::{Component, Path, PathBuf},
};

mod node;

#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Hook {
    PreMarkdown,
    TransformMarkdownAst,
    PostMarkdown,
}

impl Hook {
    fn name(self) -> &'static str {
        match self {
            Self::PreMarkdown => "preMarkdown",
            Self::TransformMarkdownAst => "transformMarkdownAst",
            Self::PostMarkdown => "postMarkdown",
        }
    }

    fn validate(self, output: &Value) -> io::Result<()> {
        let valid = match self {
            Self::PreMarkdown | Self::PostMarkdown => output.is_string(),
            Self::TransformMarkdownAst => {
                output["type"] == "root" && output["children"].is_array() && valid_node(output)
            }
        };
        if valid {
            return Ok(());
        }
        let expected = if self == Self::TransformMarkdownAst {
            "a Markdown AST root with typed nodes and children arrays"
        } else {
            "a string"
        };
        Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("expected {expected}"),
        ))
    }
}

fn valid_node(node: &Value) -> bool {
    node["type"].as_str().is_some_and(|name| !name.is_empty())
        && node.get("children").is_none_or(|children| {
            children
                .as_array()
                .is_some_and(|children| children.iter().all(valid_node))
        })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct BuildManifest {
    api_version: u32,
    module: String,
    hooks: Vec<Hook>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct HookPage<'a> {
    pub slug: &'a str,
    pub relative_path: &'a str,
    pub page_type: &'static str,
    pub frontmatter: &'a Map<String, Value>,
}

struct Plugin {
    name: String,
    order: f64,
    module: PathBuf,
    hooks: Vec<Hook>,
    options: std::sync::Arc<Value>,
}

#[derive(Default)]
pub(super) struct BuildHooks(Vec<Plugin>);

impl BuildHooks {
    pub(super) fn load(root: &Path, local_plugins: &[LocalPlugin]) -> io::Result<Self> {
        let mut plugins = Vec::new();
        for local in local_plugins {
            let name = local.name.as_str();
            let dir = &local.dir;
            let settings = &local.spec["build"];
            if settings.is_null() {
                continue;
            }
            let invalid = |message: &str| {
                io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("plugins/{name}/plugin.yaml build: {message}"),
                )
            };
            let settings: BuildManifest = BuildManifest::deserialize(settings)
                .map_err(|error| invalid(&error.to_string()))?;
            if settings.api_version != 1 {
                return Err(invalid("expected apiVersion: 1"));
            }
            if settings.hooks.is_empty()
                || settings
                    .hooks
                    .iter()
                    .enumerate()
                    .any(|(index, hook)| settings.hooks[..index].contains(hook))
            {
                return Err(invalid(
                    "hooks must contain at least one hook with no duplicates",
                ));
            }
            let module = Path::new(&settings.module);
            if settings.module.contains('\\')
                || module.extension().is_none_or(|ext| ext != "mjs")
                || !module
                    .components()
                    .all(|part| matches!(part, Component::Normal(_)))
            {
                return Err(invalid(
                    "module must be a relative .mjs file inside the plugin",
                ));
            }
            let module = dir.join(module);
            validate(root, &module).map_err(|error| invalid(&error.to_string()))?;
            if !module.is_file() {
                return Err(invalid(&format!("module {} is missing", settings.module)));
            }
            plugins.push(Plugin {
                name: name.into(),
                order: local.order,
                module: module.canonicalize()?,
                hooks: settings.hooks,
                options: local.options.clone(),
            });
        }
        plugins.sort_by(|a, b| {
            a.order
                .total_cmp(&b.order)
                .then_with(|| a.name.cmp(&b.name))
        });
        Ok(Self(plugins))
    }

    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    fn apply(&self, hook: Hook, page: &HookPage<'_>, mut input: Value) -> io::Result<Value> {
        for plugin in self.0.iter().filter(|plugin| plugin.hooks.contains(&hook)) {
            input = node::run(&plugin.module, hook.name(), page, &plugin.options, input)
                .and_then(|output| {
                    hook.validate(&output)?;
                    Ok(output)
                })
                .map_err(|error| {
                    io::Error::new(
                        error.kind(),
                        format!(
                            "Plugin {} hook {} failed for {} ({}): {error}",
                            plugin.name,
                            hook.name(),
                            page.slug,
                            page.relative_path,
                        ),
                    )
                })?;
        }
        Ok(input)
    }

    pub(super) fn pre_markdown<'a>(
        &self,
        page: &HookPage<'_>,
        markdown: &'a str,
    ) -> io::Result<std::borrow::Cow<'a, str>> {
        if !self
            .0
            .iter()
            .any(|plugin| plugin.hooks.contains(&Hook::PreMarkdown))
        {
            return Ok(markdown.into());
        }
        let output = self.apply(Hook::PreMarkdown, page, json!(markdown))?;
        Ok(output.as_str().unwrap().to_owned().into())
    }

    pub(super) fn markdown_ast(&self, page: &HookPage<'_>, ast: Value) -> io::Result<Value> {
        self.apply(Hook::TransformMarkdownAst, page, ast)
    }

    pub(super) fn post_markdown(&self, page: &HookPage<'_>, html: String) -> io::Result<String> {
        let output = self.apply(Hook::PostMarkdown, page, Value::String(html))?;
        match output {
            Value::String(html) => Ok(html),
            _ => unreachable!("validated hook result"),
        }
    }
}
