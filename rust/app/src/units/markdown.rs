//! Markdown hooks run in the staged parser through the markdown-rs N-API addon.
use std::process::ExitCode;
pub fn run(command: &str, matches: &clap::ArgMatches) -> ExitCode {
    super::metadata::run(command, matches, "--rust-ast")
}

#[cfg(test)]
mod tests {
    use markdown_rs::port::*;
    #[test]
    fn excluded_headings_still_reserve_ids() {
        let result = outline(
            vec!["Intro".into(); 3],
            vec!["".into(), "3".into(), "2".into()],
            "3".into(),
            "1".into(),
        )
        .unwrap();
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&result).unwrap(),
            serde_json::json!({"indices":[1,2],"entries":[{"depth":1,"slug":"intro-1"},{"depth":0,"slug":"intro-2"}]})
        );
    }
    #[test]
    fn lists_and_mixed_links() {
        let normalized =
            normalize_lists(r#"{"tag":"A, a, C/D","alias":["Book/Book",3]}"#.into()).unwrap();
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&normalized).unwrap(),
            serde_json::json!({"tags":["a","c/d"],"aliases":["Book/Book","3"],"slugs":["book/index","3"]})
        );
        assert_eq!(
            front_links(r#"[a](<My Note.md> "label") [[Folder/Folder#Hi!|read]]"#.into()).unwrap(),
            ["folder/index#hi", "My Note.md"]
        );
    }
}
