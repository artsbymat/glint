use std::process::ExitCode;

pub fn run(command: &str, matches: &clap::ArgMatches) -> ExitCode {
    super::ofm::run(command, matches)
}

#[cfg(test)]
mod tests {
    use hast_rs::port::hast;
    use serde_json::{Value, json};

    #[test]
    fn page_text_separates_cells_and_preserves_inline_text() {
        let tree = json!({"children":[{"type":"text","value":"one"},
            {"type":"element","tagName":"br","children":[]},
            {"type":"text","value":"two"},{"type":"text","value":"!"}]});
        assert_eq!(
            hast(json!(["text", tree]).to_string()).unwrap(),
            json!("one\ntwo!").to_string()
        );
    }
    #[test]
    fn crawl_link_preserves_footnote_class_and_marks_missing() {
        let input = json!(["link",{"tagName":"a","properties":{"href":"note","dataFootnoteRef":true},"children":[]},
            {"disableBrokenWikilinks":true},{"known":[],"full":"note","simple":"note","rel":"./note","decoded":"note","external":false}]);
        let result: Value = serde_json::from_str(&hast(input.to_string()).unwrap()).unwrap();
        assert_eq!(
            result[0]["properties"]["className"],
            json!(["internal", "broken"])
        );
        assert_eq!(result[1], json!(["note"]));
    }

    #[test]
    fn toc_distinguishes_null_from_absent_index() {
        let input = json!(["toc",[
            {"tagName":"h1","properties":{"dataTocEntry":null,"id":"first"}},
            {"tagName":"h2","properties":{"id":"second"}}],[{}]]);
        let result: Value = serde_json::from_str(&hast(input.to_string()).unwrap()).unwrap();
        assert_eq!(result[1][0]["slug"], "first");
    }
}
