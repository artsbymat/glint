use std::process::ExitCode;

pub fn run(command: &str, matches: &clap::ArgMatches) -> ExitCode {
    super::latex::run(command, matches)
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};
    use syntax_rs::port::syntax;

    fn call(op: &str, payload: Value) -> Value {
        let out = syntax(json!([op, payload]).to_string()).unwrap();
        serde_json::from_str(&out).unwrap()
    }

    #[test]
    fn classifies_textmate_scopes_in_reverse_order() {
        assert_eq!(
            call(
                "classify",
                json!({
                    "token": {
                        "explanation": [{
                            "scopes": [
                                {"scopeName": "meta.function-call.ts"},
                                {"scopeName": "entity.name.function.ts"}
                            ]
                        }]
                    }
                })
            ),
            json!("function")
        );
        assert_eq!(
            call(
                "classify",
                json!({
                    "token": {
                        "explanation": [{
                            "scopes": [
                                {"scopeName": "source.ts"},
                                {"scopeName": "keyword.control.flow.ts"}
                            ]
                        }]
                    }
                })
            ),
            json!("keyword")
        );
        assert_eq!(
            call(
                "classify",
                json!({
                    "token": {
                        "explanation": [{
                            "scopes": [{"scopeName": "source.ts"}]
                        }]
                    }
                })
            ),
            Value::Null
        );
    }

    #[test]
    fn resolves_options_and_clipboard_resources() {
        let opts = call("options", json!({"userOpts": {"keepBackground": true}}));
        assert_eq!(opts["clipboard"], true);
        assert_eq!(opts["tokenClassification"], true);
        assert_eq!(opts["codeOpts"]["keepBackground"], true);
        assert_eq!(opts["codeOpts"]["theme"]["light"], "github-light");
        assert_eq!(opts["codeOpts"]["theme"]["dark"], "github-dark");

        let with_clip = call("resources", json!({"clipboard": true}));
        assert_eq!(with_clip["js"].as_array().unwrap().len(), 1);
        assert_eq!(with_clip["css"].as_array().unwrap().len(), 1);
        assert!(
            with_clip["css"][0]["content"]
                .as_str()
                .unwrap()
                .contains("@layer quartz-base")
        );

        let no_clip = call("resources", json!({"clipboard": false}));
        assert_eq!(no_clip, json!({"js": [], "css": []}));
    }
}
