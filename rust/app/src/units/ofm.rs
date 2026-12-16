// The CLI runs the OFM addon inside the same single-worker staged build.
use std::process::ExitCode;

pub fn run(command: &str, matches: &clap::ArgMatches) -> ExitCode {
    super::ast::run(command, matches)
}

#[cfg(test)]
mod tests {
    use ofm_rs::port::{parse_ofm, visits};
    use serde_json::Value;

    #[test]
    fn positions_count_utf16_including_crlf() {
        let tree: Value =
            serde_json::from_str(&parse_ofm("# 🦀\r\n\r\n[[A]]".into()).unwrap()).unwrap();
        assert_eq!(
            tree["children"][0]["children"][0]["position"]["end"]["column"],
            5
        );
        assert_eq!(tree["children"][1]["position"]["start"]["offset"], 8);
        assert_eq!(tree["children"][1]["children"][0]["type"], "wikilink");
    }

    #[test]
    fn walk_returns_paths_in_document_order() {
        let raw = parse_ofm("> [!note] Title\n> # A\n\n# B".into()).unwrap();
        assert_eq!(
            visits(raw, vec!["heading".into(), "callout".into()]).unwrap(),
            "[[0],[0,1],[1]]"
        );
    }

    #[test]
    fn parses_wikilink_aliases_containing_inline_code() {
        let tree: Value = serde_json::from_str(
            &parse_ofm("such as [[Bases|`.base`]] and [[Canvas|`.canvas`]] files".into()).unwrap(),
        )
        .unwrap();
        let kids = tree["children"][0]["children"].as_array().unwrap();
        assert_eq!(kids[0]["type"], "text");
        assert_eq!(kids[0]["value"], "such as ");
        assert_eq!(kids[1]["type"], "wikilink");
        assert_eq!(kids[1]["path"], "Bases");
        assert_eq!(kids[1]["alias"], "`.base`");
        assert_eq!(kids[2]["type"], "text");
        assert_eq!(kids[2]["value"], " and ");
        assert_eq!(kids[3]["type"], "wikilink");
        assert_eq!(kids[3]["path"], "Canvas");
        assert_eq!(kids[3]["alias"], "`.canvas`");
        assert_eq!(kids[4]["type"], "text");
        assert_eq!(kids[4]["value"], " files");
    }
}
