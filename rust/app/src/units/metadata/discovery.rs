use ignore::WalkBuilder;
use paths_rs::port::content_candidate;
use serde_json::Value;
use std::{io, path::Path};

pub fn discover(root: &Path, config: &Value) -> io::Result<Value> {
    let ignored: Vec<String> =
        serde_json::from_value(config["configuration"]["ignorePatterns"].clone())?;
    // The fixture has literal names, relative to the root. Fail closed on new glob syntax.
    if ignored
        .iter()
        .any(|p| p.contains(['*', '?', '[', '{', '!']))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "unsupported ignore glob",
        ));
    }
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
        if !entry.file_type().is_some_and(|t| t.is_file()) {
            continue;
        }
        let path = entry
            .path()
            .strip_prefix(root)
            .map_err(io::Error::other)?
            .to_str()
            .ok_or(io::ErrorKind::InvalidData)?
            .to_string();
        if !content_candidate(path.clone(), ignored.clone(), false).map_err(io::Error::other)? {
            continue;
        }
        if content_candidate(path.clone(), ignored.clone(), true).map_err(io::Error::other)? {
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
