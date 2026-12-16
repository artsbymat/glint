// The gated addon is loaded in the single-worker staged Quartz process.
use std::process::ExitCode;

pub fn run(command: &str, matches: &clap::ArgMatches) -> ExitCode {
    super::markdown::run(command, matches)
}

#[cfg(test)]
mod tests {
    use ast_rs::port::*;
    use serde_json::Value;

    #[test]
    fn gfm_distinguishes_literal_and_active_delimiters() {
        for (src, expected) in [
            ("**a *_x_**b**", vec!["text", "emphasis", "strong"]),
            (
                "**a****_****b!** z",
                vec!["strong", "text", "strong", "text"],
            ),
        ] {
            let md: Value = serde_json::from_str(&parse_gfm(src.into()).unwrap()).unwrap();
            let nodes = md["children"][0]["children"].as_array().unwrap();
            assert_eq!(
                nodes
                    .iter()
                    .map(|n| n["type"].as_str().unwrap())
                    .collect::<Vec<_>>(),
                expected
            );
        }
    }

    #[test]
    fn custom_callout_hooks_survive_conversion() {
        for kind in ["arabic", "latin", "translation"] {
            let frame: Value = serde_json::from_str(
                &callout_frame(kind.into(), "rtl".into(), "Title".into(), "-".into(), true)
                    .unwrap(),
            )
            .unwrap();
            let mut md = serde_json::json!({"type":"root","children":[{"type":"callout","children":frame[0],"data":frame[1]}]});
            md["children"][0]["children"][1]["children"] = serde_json::json!([{"type":"paragraph","children":[{"type":"text","value":"Body"}]}]);
            let tree: Value = serde_json::from_str(&to_hast(md.to_string()).unwrap()).unwrap();
            let callout = &tree["children"][0];
            assert_eq!(callout["tagName"], "div");
            assert_eq!(callout["properties"]["data-callout"], kind);
            assert_eq!(callout["properties"]["className"][3], "is-collapsed");
            assert_eq!(
                callout["children"][1]["properties"]["className"][0],
                "callout-content"
            );
        }
    }

    #[test]
    fn block_ids_and_inline_escapes() {
        assert_eq!(block_id("a ^A-1".into()).unwrap(), "A-1");
        assert_eq!(block_target("A-1".into()).unwrap(), "^a-1");
        assert!(block_shield("a".into(), true, vec![]).unwrap());
        assert!(comment_element("element".into(), "obsidian-comment".into()).unwrap());
        let link = wiki("Note.md".into(), "^A-1".into(), "\"<&".into(), true).unwrap();
        assert!(link.contains("&quot;&lt;&amp;"));
        assert!(link.contains("#^A-1"));
    }
}
