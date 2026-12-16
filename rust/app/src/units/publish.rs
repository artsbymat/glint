use std::process::ExitCode;

pub fn run(command: &str, matches: &clap::ArgMatches) -> ExitCode {
    super::hast::run(command, matches)
}

#[cfg(test)]
mod tests {
    use publish_rs::port::publish;
    use serde_json::{Value, json};
    fn call(input: Value) -> Value {
        serde_json::from_str(&publish(input.to_string()).unwrap()).unwrap()
    }
    #[test]
    fn referenced_virtual_pages_and_drafts() {
        for (path, allowed) in [("test.MD", false), ("page.canvas", true)] {
            assert_eq!(
                call(json!(["explicit",{"relativePath":path,"referencedBy":["a"]}])),
                allowed
            );
        }
        assert_eq!(
            call(json!(["draft",{"frontmatter":{"draft":"true"}}])),
            true
        );
        assert_eq!(
            call(json!(["unlisted",{"frontmatter":{"unlisted":"true"}}])),
            Value::Null
        );
    }
    #[test]
    fn private_index_fields() {
        assert_eq!(call(json!(["entry",{"unlisted":true},{}])), Value::Null);
        let masked = call(json!(["encrypted",{"stealth":true,"unlisted":false},false]));
        assert_eq!(masked["unlisted"], true);
        assert_eq!(masked["description"], "");
        let row = call(json!(["entry",{"encrypted":true,"html":"hidden"},{"rssFullHtml":true}]));
        assert!(row.get("richContent").is_none());
    }
}
