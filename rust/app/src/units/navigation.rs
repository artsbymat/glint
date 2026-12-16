use std::process::ExitCode;

pub fn run(command: &str, matches: &clap::ArgMatches) -> ExitCode {
    super::dates::run(command, matches)
}

#[cfg(test)]
mod tests {
    use navigation_rs::port::navigation;
    use serde_json::{Value, json};

    const DOCS_CANVAS: &str = include_str!("../../../../packages/quartz/docs/Canvas.canvas");
    const DOCS_BASE: &str = include_str!("../../../../packages/quartz/docs/Base.base");

    fn call(op: &str, payload: Value) -> Value {
        let out = navigation(json!([op, payload]).to_string()).unwrap();
        serde_json::from_str(&out).unwrap()
    }

    #[test]
    fn docs_canvas_and_base_virtual_pages_and_files() {
        assert!(DOCS_BASE.contains("All Documentation"));
        let all_files = json!([
            "Base.base",
            "Canvas.canvas",
            "features/Bases.md",
            "features/Canvas.md",
            "plugins/CanvasPage.md"
        ]);
        assert_eq!(
            call("files", json!({"files": all_files, "ext": ".base"})),
            json!(["Base.base"])
        );
        assert_eq!(
            call("files", json!({"files": all_files, "ext": ".canvas"})),
            json!(["Canvas.canvas"])
        );

        let base_virtual = call(
            "virtual",
            json!({"path": "Base.base", "dir": "packages/quartz/docs"}),
        );
        assert_eq!(base_virtual[0], "base.base");
        assert_eq!(base_virtual[1], "Base");
        assert_eq!(base_virtual[2], "packages/quartz/docs/Base.base");
        assert_eq!(base_virtual[3]["file"]["ext"], "base");
        assert_eq!(base_virtual[3]["file"]["folder"], "/");

        let canvas_virtual = call(
            "virtual",
            json!({"path": "Canvas.canvas", "dir": "packages/quartz/docs"}),
        );
        assert_eq!(canvas_virtual[0], "canvas.canvas");
        assert_eq!(canvas_virtual[1], "Canvas");
        assert_eq!(canvas_virtual[2], "packages/quartz/docs/Canvas.canvas");
        assert_eq!(canvas_virtual[3], Value::Null);
    }

    #[test]
    fn docs_canvas_all_edges_and_bases_backlinks() {
        let canvas: Value = serde_json::from_str(DOCS_CANVAS).unwrap();
        let nodes = canvas["nodes"].as_array().unwrap();
        let edges = canvas["edges"].as_array().unwrap();
        assert_eq!(edges.len(), 9);

        for edge in edges {
            let from = nodes
                .iter()
                .find(|n| n["id"] == edge["fromNode"])
                .expect("fromNode must exist in Canvas.canvas");
            let to = nodes
                .iter()
                .find(|n| n["id"] == edge["toNode"])
                .expect("toNode must exist in Canvas.canvas");
            let geo = call(
                "edge",
                json!({
                    "from": from,
                    "to": to,
                    "fromSide": edge["fromSide"],
                    "toSide": edge["toSide"]
                }),
            );
            assert!(geo["d"].as_str().unwrap().starts_with("M "));
            assert!(geo["mid"]["x"].is_number());
            assert!(geo["mid"]["y"].is_number());
            assert_eq!(geo["fromSide"], edge["fromSide"]);
            assert_eq!(geo["toSide"], edge["toSide"]);
        }

        let listed = call(
            "list",
            json!({
                "files": [
                    {"slug": "base.base", "filePath": "Base.base", "unlisted": false, "links": ["plugins/basespage"]},
                    {"slug": "features/Bases", "filePath": "features/Bases.md", "unlisted": false, "links": ["base.base"]},
                    {"slug": "features/Canvas", "filePath": "features/Canvas.md", "unlisted": false, "links": ["canvas.canvas"]}
                ]
            }),
        );
        assert_eq!(listed[0], json!([0, 1, 2]));
        let pairs = listed[1].as_array().unwrap();
        assert!(pairs.contains(&json!(["base.base", ["features/Bases"]])));
        assert!(pairs.contains(&json!(["canvas.canvas", ["features/Canvas"]])));
        assert!(!pairs.iter().any(|p| p[0] == "plugins/basespage"));
    }
}
