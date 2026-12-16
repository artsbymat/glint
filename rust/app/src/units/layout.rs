use std::process::ExitCode;

pub fn run(command: &str, matches: &clap::ArgMatches) -> ExitCode {
    super::publish::run(command, matches)
}

#[cfg(test)]
mod tests {
    use layout_rs::port::layout;
    use serde_json::{Value, json};
    fn call(input: Value) -> Value {
        serde_json::from_str(&layout(input.to_string()).unwrap()).unwrap()
    }
    #[test]
    fn alias_boundaries() {
        for alias in ["../../x", "/../../x", "..\\..\\x"] {
            assert_eq!(call(json!(["alias",{"slug":"a/b","alias":alias}]))[1], true);
        }
        for n in [250, 251] {
            assert_eq!(
                call(json!(["alias",{"slug":"a","alias":"x".repeat(n)}]))[2],
                n > 250
            );
        }
    }
    #[test]
    fn layout_escapes_text_and_filters_attributes() {
        let html = call(
            json!(["page",{"lang":"en","dir":"ltr","header":[],"left":[],"right":[],"footer":[],"beforeBody":[],"afterBody":[],"body":{"t":"div","p":{"onclick":"bad","className":"test","data-a":false},"c":"<title>&"}}]),
        );
        assert!(
            html.as_str()
                .unwrap()
                .contains(r#"<div class="test" data-a="false">&lt;title>&amp;</div>"#)
        );
    }
    #[test]
    fn virtual_pages_allow_ellipsis_filenames_and_block_traversal() {
        let valid = json!([
            "folders",
            {
                "files": [{
                    "slug": "01.-daily-notes/wait...",
                    "relativePath": "01. Daily Notes/Wait....md",
                    "unlisted": false,
                    "frontmatter": {"title": "Wait", "tags": ["daily"]}
                }],
                "count": 1,
                "prefix": false,
                "folderLabel": "Folder"
            }
        ]);
        let folders = call(valid);
        let folder_slugs: Vec<&str> = folders[0]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|p| p["slug"].as_str())
            .collect();
        assert!(folder_slugs.contains(&"01.-daily-notes/index"));

        let tags = call(json!([
            "tags",
            {
                "files": [{
                    "slug": "01.-daily-notes/wait...",
                    "relativePath": "01. Daily Notes/Wait....md",
                    "unlisted": false,
                    "frontmatter": {"title": "Wait", "tags": ["daily", 2026]}
                }],
                "count": 1,
                "prefix": false,
                "tagLabel": "Tag",
                "indexLabel": "Tag Index"
            }
        ]));
        let tag_slugs: Vec<&str> = tags
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|p| p["slug"].as_str())
            .collect();
        assert!(tag_slugs.contains(&"tags/index"));
        assert!(tag_slugs.contains(&"tags/daily"));

        let traversal = call(json!([
            "folders",
            {
                "files": [{
                    "slug": "../escape",
                    "relativePath": "../escape.md",
                    "unlisted": false,
                    "frontmatter": {}
                }],
                "count": 1,
                "prefix": false,
                "folderLabel": "Folder"
            }
        ]));
        assert!(traversal.is_null());
    }
}
