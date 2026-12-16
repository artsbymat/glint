use std::process::ExitCode;

pub fn run(command: &str, matches: &clap::ArgMatches) -> ExitCode {
    super::layout::run(command, matches)
}

#[cfg(test)]
mod tests {
    use latex_rs::port::latex;
    use serde_json::{Value, json};

    fn call(op: &str, payload: Value) -> Value {
        let out = latex(json!([op, payload]).to_string()).unwrap();
        serde_json::from_str(&out).unwrap()
    }

    #[test]
    fn marks_and_restores_obsidian_math_classes() {
        let tree = json!({
            "type": "root",
            "children": [
                {
                    "type": "element",
                    "tagName": "p",
                    "properties": {},
                    "children": [
                        {
                            "type": "element",
                            "tagName": "code",
                            "properties": {"className": ["language-math", "math-inline"]},
                            "children": [{"type": "text", "value": "e^{i\\pi}=-1"}]
                        }
                    ]
                },
                {
                    "type": "element",
                    "tagName": "pre",
                    "properties": {},
                    "children": [
                        {
                            "type": "element",
                            "tagName": "code",
                            "properties": {"className": ["language-math", "math-display"]},
                            "children": [{"type": "text", "value": "x^2"}]
                        }
                    ]
                }
            ]
        });
        let marked = call("mark", json!({"tree": tree}));
        assert_eq!(marked["children"][0]["children"][0]["tagName"], "span");
        assert_eq!(
            marked["children"][0]["children"][0]["properties"]["dataObsidianMath"],
            "inline"
        );
        assert_eq!(marked["children"][1]["tagName"], "div");
        assert_eq!(
            marked["children"][1]["properties"]["dataObsidianMath"],
            "block"
        );

        let restored = call("classes", json!({"tree": marked}));
        assert_eq!(restored[1], true);
        assert_eq!(
            restored[0]["children"][0]["children"][0]["properties"]["className"],
            json!(["math", "math-inline", "is-loaded"])
        );
        assert!(
            restored[0]["children"][0]["children"][0]["properties"]
                .get("dataObsidianMath")
                .is_none()
        );
        assert_eq!(
            restored[0]["children"][1]["properties"]["className"],
            json!(["math", "math-block", "is-loaded"])
        );
    }

    #[test]
    fn head_macros_resources_and_invalid_trees() {
        assert!(
            call("head", json!({"hasMath": true}))
                .as_str()
                .unwrap()
                .starts_with(r#"<link rel="stylesheet""#)
        );
        assert!(
            call("head", json!({"hasMath": false}))
                .as_str()
                .unwrap()
                .contains("<noscript")
        );
        assert_eq!(
            call(
                "macros",
                json!({"macros": {"\\R": "\\mathbb{R}", "N": "\\mathbb{N}"}})
            ),
            json!({"R": "\\mathbb{R}", "N": "\\mathbb{N}"})
        );
        assert!(
            call("resources", json!({}))["copyTexUrl"]
                .as_str()
                .unwrap()
                .ends_with("copy-tex.min.js")
        );
        assert_eq!(
            call("classes", json!({"tree": {"type": "root", "childre": []}})),
            Value::Null
        );
    }
}
