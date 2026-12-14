use quartz_path_core::{heading, slugify_file_path};
use serde_json::{Value as V, json};
type Output = Result<String, String>;

fn canonical(v: &mut V) {
    match v {
        V::Object(m) => {
            m.remove("position");
            m.sort_keys();
            for x in m.values_mut() {
                canonical(x)
            }
        }
        V::Array(a) => a.iter_mut().for_each(canonical),
        _ => {}
    }
}
fn offset(n: &V, side: &str) -> usize {
    n["position"][side]["offset"].as_u64().unwrap_or_default() as usize
}
fn raw<'a>(n: &V, source: &'a str) -> &'a str {
    source
        .get(offset(n, "start")..offset(n, "end"))
        .unwrap_or_default()
}
fn mdast(source: &str, opts: &markdown::ParseOptions) -> Result<V, String> {
    let ast = markdown::to_mdast(source, opts).map_err(|_| "invalid markdown")?;
    serde_json::to_value(ast).map_err(|_| "invalid tree".into())
}
// Micromark treats an ordered marker after indented code as an interrupt.
// Only 1 can interrupt. Reparse with other markers escaped to keep lazy lines.
fn interrupt_markers(tree: &V, source: &str) -> Vec<usize> {
    let mut markers = vec![];
    for pair in kids(tree).windows(2) {
        let (prev, list) = (&pair[0], &pair[1]);
        if list["type"] != "list" || list["ordered"] != true || list["start"] == 1 {
            continue;
        }
        let code = raw(prev, source);
        let indented =
            prev["type"] == "code" && (code.starts_with("    ") || code.starts_with('\t'));
        let continuation = prev["type"] == "paragraph"
            && list["position"]["start"]["line"].as_u64()
                == prev["position"]["end"]["line"].as_u64().map(|v| v + 1);
        if !indented && !continuation {
            continue;
        }
        let line = raw(list, source);
        if let Some(i) = line.find(['.', ')']) {
            markers.push(offset(list, "start") + i)
        }
    }
    markers
}
// Micromark classifies a literal underscore as punctuation beside stars.
// markdown-rs also treats it as a possible delimiter. Only shield underscores
// already parsed as text, leaving emphasis, URLs and code untouched.
fn literal_underscores(node: &V, source: &str, edits: &mut Vec<(usize, usize, &'static str)>) {
    // For a parsed emphasis delimiter the underscore must stay active.
    // A temporary punctuation boundary prevents stars on the other side
    // from being considered both openers and closers by markdown-rs.
    if matches!(s(node, "type"), "emphasis" | "strong") && raw(node, source).starts_with('_') {
        let start = offset(node, "start");
        let end = offset(node, "end");
        if source[..start].ends_with('*') {
            edits.push((start, start, "※"))
        }
        if source[end..].starts_with('*') {
            edits.push((end, end, "※"))
        }
    }
    if node["type"] == "text" && raw(node, source) == s(node, "value") {
        for (i, _) in raw(node, source).match_indices('_') {
            let pos = offset(node, "start") + i;
            if source[..pos].ends_with("**") || source[pos + 1..].starts_with("**") {
                edits.push((pos, pos + 1, "&#95;"));
            }
        }
    }
    for child in kids(node) {
        literal_underscores(child, source, edits)
    }
}
fn remove_boundaries(node: &mut V) {
    if node["type"] == "text" {
        node["value"] = json!(s(node, "value").replace('※', ""))
    }
    if let Some(children) = node.get_mut("children").and_then(V::as_array_mut) {
        for c in children.iter_mut() {
            remove_boundaries(c)
        }
        children.retain(|c| c["type"] != "text" || c["value"] != "");
    }
}
fn normalize_inline(n: &mut V, source: &str) {
    match s(n, "type") {
        "link" | "linkReference" => {
            // remark-gfm skips autolink replacement inside explicit links.
            if kids(n).iter().any(|c| c["type"] == "link") {
                let mut merged: Vec<V> = vec![];
                for child in kids(n) {
                    let nodes = if child["type"] == "link" {
                        kids(child)
                    } else {
                        std::slice::from_ref(child)
                    };
                    for node in nodes {
                        if node["type"] == "text"
                            && let Some(last) = merged.last_mut().filter(|l| l["type"] == "text")
                        {
                            last["value"] =
                                json!(format!("{}{}", s(last, "value"), s(node, "value")));
                        } else {
                            merged.push(node.clone())
                        }
                    }
                }
                n["children"] = V::Array(merged);
            }
        }
        "inlineCode" => {
            let value = s(n, "value");
            let span = raw(n, source).trim_matches('`');
            let padding = [' ', '\n', '\r'];
            if span.starts_with(padding) && span.ends_with(padding) {
                if span.trim_matches(padding).is_empty() {
                    n["value"] = json!(span)
                } else if value == span {
                    let left = if span.starts_with("\r\n") { 2 } else { 1 };
                    let right = if span.ends_with("\r\n") { 2 } else { 1 };
                    n["value"] = json!(&span[left..span.len() - right]);
                }
            }
        }
        "paragraph" => {
            // Partial tab stops in list continuation indentation are not content.
            let prefix = source
                .get(..offset(n, "start"))
                .unwrap_or_default()
                .rsplit('\n')
                .next()
                .unwrap_or_default();
            let mut after_break = prefix.contains('\t') || raw(n, source).starts_with('\t');
            if let Some(children) = n["children"].as_array_mut() {
                for child in children {
                    if child["type"] == "text" {
                        let v = s(child, "value");
                        if v.contains('\n') || after_break {
                            let mut result = String::new();
                            for (i, line) in v.split('\n').enumerate() {
                                if i > 0 {
                                    result.push('\n')
                                }
                                result.push_str(if i > 0 || after_break {
                                    line.trim_start_matches([' ', '\t'])
                                } else {
                                    line
                                });
                            }
                            child["value"] = json!(result);
                        }
                    }
                    after_break = child["type"] == "break";
                }
            }
        }
        _ => {}
    }
}
// remark-gfm also scans text after tokenization. This catches URLs next to
// punctuation which were not recognized as autolinks by the tokenizer.
fn link_literals(node: &mut V) {
    if matches!(s(node, "type"), "link" | "linkReference") {
        return;
    }
    let Some(children) = node.get_mut("children").and_then(V::as_array_mut) else {
        return;
    };
    for c in children.iter_mut() {
        link_literals(c)
    }
    if !children
        .iter()
        .any(|c| c["type"] == "text" && s(c, "value").contains('.'))
    {
        return;
    }
    let original = std::mem::take(children);
    for child in original {
        let value = s(&child, "value");
        if child["type"] != "text" || !value.contains('.') {
            children.push(child);
            continue;
        }
        let mut cursor = 0;
        let lower = value.to_ascii_lowercase();
        for (start, _) in lower.match_indices(['h', 'w']) {
            let prefix = &lower[start..];
            let www = prefix.starts_with("www.");
            let domain_start = start
                + if www {
                    0
                } else if prefix.starts_with("https://") {
                    8
                } else if prefix.starts_with("http://") {
                    7
                } else {
                    continue;
                };
            if start < cursor
                || value[..start]
                    .chars()
                    .next_back()
                    .is_some_and(|c| c.is_alphanumeric())
            {
                continue;
            }
            let rest = &value[domain_start..];
            let domain = rest
                .split(|c: char| !c.is_ascii_alphanumeric() && !matches!(c, '-' | '_' | '.'))
                .next()
                .unwrap_or_default();
            if !domain.contains('.')
                || !domain.starts_with(|c: char| c.is_ascii_alphanumeric())
                || domain.rsplit('.').take(2).any(|label| {
                    label.contains('_')
                        || !label.is_empty() && !label.bytes().any(|b| b.is_ascii_alphanumeric())
                })
            {
                continue;
            }
            let end = domain_start + rest.find([' ', '\t', '\n', '\r']).unwrap_or(rest.len());
            let token = &value[start..end];
            let mut href = token.trim_end_matches(|c| r#"!"&'),.:;<>?]}"#.contains(c));
            let mut balance = href
                .matches('(')
                .count()
                .saturating_sub(href.matches(')').count());
            while balance > 0 {
                let Some(i) = token[href.len()..].find(')') else {
                    break;
                };
                href = &token[..href.len() + i + 1];
                balance -= 1;
            }
            if start > cursor {
                children.push(text(&value[cursor..start]))
            }
            let url = if www {
                format!("http://{href}")
            } else {
                href.to_owned()
            };
            children.push(json!({"type":"link","title":null,"url":url,"children":[text(href)]}));
            cursor = start + href.len();
        }
        if cursor == 0 {
            children.push(child)
        } else if cursor < value.len() {
            children.push(text(&value[cursor..]))
        }
    }
}
fn parse(source: &str) -> Result<V, String> {
    let mut opts = markdown::ParseOptions::gfm();
    opts.constructs.frontmatter = true;
    let mut tree = mdast(source, &opts)?;
    let mut edits: Vec<_> = interrupt_markers(&tree, source)
        .into_iter()
        .map(|i| (i, i, "\\"))
        .collect();
    if source.contains("_**") || source.contains("**_") {
        literal_underscores(&tree, source, &mut edits)
    }
    // Never remove punctuation belonging to the author, including entities.
    if edits.iter().any(|e| e.2 == "※") && (source.contains('※') || tree.to_string().contains('※'))
    {
        edits.retain(|e| e.2 != "※");
    }
    let temporary = edits.iter().any(|e| e.2 == "※");
    let mut corrected = std::borrow::Cow::Borrowed(source);
    if !edits.is_empty() {
        edits.sort_unstable();
        for (start, end, replacement) in edits.into_iter().rev() {
            corrected.to_mut().replace_range(start..end, replacement)
        }
        tree = mdast(&corrected, &opts)?;
    }
    fn defaults(n: &mut V, source: &str) {
        normalize_inline(n, source);

        // A single paragraph cannot have a blank line between child blocks.
        if n["type"] == "listItem" && kids(n).len() == 1 && kids(n)[0]["type"] == "paragraph" {
            n["spread"] = json!(false)
        }
        let key = match s(n, "type") {
            "link" | "image" => "title",
            "listItem" => "checked",
            "list" => "start",
            "code" => {
                if n.get("meta").is_none() {
                    n["meta"] = V::Null
                }
                "lang"
            }
            _ => "",
        };
        if !key.is_empty() && n.get(key).is_none() {
            n[key] = V::Null
        }
        if let Some(a) = n.get_mut("children").and_then(V::as_array_mut) {
            for c in a {
                defaults(c, source)
            }
        }
    }
    defaults(&mut tree, &corrected);
    if temporary {
        remove_boundaries(&mut tree)
    }
    link_literals(&mut tree);
    canonical(&mut tree);
    Ok(tree)
}
pub fn parse_gfm(source: String) -> Output {
    Ok(parse(&source)?.to_string())
}
pub fn to_hast(source: String) -> Output {
    Ok(to_hast_value(source)?.to_string())
}
/// MDAST source string to a HAST value, without serializing the result to JSON.
pub fn to_hast_value(source: String) -> Result<V, String> {
    let raw = serde_json::from_str::<V>(&source)
        .ok()
        .filter(|n| n["type"] == "root" && n["children"].is_array());
    let fallback = raw.is_none();
    let tree = match raw {
        Some(n) => n,
        None => parse(&source)?,
    };
    let mut out = State::default().one(&tree, &V::Null, 0);
    if fallback {
        canonical(&mut out)
    }
    Ok(out)
}
/// An already-parsed MDAST root to HAST. Matches the value path of `to_hast`, which is
/// what the build always takes, without serializing and reparsing the tree.
pub fn to_hast_tree(tree: &V) -> V {
    State::default().one(tree, &V::Null, 0)
}
fn s<'a>(n: &'a V, key: &str) -> &'a str {
    n[key].as_str().unwrap_or_default()
}
fn kids(n: &V) -> &[V] {
    n["children"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
}
fn text(value: &str) -> V {
    json!({"type":"text","value":value})
}
fn el(name: &str, p: V, c: Vec<V>) -> V {
    let mut e = json!({"type":"element","tagName":name});
    e["properties"] = p;
    e["children"] = V::Array(c);
    e
}
fn wrap(c: Vec<V>, loose: bool) -> Vec<V> {
    let mut out = vec![];
    for (i, x) in c.into_iter().enumerate() {
        if loose || i > 0 {
            out.push(text("\n"))
        }
        out.push(x)
    }
    if loose {
        out.push(text("\n"))
    }
    out
}
fn patch(n: &V, mut out: V) -> V {
    if n["position"].is_object() {
        out["position"] = json!({"start":n["position"]["start"],"end":n["position"]["end"]})
    }
    out
}
fn data(n: &V, mut out: V) -> V {
    let d = &n["data"];
    if let Some(name) = d["hName"].as_str() {
        if out["type"] != "element" {
            out = el(name, json!({}), vec![out])
        } else {
            out["tagName"] = json!(name)
        }
    }
    if out["type"] == "element" {
        if let Some(p) = d["hProperties"].as_object() {
            for (k, v) in p {
                out["properties"][k] = v.clone()
            }
        }
        if d["hChildren"].is_array() {
            out["children"] = d["hChildren"].clone()
        }
    }
    out
}
fn uri(v: &str) -> String {
    use std::fmt::Write;
    let mut result = String::new();
    for (i, &b) in v.as_bytes().iter().enumerate() {
        if matches!(b,b'!'|b'#'|b'$'|b'&'..=b';'|b'='|b'?'..=b'Z'|b'_'|b'a'..=b'z'|b'~')
            || b == b'%'
                && v.as_bytes()
                    .get(i + 1..i + 3)
                    .is_some_and(|a| a.iter().all(u8::is_ascii_alphanumeric))
        {
            result.push(b as char)
        } else {
            let _ = write!(&mut result, "%{b:02X}");
        }
    }
    result
}
fn trim_lines(v: &str) -> String {
    let lines = v.split_inclusive(['\r', '\n']).peekable();
    let mut r = String::new();
    for line in lines {
        let part = line.trim_end_matches(['\n', '\r']);
        let body = if r.is_empty() {
            part
        } else {
            part.trim_start_matches([' ', '\t'])
        };
        r.push_str(if part.len() < line.len() {
            body.trim_end_matches([' ', '\t'])
        } else {
            body
        });
        r.push_str(&line[part.len()..]);
    }
    r
}
#[derive(Default)]
struct State {
    refs: Vec<(String, usize)>,
}
impl State {
    fn all(&mut self, n: &V) -> Vec<V> {
        let mut c = vec![];
        let mut br = false;
        for (i, x) in kids(n).iter().enumerate() {
            let mut h = self.one(x, n, i);
            if h.is_null() {
                continue;
            }
            if br {
                let t = if h["type"] == "text" {
                    Some(&mut h)
                } else {
                    h.get_mut("children")
                        .and_then(V::as_array_mut)
                        .and_then(|a| a.first_mut())
                };
                if let Some(t) = t.filter(|x| x["type"] == "text") {
                    t["value"] = json!(s(t, "value").trim_start_matches([' ', '\t']))
                }
            }
            c.push(h);
            br = x["type"] == "break";
            if br {
                c.push(text("\n"))
            }
        }
        c
    }
    fn one(&mut self, n: &V, parent: &V, index: usize) -> V {
        let t = s(n, "type");
        let v = s(n, "value");
        let mut p = json!({});
        let mut c = self.all_unless_definition(n);
        let out = match t {
            "yaml" | "toml" | "definition" | "footnoteDefinition" => return V::Null,
            "root" => {
                let mut a = wrap(c, false);
                self.footer(n, &mut a);
                let mut r = json!({"type":"root"});
                r["children"] = V::Array(a);
                r
            }
            "text" => text(&trim_lines(v)),
            "html" => json!({"type":"raw","value":v}),
            "inlineCode" => el(
                "code",
                p,
                vec![patch(
                    n,
                    text(&v.replace("\r\n", " ").replace(['\r', '\n'], " ")),
                )],
            ),
            "code" => {
                if let Some(lang) = s(n, "lang").split_whitespace().next() {
                    p["className"] = json!([format!("language-{lang}")])
                }
                let mut code = el(
                    "code",
                    p,
                    vec![text(&if v.is_empty() {
                        String::new()
                    } else {
                        format!("{v}\n")
                    })],
                );
                if !s(n, "meta").is_empty() {
                    code["data"] = json!({"meta":n["meta"]})
                }
                el("pre", json!({}), vec![data(n, patch(n, code))])
            }
            "heading" => el(&format!("h{}", n["depth"]), p, c),
            "blockquote" => el(t, p, wrap(c, true)),
            "list" => {
                if let Some(start) = n["start"].as_i64().filter(|x| *x != 1) {
                    p["start"] = json!(start)
                }
                if c.iter()
                    .any(|li| li["properties"]["className"][0] == "task-list-item")
                {
                    p["className"] = json!(["contains-task-list"])
                }
                el(
                    if n["ordered"] == true { "ol" } else { "ul" },
                    p,
                    wrap(c, true),
                )
            }
            "listItem" => {
                let loose = parent["spread"] == true
                    || kids(parent)
                        .iter()
                        .any(|x| x["spread"].as_bool().unwrap_or(kids(x).len() > 1));
                if let Some(check) = n["checked"].as_bool() {
                    p["className"] = json!(["task-list-item"]);
                    if c.first().is_none_or(|x| x["tagName"] != "p") {
                        c.insert(0, el("p", json!({}), vec![]))
                    }
                    if let Some(a) = c[0]["children"].as_array_mut() {
                        if !a.is_empty() {
                            a.insert(0, text(" "))
                        }
                        a.insert(
                            0,
                            el(
                                "input",
                                json!({"type":"checkbox","checked":check,"disabled":true}),
                                vec![],
                            ),
                        )
                    }
                }
                let mut a = vec![];
                let mut para = false;
                for (i, mut child) in c.into_iter().enumerate() {
                    para = child["tagName"] == "p";
                    if loose || i > 0 || !para {
                        a.push(text("\n"))
                    }
                    if !loose && para {
                        if let Some(k) = child["children"].as_array_mut() {
                            a.append(k)
                        }
                    } else {
                        a.push(child)
                    }
                }
                if !a.is_empty() && (loose || !para) {
                    a.push(text("\n"))
                }
                el("li", p, a)
            }
            "table" => {
                let mut parts = vec![];
                if !c.is_empty() {
                    parts.push(patch(
                        &kids(n)[0],
                        el("thead", json!({}), wrap(vec![c.remove(0)], true)),
                    ));
                    if !c.is_empty() {
                        let mut body = el("tbody", json!({}), wrap(c, true));
                        let rows = kids(n);
                        if rows[1]["position"].is_object() {
                            body["position"] = json!({"start":rows[1]["position"]["start"],"end":rows[rows.len()-1]["position"]["end"]})
                        }
                        parts.push(body)
                    }
                }
                el("table", p, wrap(parts, true))
            }
            "tableRow" => {
                if let Some(align) = parent["align"].as_array() {
                    c.resize(align.len(), V::Null);
                    for (cell, a) in c.iter_mut().zip(align) {
                        if cell.is_null() {
                            *cell = el("td", json!({}), vec![])
                        }
                        if index == 0 {
                            cell["tagName"] = json!("th")
                        }
                        if !a.is_null() {
                            cell["properties"]["align"] = a.clone()
                        }
                    }
                }
                el("tr", p, wrap(c, true))
            }
            "link" | "image" => {
                let image = t == "image";
                p[if image { "src" } else { "href" }] = json!(uri(s(n, "url")));
                if image && !n["alt"].is_null() {
                    p["alt"] = n["alt"].clone()
                }
                if !n["title"].is_null() {
                    p["title"] = n["title"].clone()
                }
                el(if image { "img" } else { "a" }, p, c)
            }
            "footnoteReference" => {
                let key = s(n, "identifier").to_uppercase();
                let id = uri(&key.to_lowercase());
                let i = self
                    .refs
                    .iter()
                    .position(|x| x.0 == key)
                    .unwrap_or_else(|| {
                        self.refs.push((key, 0));
                        self.refs.len() - 1
                    });
                self.refs[i].1 += 1;
                let suffix = suffix(self.refs[i].1);
                let a = el(
                    "a",
                    json!({"href":format!("#user-content-fn-{id}"),"id":format!("user-content-fnref-{id}{suffix}"),"dataFootnoteRef":true,"ariaDescribedBy":["footnote-label"]}),
                    vec![text(&(i + 1).to_string())],
                );
                el("sup", p, vec![patch(n, a)])
            }
            _ => {
                let name = match t {
                    "break" => "br",
                    "paragraph" => "p",
                    "strong" => "strong",
                    "emphasis" => "em",
                    "delete" => "del",
                    "thematicBreak" => "hr",
                    "tableCell" => "td",
                    _ => "div",
                };
                if name == "div"
                    && n.get("value").is_some()
                    && n["data"]["hProperties"].is_null()
                    && n["data"]["hChildren"].is_null()
                {
                    text(v)
                } else {
                    el(name, p, c)
                }
            }
        };
        let out = patch(n, out);
        if t == "code" { out } else { data(n, out) }
    }
    fn all_unless_definition(&mut self, n: &V) -> Vec<V> {
        if n["type"] == "footnoteDefinition" {
            vec![]
        } else {
            self.all(n)
        }
    }
    fn footer(&mut self, n: &V, a: &mut Vec<V>) {
        let mut items = vec![];
        let mut i = 0;
        while i < self.refs.len() {
            let (key, count) = self.refs[i].clone();
            i += 1;
            let Some(def) = kids(n).iter().find(|x| {
                x["type"] == "footnoteDefinition" && s(x, "identifier").to_uppercase() == key
            }) else {
                continue;
            };
            let id = uri(&key.to_lowercase());
            let mut c = self.all(def);
            let target = if c.last().is_some_and(|x| x["tagName"] == "p") {
                let j = c.len() - 1;
                let Some(nodes) = c[j]["children"].as_array_mut() else {
                    continue;
                };
                if let Some(t) = nodes.last_mut().filter(|x| x["type"] == "text") {
                    t["value"] = json!(format!("{} ", s(t, "value")))
                } else {
                    nodes.push(text(" "))
                }
                nodes
            } else {
                &mut c
            };
            for k in 1..=count {
                let mut body = vec![text("↩")];
                if k > 1 {
                    target.push(text(" "));
                    body.push(el("sup", json!({}), vec![text(&k.to_string())]))
                }
                let tail = suffix(k);
                target.push(el("a",json!({"href":format!("#user-content-fnref-{id}{tail}"),"dataFootnoteBackref":"","ariaLabel":format!("Back to reference {i}{tail}"),"className":["data-footnote-backref"]}),body))
            }
            items.push(patch(
                def,
                el(
                    "li",
                    json!({"id":format!("user-content-fn-{id}")}),
                    wrap(c, true),
                ),
            ))
        }
        if !items.is_empty() {
            a.push(text("\n"));
            a.push(el(
                "section",
                json!({"dataFootnotes":true,"className":["footnotes"]}),
                vec![
                    el(
                        "h2",
                        json!({"className":["sr-only"],"id":"footnote-label"}),
                        vec![text("Footnotes")],
                    ),
                    text("\n"),
                    el("ol", json!({}), wrap(items, true)),
                    text("\n"),
                ],
            ))
        }
    }
}
fn suffix(i: usize) -> String {
    if i > 1 {
        format!("-{i}")
    } else {
        String::new()
    }
}
pub fn smart(value: String, prev: String, next: String, word: String, after: String) -> Output {
    Ok(smart_value(&value, &prev, &next, word, &after)
        .map(|v| v.to_string())
        .unwrap_or_default())
}
/// `smart`, returning `[replacement, word]` without the JSON round-trip.
pub fn smart_value(
    value: &str,
    prev: &str,
    next: &str,
    mut word: String,
    after: &str,
) -> Option<V> {
    let quote = |s: &str| matches!(s, "'" | "\"");
    let punct = |s: &str| matches!(s, "PunctuationNode" | "SymbolNode");
    let open = |s: &str| if s == "'" { "‘" } else { "“" };
    let replacement = match value {
        "``" => "“",
        "''" => "”",
        "--" => "—",
        v if v.len() >= 3 && v.bytes().all(|b| b == b'.') => "…",
        v if quote(v) => {
            let boundary = prev == "WhiteSpaceNode" || punct(prev);
            let decade = matches!(word.as_bytes(), [b'0'..=b'9', b'0'..=b'9', b's']);
            let close = if punct(next) && after != "WordNode" {
                true
            } else if punct(next) && quote(&word) {
                word = open(&word).into();
                false
            } else if !next.is_empty() && decade {
                true
            } else if boundary && next == "WordNode" {
                false
            } else {
                (!prev.is_empty() && !boundary)
                    || next.is_empty()
                    || next == "WhiteSpaceNode"
                    || v == "'" && word == "s"
            };
            if close {
                if v == "'" { "’" } else { "”" }
            } else {
                open(v)
            }
        }
        v => v,
    };
    Some(json!([replacement, word]))
}
pub fn callout_frame(
    kind: String,
    extra: String,
    title: String,
    fold: String,
    body: bool,
) -> Output {
    Ok(callout_frame_value(&kind, &extra, &title, &fold, body).to_string())
}
/// `calloutFrame`, returning `[children, data]` without the JSON round-trip.
pub fn callout_frame_value(kind: &str, extra: &str, title: &str, fold: &str, body: bool) -> V {
    let collapse = matches!(fold, "+" | "-");
    let mut classes = vec!["callout", kind];
    let mut icon = String::new();
    if collapse {
        classes.push("is-collapsible");
        let suffix = if fold == "-" {
            classes.push("is-collapsed");
            " is-collapsed"
        } else {
            ""
        };
        icon = format!(r#"<div class="fold-callout-icon callout-fold{suffix}"></div>"#);
    }
    let html = format!(
        r#"<div class="callout-title"><div class="callout-icon"></div><div class="callout-title-inner">{title}</div>{icon}</div>"#
    );
    let mut c = vec![json!({"type":"html","value":html})];
    if body {
        c.push(json!({"type":"blockquote","data":{"hName":"div","hProperties":{"className":["callout-content"]}},"children":[null]}))
    }
    let mut p = json!({"className":classes,"data-callout":kind,"data-callout-fold":collapse});
    if !extra.is_empty() {
        p["data-callout-metadata"] = json!(extra)
    }
    json!([c,{"hName":"div","hProperties":p}])
}
fn escape(v: &str) -> String {
    v.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
pub fn wiki(fp: String, anchor: String, label: String, embed: bool) -> Output {
    Ok(wiki_value(&fp, &anchor, &label, embed)?.to_string())
}
/// `wiki`, returning the node without the JSON round-trip.
pub fn wiki_value(fp: &str, anchor: &str, label: &str, embed: bool) -> Result<V, String> {
    let block = if anchor.is_empty() {
        String::new()
    } else if anchor.starts_with('^') {
        format!("#{anchor}")
    } else {
        format!("#{}", heading(anchor))
    };
    if embed {
        let strip = fp
            .rsplit('/')
            .next()
            .is_some_and(|v| v.len() > 3 && v.to_ascii_lowercase().ends_with(".md"));
        let url = escape(&slugify_file_path(fp.to_owned(), strip)?);
        let b = escape(&block);
        let alias = escape(label);
        let html = format!(
            r#"<div class="transclude internal-embed markdown-embed inline-embed is-loaded" data-url="{url}" data-block="{b}" data-embed-alias="{alias}"><a href="{url}{b}" class="transclude-inner">Transclude of {url}{b}</a></div>"#
        );
        return Ok(json!({"type":"html","data":{"hProperties":{"transclude":true}},"value":html}));
    }
    let display = if !label.is_empty() {
        label
    } else if fp.is_empty() {
        anchor
    } else if anchor.is_empty() {
        fp
    } else {
        return Ok(
            json!({"type":"link","url":format!("{fp}{block}"),"children":[text(&format!("{fp} > {anchor}"))],"data":{"hProperties":{"dataWikilink":true}}}),
        );
    };
    Ok(
        json!({"type":"link","url":format!("{fp}{block}"),"children":[text(display)],"data":{"hProperties":{"dataWikilink":true}}}),
    )
}
pub fn media(src: String, alt: String, width: String, height: String) -> Output {
    let mut p = json!({"className":["internal-embed","media-embed","image-embed","is-loaded"],"src":src,"alt":alt});
    for (k, v) in [("width", width), ("height", height)] {
        if !v.is_empty() && v != "auto" {
            p[k] = json!(v)
        }
    }
    Ok(json!({"hName":"span","hProperties":p}).to_string())
}
pub fn block_id(value: String) -> Output {
    if let Some((prefix, id)) = value.rsplit_once('^')
        && prefix
            .chars()
            .next_back()
            .is_none_or(|c| c == '\u{feff}' || c.is_whitespace() && c != '\u{85}')
        && !id.is_empty()
        && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
    {
        return Ok(id.into());
    }
    Ok(String::new())
}
pub fn mark_data() -> Result<String, String> {
    Ok(json!({"hName":"mark","hProperties":{"className":["text-highlight"]}}).to_string())
}
pub fn comment_element(kind: String, name: String) -> Result<bool, String> {
    Ok(kind == "element" && name == "obsidian-comment")
}
pub fn block_shield(tag: String, wiki: bool, classes: Vec<String>) -> Result<bool, String> {
    Ok(matches!(
        tag.as_str(),
        "code" | "pre" | "math" | "svg" | "annotation" | "script" | "style"
    ) || tag == "a" && wiki
        || classes.iter().any(|c| {
            ["katex", "math", "MathJax"]
                .iter()
                .any(|p| c.starts_with(p))
        }))
}
pub fn block_target(id: String) -> Result<String, String> {
    Ok(format!("^{}", id.to_lowercase()))
}
