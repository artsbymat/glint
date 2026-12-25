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
    fn rss_descriptions_cannot_close_their_cdata_section() {
        let row = json!([{"slug":"a","title":"A","description":"x ]]> y","date":"2025-01-01T00:00:00Z"},false,false,0]);
        let xml = call(
            json!(["rss",{"baseUrl":"example.com","pageTitle":"T","locale":"Recent","rows":[row]}]),
        );
        let doc = roxmltree::Document::parse(xml.as_str().unwrap()).unwrap();
        let item = doc.descendants().find(|n| n.has_tag_name("item")).unwrap();
        let description = item.children().find(|n| n.has_tag_name("description"));
        let text: String = description
            .unwrap()
            .children()
            .filter_map(|n| n.text())
            .collect();
        assert_eq!(text.trim(), "x ]]> y");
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
