use std::process::ExitCode;

pub fn run(command: &str, matches: &clap::ArgMatches) -> ExitCode {
    super::syntax::run(command, matches)
}

#[cfg(test)]
mod tests {
    use og_rs::port::og;
    use serde_json::{Value, json};

    fn call(op: &str, payload: Value) -> Value {
        let out = og(json!([op, payload]).to_string()).unwrap();
        serde_json::from_str(&out).unwrap()
    }

    #[test]
    fn resolves_content_images_and_head_meta() {
        let files = json!(["Attachments/cover.png", "notes/cover.png", "dir/a.png"]);
        assert_eq!(
            call(
                "resolveImage",
                json!({"value": "![[cover.png|banner]]", "notePath": "notes/page.md", "allFiles": files})
            ),
            json!("notes/cover.png")
        );
        assert_eq!(
            call(
                "meta",
                json!({
                    "baseUrl": "example.com",
                    "isRealFile": true,
                    "slug": "notes/page",
                    "relativePath": "notes/page.md",
                    "frontmatter": {},
                    "allFiles": files,
                    "imageFormat": "webp"
                })
            ),
            json!({
                "ogImagePath": "https://example.com/notes/page-og-image.webp",
                "ogImageMimeType": "image/webp",
                "includeDimensions": true
            })
        );
        assert_eq!(
            call(
                "meta",
                json!({
                    "baseUrl": "example.com",
                    "isRealFile": true,
                    "slug": "notes/page",
                    "relativePath": "notes/page.md",
                    "frontmatter": {"socialImage": "[[cover.png]]"},
                    "allFiles": files,
                    "imageFormat": "webp"
                })
            ),
            json!({
                "ogImagePath": "https://example.com/notes/cover.png",
                "ogImageMimeType": "image/png",
                "includeDimensions": false
            })
        );
    }

    #[test]
    fn unescapes_description_and_normalizes_emoji_keys() {
        assert_eq!(
            call(
                "description",
                json!({
                    "fileData": {"frontmatter": {}, "description": "A &amp;lt; B &quot;C&quot;"},
                    "opts": {"defaultDescription": "Def", "useGeneratedDescription": true}
                })
            ),
            json!("A &lt; B \"C\"")
        );
        assert_eq!(
            call(
                "emoji",
                json!({
                    "map": {
                        "codePointToName": {"0023-FE0F-20E3": "hash"},
                        "nameToBase64": {"hash": "AAA"}
                    },
                    "code": "23-20e3"
                })
            ),
            json!("AAA")
        );
    }
}
