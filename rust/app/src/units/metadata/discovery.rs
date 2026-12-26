use globset::{GlobBuilder, GlobSetBuilder};
use ignore::WalkBuilder;
use paths_rs::port::content_candidate;
use serde_json::Value;
use std::{io, path::Path};

pub fn discover(root: &Path, config: &Value) -> io::Result<Value> {
    discover_with_dirs(root, config, |_| {})
}
pub(crate) fn discover_with_dirs(
    root: &Path,
    config: &Value,
    mut visit: impl FnMut(&Path),
) -> io::Result<Value> {
    let ignored: Vec<String> = match config["configuration"].get("ignorePatterns") {
        None | Some(Value::Null) => Vec::new(),
        Some(value) => serde_json::from_value(value.clone()).map_err(|e| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("configuration.ignorePatterns: {e}"),
            )
        })?,
    };
    let mut patterns = GlobSetBuilder::new();
    let mut exclude = Vec::new();
    for raw in &ignored {
        let (pattern, deny) = raw
            .strip_prefix('!')
            .map_or((raw.as_str(), true), |p| (p, false));
        let pattern = pattern.trim_start_matches("./").trim_end_matches('/');
        if pattern.is_empty() {
            continue;
        }
        let glob = GlobBuilder::new(pattern)
            .literal_separator(true)
            .backslash_escape(true)
            .build()
            .map_err(io::Error::other)?;
        patterns.add(glob);
        exclude.push(deny);
    }
    let patterns = patterns.build().map_err(io::Error::other)?;
    let mut all = Vec::new();
    let mut dotted = Vec::new();
    let walk = WalkBuilder::new(root)
        .parents(false)
        .ignore(false)
        .git_global(false)
        .git_exclude(false)
        .require_git(false)
        .follow_links(false)
        .build();
    for entry in walk {
        let entry = entry.map_err(io::Error::other)?;
        if entry.file_type().is_some_and(|t| t.is_dir()) {
            visit(entry.path());
        }
        if !entry.file_type().is_some_and(|t| t.is_file()) {
            continue;
        }
        let path = entry
            .path()
            .strip_prefix(root)
            .map_err(io::Error::other)?
            .to_str()
            .ok_or(io::ErrorKind::InvalidData)?
            .replace(std::path::MAIN_SEPARATOR, "/");
        // Match the file and its directory prefixes relative to the content root.
        // Later rules override earlier ones, without bypassing .gitignore or hidden files.
        let matched = Path::new(&path)
            .ancestors()
            .take_while(|p| !p.as_os_str().is_empty())
            .filter_map(|p| patterns.matches(p).last().copied())
            .max();
        if matched.is_some_and(|i| exclude[i])
            || !content_candidate(path.clone(), Vec::new(), false).map_err(io::Error::other)?
        {
            continue;
        }
        if content_candidate(path.clone(), Vec::new(), true).map_err(io::Error::other)? {
            dotted.push(path.clone());
        }
        all.push(path);
    }
    all.sort();
    dotted.sort();
    Ok(serde_json::json!({"all":all,"dotted":dotted}))
}
#[test]
fn fixture_rules_and_gitignore() {
    let root = std::env::temp_dir().join(format!("quartz-scan-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    for name in ["private", "nested", "nested/private"] {
        std::fs::create_dir(root.join(name)).unwrap();
    }
    for name in [
        "a.md",
        "private/x.md",
        "nested/private/b.md",
        ".secret.md",
        "ignored.md",
        "bare",
    ] {
        std::fs::write(root.join(name), "").unwrap();
    }
    std::fs::write(root.join(".gitignore"), "ignored.md\n").unwrap();
    let got = discover(
        &root,
        &serde_json::json!({"configuration":{"ignorePatterns":["private"]}}),
    )
    .unwrap();
    assert_eq!(
        got["dotted"],
        serde_json::json!(["a.md", "nested/private/b.md"])
    );
    assert_eq!(
        got["all"],
        serde_json::json!(["a.md", "bare", "nested/private/b.md"])
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn relative_globs_and_negation() {
    let root = std::env::temp_dir().join(format!("quartz-globs-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    for name in [
        "a.tmp",
        "sub/b.tmp",
        "notes/a.md",
        "notes/b.md",
        "notes/c.md",
        "drafts/t.md",
        "sub/drafts/t.md",
        "private/a.md",
        "nested/private/b.md",
        "other.md",
        "important.md",
        "ab1.rs",
        "abx.rs",
        "ab12.rs",
        "ab3.js",
    ] {
        let file = root.join(name);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, "").unwrap();
    }
    let config = serde_json::json!({"configuration":{"ignorePatterns":[
        "**/*.tmp","notes/{a,b}.md","**/drafts/**","*.md","!important.md",
        "private","ab[0-9].rs","ab?.js"
    ]}});
    let got = discover(&root, &config).unwrap();
    assert_eq!(
        got["all"],
        serde_json::json!([
            "ab12.rs",
            "abx.rs",
            "important.md",
            "nested/private/b.md",
            "notes/c.md"
        ])
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn missing_ignore_patterns_is_an_empty_list() {
    let root = std::env::temp_dir().join(format!("quartz-nopatterns-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    for name in ["a.md", ".secret.md"] {
        let file = root.join(name);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, "").unwrap();
    }
    // A config without ignorePatterns must not fail the build.
    let got = discover(&root, &serde_json::json!({"configuration": {}})).unwrap();
    assert_eq!(got["all"], serde_json::json!(["a.md"]));
    std::fs::remove_dir_all(root).unwrap();
}
