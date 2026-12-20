//! One markdown-rs parse plus Obsidian token and coordinate handling.
#![forbid(unsafe_code)]
use regex::Regex;
use serde_json::{Value as V, json};
use std::sync::LazyLock;
use unicode_normalization::UnicodeNormalization;
fn sorted(v: &mut V) {
    match v {
        V::Array(a) => a.iter_mut().for_each(sorted),
        V::Object(o) => {
            o.sort_keys();
            o.values_mut().for_each(sorted)
        }
        _ => {}
    }
}
fn s<'a>(n: &'a V, k: &str) -> &'a str {
    n[k].as_str().unwrap_or_default()
}
fn typ(n: &V) -> &str {
    s(n, "type")
}
fn kids(n: &V) -> &[V] {
    n["children"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
}
fn offset(n: &V, k: &str) -> usize {
    n["position"][k]["offset"].as_u64().unwrap_or_default() as usize
}
pub fn visits(raw: String, kinds: Vec<String>) -> Result<String, String> {
    fn walk(n: &V, k: &[String], p: &mut Vec<usize>, out: &mut Vec<Vec<usize>>) {
        if !n["type"].is_string() {
            return;
        }
        if k.iter().any(|t| t == typ(n)) {
            out.push(p.clone())
        }
        for (i, c) in kids(n).iter().enumerate() {
            p.push(i);
            walk(c, k, p, out);
            p.pop();
        }
    }
    let mut paths = vec![];
    if let Ok(tree) = serde_json::from_str::<V>(&raw) {
        walk(&tree, &kinds, &mut vec![], &mut paths)
    }
    Ok(json!(paths).to_string())
}
struct Document<'a> {
    src: &'a str,
    units: Vec<usize>,
    lines: Vec<usize>,
    indents: V,
    in_anchor: bool,
}
impl<'a> Document<'a> {
    fn new(src: &'a str) -> Self {
        let mut units = vec![0; src.len() + 1];
        let mut lines = vec![0];
        let mut total = 0;
        for (i, c) in src.char_indices() {
            units[i..i + c.len_utf8()].fill(total);
            total += c.len_utf16();
            if c == '\n' || (c == '\r' && src.as_bytes().get(i + 1) != Some(&b'\n')) {
                lines.push(i + 1)
            }
        }
        units[src.len()] = total;
        Self {
            src,
            units,
            lines,
            indents: json!({}),
            in_anchor: false,
        }
    }
    fn line(&self, i: usize) -> usize {
        self.lines.partition_point(|p| *p <= i) - 1
    }
    fn point(&self, i: usize) -> V {
        let i = i.min(self.src.len());
        let l = self.line(i);
        json!({"line":l+1,"column":self.units[i]-self.units[self.lines[l]]+1,"offset":self.units[i]})
    }
    fn pos(&self, a: usize, b: usize) -> V {
        json!({"start":self.point(a),"end":self.point(b)})
    }
    fn slice(&self, a: usize, b: usize) -> &'a str {
        self.src.get(a..b).unwrap_or_default()
    }
    fn eol(&self, i: usize) -> usize {
        self.src.len().min(
            i + self
                .src
                .get(i..)
                .unwrap_or_default()
                .find(['\r', '\n'])
                .unwrap_or(self.src.len()),
        )
    }
    fn text(&self, a: usize, b: usize, v: &str) -> V {
        json!({"type":"text","value":v,"position":self.pos(a,b)})
    }
    fn indent(&mut self, line: usize, col: usize) {
        let key = (line + 1).to_string();
        let old = self.indents[&key].as_u64().unwrap_or_default() as usize;
        self.indents[key] = json!(old.max(col))
    }
    fn containers(&mut self, n: &V, a: usize, b: usize) {
        let start = self.line(a);
        let end = self.line(b);
        let off = a - self.lines[start];
        let body = self.slice(a, self.eol(a));
        match typ(n) {
            "listItem" => {
                let mut prefix = body.trim_start_matches([' ', '\t']);
                prefix = prefix.trim_start_matches(|c: char| c.is_ascii_digit());
                if !prefix.is_empty() {
                    prefix = prefix.get(1..).unwrap_or_default()
                }
                prefix = prefix.trim_start_matches([' ', '\t']);
                let width = body.len() - prefix.len();
                let task = if prefix.as_bytes().first() == Some(&b'[')
                    && prefix.as_bytes().get(2) == Some(&b']')
                    && prefix.as_bytes().get(3) == Some(&b' ')
                {
                    4
                } else {
                    0
                };
                self.indent(start, off + width + task);
                let maximum = off
                    + width
                    + usize::from(
                        width % 2 == 1
                            && body.trim_start().starts_with(|c: char| c.is_ascii_digit()),
                    );
                let limit = (start + 1..=end)
                    .filter_map(|l| {
                        let from = self.lines[l];
                        let row = self.slice(from, self.eol(from));
                        let spaces = row.len() - row.trim_start_matches(' ').len();
                        (spaces > off && !row.trim().is_empty()).then_some(spaces)
                    })
                    .min()
                    .unwrap_or(maximum)
                    .min(maximum);
                for l in start + 1..=end {
                    let from = self.lines[l];
                    let row = self.slice(from, self.eol(from));
                    let indent = if row.starts_with('\t') {
                        row.bytes().take_while(|c| *c == b'\t').count().min(off + 1)
                    } else {
                        row.len() - row.trim_start_matches(' ').len()
                    };
                    let target = if off > 0
                        && self.slice(self.lines[start], a).ends_with('\t')
                        && width == 2
                        && row.starts_with("    ")
                    {
                        4
                    } else {
                        limit
                    };
                    self.indent(l, indent.min(target))
                }
            }
            "blockquote" => {
                for l in start..=end {
                    let from = self.lines[l];
                    let row = self.slice(from, self.eol(from));
                    let mut i = if l == start {
                        off
                    } else {
                        self.indents[(l + 1).to_string()]
                            .as_u64()
                            .unwrap_or_default() as usize
                    };
                    let rest = row.get(i..).unwrap_or_default();
                    i += rest.len() - rest.trim_start_matches(' ').len();
                    if row.as_bytes().get(i) == Some(&b'>') {
                        i += 1;
                        if row.as_bytes().get(i) == Some(&b' ') {
                            i += 1
                        }
                    }
                    if !row.trim_start().starts_with('>') {
                        i = 0
                    }
                    self.indent(l, i)
                }
            }
            "footnoteDefinition" => {
                for l in start + 1..=end {
                    self.indent(l, 0)
                }
                if let Some(j) = body.find("]:") {
                    self.indent(
                        start,
                        off + j + 2 + usize::from(body.as_bytes().get(j + 2) == Some(&b' ')),
                    )
                }
            }
            _ => {}
        }
    }
    fn tokens(&self, n: V, a: usize, b: usize) -> Vec<V> {
        static INLINE: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"!?\[\[[^\n]*?\]\]|==[^\n]+?==|%%[^\n]*?%%|\^\[[^\]\n]+\]|#[^\s\x{2000}-\x{206F}\x{2E00}-\x{2E7F}'!\x22#$%&()*+,.:;<=>?@^\x60{|}~\[\]\\]+| *\r?\n[ \t]*").unwrap()
        });
        let value = s(&n, "value");
        let raw = self.slice(a, b);
        let mut out = vec![];
        let (mut vi, mut ri) = (0, 0);
        for m in INLINE.find_iter(value) {
            let token = m.as_str();
            if let Some(tag) = token.strip_prefix('#')
                && (tag.bytes().all(|c| c.is_ascii_digit())
                    || value[..m.start()]
                        .chars()
                        .next_back()
                        .is_some_and(|c| !c.is_whitespace()))
            {
                continue;
            }
            let mut start = ri
                + raw[ri..]
                    .find(token)
                    .unwrap_or_else(|| (m.start() - vi).min(raw.len() - ri));
            let mut end = (start + token.len()).min(raw.len());
            if token.contains('\n')
                && let Some(i) = raw[ri..].find('\n')
            {
                start = raw[..ri + i].trim_end_matches([' ', '\r']).len().max(ri);
                end = ri + i + 1;
                let l = self.line(a + end);
                let indent = self.indents[(l + 1).to_string()]
                    .as_u64()
                    .unwrap_or_default() as usize;
                end = (end + indent).min(raw.len());
                while matches!(raw.as_bytes().get(end), Some(b' ' | b'\t')) {
                    end += 1
                }
            }
            if start > 0 && raw.as_bytes().get(start - 1) == Some(&b'\\') && !token.contains('\n') {
                continue;
            }
            if !raw.is_char_boundary(end) {
                continue;
            }
            if m.start() > vi {
                out.push(self.text(a + ri, a + start, &value[vi..m.start()]))
            }
            let mut node = if token.contains('\n') {
                json!({"type":"break"})
            } else if let Some(tag) = token.strip_prefix('#') {
                json!({"type":"tag","value":tag})
            } else if token.starts_with("==") || token.starts_with("%%") || token.starts_with("^[")
            {
                let comment = token.starts_with("%%");
                let foot = token.starts_with("^[");
                let x = if foot { 1 } else { 2 };
                let v = &token[2..token.len() - x];
                let mut t = json!({"type":if foot{"footnote"}else if comment{"comment"}else{"highlight"},"children":[self.text(a+start+2,a+end-x,v)]});
                if comment {
                    t["value"] = json!(v);
                    t["data"] = json!({"hName":"obsidian-comment","hChildren":[]})
                }
                t
            } else {
                wiki(token)
            };
            node["position"] = self.pos(a + start, a + end);
            out.push(node);
            vi = m.end();
            ri = end;
        }
        if vi == 0 {
            return vec![n];
        }
        if vi < value.len() {
            out.push(self.text(a + ri, b, &value[vi..]))
        }
        out
    }
    fn callout(&mut self, n: &mut V, a: usize) {
        static MARK: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"^([ \t]*> ?)(\[!([^\]\n]+)\]([-+]?))([ \t]|$)").unwrap());
        let end = self.eol(a);
        let Some(m) = MARK.captures(self.slice(a, end)) else {
            return;
        };
        let marker = a + m[1].len();
        let start = a + m[0].len();
        self.indent(self.line(a), start - self.lines[self.line(a)]);
        let (kind, metadata) = m[3]
            .split_once('|')
            .map_or((&m[3], None), |(k, x)| (k, Some(x)));
        n["type"] = json!("callout");
        n["calloutType"] = json!(kind.trim());
        if let Some(extra) = metadata {
            n["calloutMetadata"] = json!(extra.trim())
        }
        n["collapsed"] = match &m[4] {
            "-" => json!(true),
            "+" => json!(false),
            _ => V::Null,
        };
        n["data"] = json!({"marker":self.pos(marker,marker+m[2].len()),"lineEnd":self.point(end)});
        let mut title = vec![];
        let mut body = vec![];
        for (i, mut c) in kids(n).iter().cloned().enumerate() {
            if i == 0 && typ(&c) == "paragraph" {
                let mut rest = vec![];
                for mut t in kids(&c).iter().cloned() {
                    if offset(&t, "start") >= self.units[end] {
                        if rest.is_empty() && typ(&t) == "break" {
                            continue;
                        }
                        rest.push(t);
                        continue;
                    }
                    if typ(&t) == "break" || offset(&t, "end") <= self.units[start] {
                        continue;
                    }
                    if offset(&t, "start") < self.units[start] {
                        t["value"] =
                            json!(s(&t, "value").get(start - marker..).unwrap_or_default());
                        t["position"]["start"] = self.point(start)
                    }
                    title.push(t)
                }
                if let Some(last) = title.last() {
                    let from = self.byte(last, "end");
                    if from < end && self.slice(from, end).trim().is_empty() {
                        if let Some(t) = title.last_mut().filter(|x| typ(x) == "text") {
                            t["value"] =
                                json!(format!("{}{}", s(t, "value"), self.slice(from, end)));
                            t["position"]["end"] = self.point(end)
                        } else {
                            title.push(self.text(from, end, self.slice(from, end)))
                        }
                    }
                }
                if rest.is_empty() {
                    continue;
                }
                c["position"]["start"] = rest[0]["position"]["start"].clone();
                c["children"] = V::Array(rest)
            }
            body.push(c)
        }
        fn collect(n: &V) -> String {
            if let Some(v) = n["value"].as_str() {
                v.into()
            } else {
                kids(n).iter().map(collect).collect()
            }
        }
        n["title"] = json!(title.iter().map(collect).collect::<String>().trim());
        if !title.is_empty() {
            body.insert(
                0,
                json!({"type":"calloutTitle","children":title,"position":self.pos(start,end)}),
            )
        }
        n["children"] = V::Array(body)
    }
    // Remark 8 scans left to right, trying strong before emphasis. A marker
    // inside a word can open emphasis, but '_' cannot close before an ASCII word.
    fn attention_end(v: &str, width: usize) -> Option<usize> {
        let marker = v.as_bytes()[0];
        let mut i = width;
        while i < v.len() {
            if v.as_bytes()[i] == b'\\' {
                i += 2;
                continue;
            }
            if v.as_bytes()[i] != marker {
                i += 1;
                continue;
            }
            if width == 2 {
                if v.as_bytes().get(i + 1) == Some(&marker)
                    && v.as_bytes().get(i + 2) != Some(&marker)
                {
                    return (!v[width..i].trim().is_empty()).then_some(i + 2);
                }
            } else if v.as_bytes().get(i + 1) == Some(&marker) {
                i += 2;
                continue;
            } else {
                if v[width..i].trim().is_empty() || v.as_bytes()[i - 1] == marker {
                    return None;
                }
                if marker != b'_'
                    || !v
                        .as_bytes()
                        .get(i + 1)
                        .is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'_')
                {
                    return Some(i + 1);
                }
            }
            i += 1
        }
        None
    }
    fn attention(&self, a: usize, b: usize, depth: usize) -> Vec<V> {
        let raw = self.slice(a, b);
        let mut out = vec![];
        let mut cursor = 0;
        for (i, _) in raw.match_indices(['*', '_']) {
            if i < cursor || depth >= 64 {
                continue;
            }
            let tail = &raw[i..];
            let strong = tail.starts_with("**") || tail.starts_with("__");
            let hit = strong
                .then(|| Self::attention_end(tail, 2))
                .flatten()
                .map(|end| (2, end))
                .or_else(|| Self::attention_end(tail, 1).map(|end| (1, end)));
            if let Some((width, end)) = hit {
                if i > cursor {
                    out.push(self.text(a + cursor, a + i, &raw[cursor..i]))
                }
                let lo = a + i + width;
                let hi = a + i + end - width;
                let children = if self.slice(lo, hi).starts_with('#') {
                    self.tokens(self.text(lo, hi, self.slice(lo, hi)), lo, hi)
                } else {
                    self.attention(lo, hi, depth + 1)
                };
                out.push(json!({"type":if width==1{"emphasis"}else{"strong"},"position":self.pos(a+i,a+i+end),"children":children}));
                cursor = i + end
            }
        }
        if cursor < raw.len() {
            out.push(self.text(a + cursor, b, &raw[cursor..]))
        }
        out
    }
    fn inline_runs(&self, children: Vec<V>) -> Vec<V> {
        let mut out = vec![];
        let mut i = 0;
        while i < children.len() {
            fn eligible(n: &V) -> bool {
                matches!(typ(n), "text" | "strong" | "emphasis") && kids(n).iter().all(eligible)
            }
            if !eligible(&children[i]) {
                out.push(children[i].clone());
                i += 1;
                continue;
            }
            let start = i;
            while i < children.len() && eligible(&children[i]) {
                i += 1
            }
            let a = self
                .units
                .partition_point(|x| *x < offset(&children[start], "start"));
            let b = self
                .units
                .partition_point(|x| *x < offset(&children[i - 1], "end"));
            let v = self.slice(a, b);
            if v.contains(['*', '_'])
                && !v.contains(['\n', '\\', '`', '<'])
                && (!v.contains('&') || !v.contains(';'))
                && v.len() <= 8192
            {
                out.extend(self.attention(a, b, 0))
            } else {
                out.extend_from_slice(&children[start..i])
            }
        }
        out
    }
    fn merge_split_wikilinks(&self, mut children: Vec<V>) -> Vec<V> {
        if !children
            .iter()
            .any(|c| typ(c) == "text" && s(c, "value").contains("[["))
        {
            return children;
        }
        let mut out = Vec::with_capacity(children.len());
        let mut i = 0;
        while i < children.len() {
            if typ(&children[i]) == "text" {
                let a_i = self.byte(&children[i], "start");
                let b_i = self.byte(&children[i], "end");
                let raw_i = if a_i <= b_i && b_i <= self.src.len() {
                    self.slice(a_i, b_i)
                } else {
                    ""
                };
                if let Some(pos) = raw_i.rfind("[[")
                    && !raw_i[pos + 2..].contains("]]")
                {
                    let open_rel = if pos > 0 && raw_i.as_bytes()[pos - 1] == b'!' {
                        pos - 1
                    } else {
                        pos
                    };
                    let escaped = if open_rel > 0 {
                        raw_i.as_bytes()[open_rel - 1] == b'\\'
                    } else {
                        a_i > 0 && self.src.as_bytes()[a_i - 1] == b'\\'
                    };
                    if !escaped && !raw_i[open_rel..].contains('\n') {
                        let span_start = a_i + open_rel;
                        let mut matched = None;
                        for (k, node_k) in children.iter().enumerate().skip(i + 1) {
                            if typ(node_k) == "break" {
                                break;
                            }
                            let a_k = self.byte(node_k, "start");
                            let b_k = self.byte(node_k, "end");
                            if a_k > b_k || b_k > self.src.len() {
                                break;
                            }
                            let raw_k = self.slice(a_k, b_k);
                            if raw_k.contains('\n') {
                                break;
                            }
                            if typ(node_k) == "text"
                                && let Some(close_rel) = raw_k.find("]]")
                            {
                                let span_end = a_k + close_rel + 2;
                                let full_raw = self.slice(span_start, span_end);
                                let inner_off = if full_raw.starts_with("![[") { 3 } else { 2 };
                                let inner = &full_raw[inner_off..full_raw.len() - 2];
                                if !full_raw.contains('\n')
                                    && !inner.is_empty()
                                    && !inner.contains("[[")
                                {
                                    matched = Some((k, span_end, b_k, open_rel, full_raw));
                                }
                                break;
                            }
                        }
                        if let Some((k, span_end, b_k, open_rel, full_raw)) = matched {
                            if open_rel > 0 {
                                out.push(self.text(a_i, span_start, &raw_i[..open_rel]));
                            }
                            let mut wn = wiki(full_raw);
                            wn["position"] = self.pos(span_start, span_end);
                            out.push(wn);
                            if span_end < b_k {
                                let tail = self.slice(span_end, b_k);
                                children[k] = self.text(span_end, b_k, tail);
                                i = k;
                            } else {
                                i = k + 1;
                            }
                            continue;
                        }
                    }
                }
            }
            out.push(children[i].clone());
            i += 1;
        }
        out
    }
    fn byte(&self, n: &V, side: &str) -> usize {
        self.units.partition_point(|x| *x < offset(n, side))
    }
    fn restore_soft_line_endings(&self, node: &mut V) {
        if typ(node) == "break" {
            let start = self.byte(node, "start");
            let end = self.byte(node, "end").min(self.eol(start));
            let marker = self.slice(start, end);
            if !marker.ends_with("  ") && !marker.ends_with('\\') {
                node["type"] = json!("text");
                node["value"] = json!("\n");
            }
        }
        if let Some(children) = node.get_mut("children").and_then(V::as_array_mut) {
            for child in children {
                self.restore_soft_line_endings(child);
            }
        }
    }
    fn comment_block(&self, start: usize, end: usize) -> V {
        let inner = self.slice(start + 2, end);
        let mut children = vec![];
        let mut i = 0;
        while i < inner.len() {
            let rest = &inner[i..];
            if rest.starts_with('`') {
                let width = rest.bytes().take_while(|b| *b == b'`').count();
                if let Some(stop) = rest[width..].find(&rest[..width]) {
                    let size = width * 2 + stop;
                    children.push(json!({"type":"inlineCode","value":rest[width..width+stop].trim(),"position":self.pos(start+2+i,start+2+i+size)}));
                    i += size;
                    continue;
                }
            }
            let len = rest
                .char_indices()
                .skip(1)
                .find(|(_, c)| *c == '`')
                .map_or(rest.len(), |(j, _)| j);
            let a = start + 2 + i;
            children.extend(self.tokens(self.text(a, a + len, &rest[..len]), a, a + len));
            i += len;
        }
        json!({"type":"comment","value":inner,"children":children,"data":{"hName":"obsidian-comment","hChildren":[]},"position":self.pos(start,(end+2).min(self.src.len()))})
    }
    fn revise_item(&mut self, c: &mut [V], a: usize) {
        let Some(p) = c.first_mut().filter(|p| typ(p) == "paragraph") else {
            return;
        };
        let start = self.byte(p, "start");
        let end = self.byte(p, "end");
        let raw = self.slice(start, end);
        // A checkbox may itself be followed by a list marker.
        if start > a && self.slice(a, start).contains('[') && raw.starts_with("- ") {
            let body = start + 2;
            let mut inner = kids(p).to_vec();
            if let Some(first) = inner.first_mut().filter(|x| typ(x) == "text") {
                let rest = s(first, "value").strip_prefix("- ").unwrap_or_default();
                first["value"] = json!(rest);
                first["position"]["start"] = self.point(body);
                if s(first, "value").is_empty() {
                    inner.remove(0);
                }
            }
            self.indent(self.line(a), body - self.lines[self.line(a)]);
            let pos = self.pos(start, end);
            *p = json!({"type":"list","ordered":false,"start":null,"spread":false,"position":pos,"children":[{"type":"listItem","position":pos,"checked":null,"spread":false,"children":[{"type":"paragraph","position":self.pos(body,end),"children":inner}]}]})
        }
    }
    fn continue_list(&mut self, blocks: &mut [V], block: &mut V) -> bool {
        let begin = self.byte(block, "start");
        let Some(prev) = blocks.last_mut().filter(|p| typ(p) == "list") else {
            return false;
        };
        let last = self.byte(prev, "end");
        let Some(item) = prev["children"].as_array_mut().and_then(|a| a.last_mut()) else {
            return false;
        };
        let marker = self.slice(self.byte(item, "start"), last);
        if typ(block) == "paragraph"
            && kids(item).is_empty()
            && marker.trim() == "-"
            && self.slice(last, begin) == "\n"
        {
            let end = self.byte(block, "end");
            self.indent(self.line(begin), 0);
            item["children"] = json!([block]);
            item["position"]["end"] = self.point(end);
            prev["position"]["end"] = self.point(end);
            return true;
        }
        if typ(block) == "list"
            && marker.starts_with("-\n")
            && self.slice(last, begin) == "\n\n"
            && prev["ordered"] == false
            && block["ordered"] == false
        {
            let line = self.line(last) + 1;
            self.indent(line, 0);
            if let Some(items) = prev["children"].as_array_mut() {
                if let Some(t) = items.last_mut() {
                    t["position"]["end"] = self.point(last + 1)
                }
                items.extend_from_slice(kids(block));
            }
            prev["spread"] = json!(true);
            prev["position"]["end"] = block["position"]["end"].clone();
            return true;
        }
        false
    }
    fn split_indented_code(&mut self, block: &mut V) -> Option<V> {
        let a = self.byte(block, "start");
        let b = self.byte(block, "end");
        if typ(block) != "list"
            || block["ordered"] != true
            || !self.slice(a, b).starts_with(' ')
            || kids(block).len() != 1
        {
            return None;
        }
        let from = self.eol(a) + 1;
        if from >= b || !self.slice(from, b).lines().all(|row| row.starts_with('\t')) {
            return None;
        }
        let lines = self
            .slice(from, b)
            .split('\n')
            .map(|s| s.trim_start_matches('\t'))
            .collect::<Vec<_>>()
            .join("\n");
        for i in self.line(from)..=self.line(b) {
            if let Some(m) = self.indents.as_object_mut() {
                m.remove(&(i + 1).to_string());
            }
        }
        let end = from - 1;
        for key in [0, 1, 2] {
            let n = match key {
                0 => &mut *block,
                1 => &mut block["children"][0],
                _ => &mut block["children"][0]["children"][0],
            };
            n["position"]["end"] = self.point(end)
        }
        if let Some(c) = block["children"][0]["children"][0]["children"].as_array_mut()
            && let Some(i) = c.iter().position(|x| typ(x) == "break")
        {
            c.truncate(i)
        }
        Some(
            json!({"type":"code","position":self.pos(from,b),"lang":null,"meta":null,"value":lines}),
        )
    }
    fn finish_blocks(&mut self, input: Vec<V>) -> Vec<V> {
        let mut blocks: Vec<V> = vec![];
        let mut consumed = 0;
        for mut block in input {
            let a = self.byte(&block, "start");
            if a < consumed {
                continue;
            }
            let line = self.slice(a, self.eol(a));
            if typ(&block) == "paragraph" && line.starts_with("%%") && !line[2..].contains('%') {
                let end = self.src[a + 2..]
                    .find("%%")
                    .map_or(self.src.len(), |x| a + 2 + x);
                blocks.push(self.comment_block(a, end));
                consumed = end + 2;
                continue;
            }

            if typ(&block) == "list"
                && block["ordered"] == true
                && block["start"] != 1
                && kids(&block).len() == 1
                && let Some(p) = blocks.last_mut().filter(|t| typ(t) == "paragraph")
            {
                let prior = self.byte(p, "end");
                let end = self.byte(&block, "end");
                if self.slice(prior, a) == "\n" && self.line(a) == self.line(end) {
                    let line = self.text(a, end, self.slice(a, end));
                    if let Some(nodes) = p["children"].as_array_mut() {
                        nodes.push(json!({"type":"break","position":self.pos(prior,a)}));
                        nodes.push(line);
                    }
                    p["position"]["end"] = self.point(end);
                    let key = (self.line(a) + 1).to_string();
                    if let Some(o) = self.indents.as_object_mut() {
                        o.remove(&key);
                    }
                    continue;
                }
            }
            if self.continue_list(&mut blocks, &mut block) {
                continue;
            }
            if let Some(code) = self.split_indented_code(&mut block) {
                blocks.push(block);
                blocks.push(code);
                continue;
            }
            if typ(&block) == "table" {
                let piped = line.starts_with('|');
                let mut tail = vec![];
                if let Some(rows) = block["children"].as_array_mut()
                    && let Some(i) = rows.iter().position(|row| {
                        let begin = self.byte(row, "start");
                        let v = self.slice(begin, self.eol(begin));
                        v.starts_with('|') != piped
                            || !v
                                .get(usize::from(piped)..)
                                .unwrap_or_default()
                                .contains('|')
                    })
                    && i > 0
                {
                    tail = rows.split_off(i);
                    block["position"]["end"] = rows[i - 1]["position"]["end"].clone()
                }
                blocks.push(block);
                for row in tail {
                    let children = kids(&row)
                        .iter()
                        .flat_map(kids)
                        .cloned()
                        .collect::<Vec<_>>();
                    blocks.push(
                        json!({"type":"paragraph","children":children,"position":row["position"]}),
                    )
                }
                continue;
            }
            blocks.push(block)
        }
        blocks
    }
    fn cell_wrappers(&self, c: &mut Vec<V>) {
        for (delimiter, kind) in [("**", "strong"), ("==", "highlight")] {
            let mut i = 0;
            while i < c.len() {
                let value = s(&c[i], "value");
                if typ(&c[i]) != "text" || !value.contains(delimiter) {
                    i += 1;
                    continue;
                }
                let Some(j) = (i + 1..c.len())
                    .find(|&j| typ(&c[j]) == "text" && s(&c[j], "value").contains(delimiter))
                else {
                    break;
                };
                let from = self.byte(&c[i], "start");
                let to = self.byte(&c[j], "end");
                let start = from + value.find(delimiter).unwrap_or_default();
                let mut end = self.byte(&c[j], "start")
                    + s(&c[j], "value").find(delimiter).unwrap_or_default();
                if kind == "highlight"
                    && self.slice(end, end + 3) == "==="
                    && self.slice(start, start + 3) == "==="
                {
                    end += 1
                }
                if kind == "highlight"
                    && (self.slice(start + 2, end).starts_with(char::is_whitespace)
                        || self.slice(start + 2, end).ends_with(char::is_whitespace))
                {
                    i += 1;
                    continue;
                }
                let mut inner = vec![];
                let mut replacement = vec![];
                if from < start {
                    replacement.push(self.text(from, start, self.slice(from, start)))
                }
                let head = self.byte(&c[i], "end");
                let tail = self.byte(&c[j], "start");
                if head > start + 2 {
                    inner.push(self.text(start + 2, head, self.slice(start + 2, head)))
                }
                inner.extend_from_slice(&c[i + 1..j]);
                if end > tail {
                    inner.push(self.text(tail, end, self.slice(tail, end)))
                }
                replacement
                    .push(json!({"type":kind,"children":inner,"position":self.pos(start,end+2)}));
                if to > end + 2 {
                    replacement.push(self.text(end + 2, to, self.slice(end + 2, to)))
                }
                c.splice(i..=j, replacement);
                i += 1
            }
        }
    }
    fn split_lines(&self, nodes: Vec<V>) -> Vec<V> {
        let mut out = vec![];
        for mut node in nodes {
            let a = self.byte(&node, "start");
            let b = self.byte(&node, "end");
            if typ(&node) == "text" && s(&node, "value").contains('\n') {
                out.extend(self.tokens(node, a, b))
            } else {
                if let Some(c) = node.get_mut("children").and_then(V::as_array_mut) {
                    *c = self.split_lines(std::mem::take(c))
                }
                out.push(node)
            }
        }
        out
    }
    fn strip_break(&self, n: &mut V) {
        if let Some(t) = n["children"]
            .as_array_mut()
            .and_then(|cs| cs.last_mut())
            .filter(|t| typ(t) == "text")
        {
            let old = s(t, "value");
            let trimmed = old.trim_end_matches(' ');
            let width = old.len() - trimmed.len();
            if width > 0 {
                t["value"] = json!(trimmed);
                t["position"]["end"] = self.point(self.byte(t, "end").saturating_sub(width))
            }
        }
    }
    fn node(&mut self, mut n: V, parent: &str) -> Vec<V> {
        let kind = typ(&n).to_owned();
        let (mut a, mut b) = (offset(&n, "start"), offset(&n, "end"));
        let line = self.line(a);
        let base = self.lines[line];
        let indent = self.indents[(line + 1).to_string()]
            .as_u64()
            .unwrap_or_default() as usize;
        if matches!(kind.as_str(), "list" | "listItem" | "paragraph" | "code") {
            let head = self.slice(base + indent, a);
            if head.bytes().all(|x| matches!(x, b' ' | b'\t'))
                && self
                    .slice(a.min(base + indent), a.max(base + indent))
                    .trim()
                    .is_empty()
            {
                a = base + indent
            }
        }
        if matches!(kind.as_str(), "list" | "listItem" | "footnoteDefinition") {
            while self.line(b) > line && self.lines[self.line(b)] == b {
                b = self.lines[self.line(b)].saturating_sub(1);
                if self.src.as_bytes().get(b.saturating_sub(1)) == Some(&b'\r') {
                    b -= 1
                }
            }
        }
        if matches!(kind.as_str(), "list" | "listItem") {
            let next = self.line(b) + 1;
            if next < self.lines.len() {
                let from = self.lines[next];
                let row = self.slice(from, self.eol(from));
                let marker = self.slice(a, self.eol(a));
                let min = if marker
                    .trim_start()
                    .starts_with(|c: char| c.is_ascii_digit())
                {
                    3
                } else {
                    2
                };
                if row.trim().is_empty()
                    && (a == base && row.contains('\t')
                        || row.len()
                            >= a - base
                                + min
                                + self
                                    .slice(a, self.eol(a))
                                    .bytes()
                                    .take_while(|b| *b == b' ')
                                    .count())
                {
                    b = from + row.len()
                }
            }
        }
        if matches!(kind.as_str(), "list" | "listItem") {
            let min = if self
                .slice(a, self.eol(a))
                .trim_start()
                .starts_with(|c: char| c.is_ascii_digit())
            {
                3
            } else {
                2
            };
            while self.line(b) > line {
                let from = self.lines[self.line(b)];
                let row = self.slice(from, b);
                if !row.trim().is_empty()
                    || a == base && row.contains('\t')
                    || row.len()
                        >= a - base
                            + min
                            + self
                                .slice(a, self.eol(a))
                                .bytes()
                                .take_while(|b| *b == b' ')
                                .count()
                {
                    break;
                }
                b = from.saturating_sub(1);
            }
        }
        if kind == "text"
            && a > 0
            && self.src.as_bytes()[a - 1] == b'\\'
            && self
                .src
                .as_bytes()
                .get(a)
                .is_some_and(u8::is_ascii_punctuation)
        {
            a -= 1
        }
        if kind == "text"
            && parent == "paragraph"
            && self.src.as_bytes().get(a) == Some(&b'\t')
            && s(&n, "value").starts_with('\t')
        {
            let trimmed = s(&n, "value").trim_start_matches(['\t', ' ']);
            a += s(&n, "value").len() - trimmed.len();
            n["value"] = json!(trimmed);
        }
        if kind == "inlineMath" && self.src.as_bytes().get(b).is_some_and(u8::is_ascii_digit) {
            return vec![self.text(a, b, self.slice(a, b))];
        }
        let raw = self.slice(a, b);
        self.containers(&n, a, b);
        if kind == "html" && !matches!(parent, "root" | "blockquote" | "listItem") {
            if raw.get(..3).is_some_and(|x| x.eq_ignore_ascii_case("<a ")) {
                self.in_anchor = true
            }
            if raw.get(..4).is_some_and(|x| x.eq_ignore_ascii_case("</a>")) {
                self.in_anchor = false
            }
        }
        if kind == "link" {
            let bare = !raw.starts_with(['[', '<']);
            let domain = raw
                .split_once("://")
                .map(|(_, x)| x)
                .unwrap_or(raw)
                .split('/')
                .next()
                .unwrap_or_default();
            if self.in_anchor || bare && !domain.contains('.') && !raw.contains('@') {
                return vec![self.text(a, b, raw)];
            }
        }
        match kind.as_str() {
            "root" => {
                a = 0;
                b = self.src.len()
            }
            "list" => {
                n["spread"] = json!(kids(&n).windows(2).any(|w| {
                    let x = offset(&w[0], "end");
                    let y = offset(&w[1], "start");
                    let last = offset(kids(&w[0]).last().unwrap_or(&w[0]), "end").min(x);
                    self.slice(offset(&w[0], "start"), y)
                        .trim_end_matches([' ', '\t'])
                        .ends_with("\n\n")
                        || self.line(y) > self.line(last) + 1
                            && self.slice(last, y).contains("\n\n")
                }));
                if n.get("start").is_none() {
                    n["start"] = V::Null
                }
            }
            "listItem" => {
                n["spread"] = json!((line + 1..self.line(b)).any(|l| {
                    let row = self.slice(self.lines[l], self.eol(self.lines[l]));
                    let removed = self.indents[(l + 1).to_string()]
                        .as_u64()
                        .unwrap_or_default() as usize;
                    row.len() <= removed
                        && row.trim().is_empty()
                        && !self.slice(self.lines[l + 1], b).trim().is_empty()
                }));
                if n.get("checked").is_none() {
                    n["checked"] = V::Null
                }
                if n["checked"].is_null()
                    && let Some(first) = kids(&n).first().filter(|x| typ(x) == "paragraph")
                {
                    let begin = offset(first, "start");
                    let content = self.slice(begin, b);
                    if content.starts_with('[') && content.as_bytes().get(2..4) == Some(b"] ") {
                        let checkbox = content.chars().nth(1).unwrap_or(' ');
                        if let Some(child) = n["children"][0]["children"]
                            .as_array_mut()
                            .and_then(|v| v.first_mut())
                            .filter(|c| typ(c) == "text" && s(c, "value").len() >= 4)
                        {
                            child["value"] = json!(s(child, "value").get(4..).unwrap_or_default());
                            child["position"]["start"]["offset"] = json!(begin + 4);
                            n["children"][0]["position"]["start"]["offset"] = json!(begin + 4);
                            n["checked"] = json!(checkbox != ' ');
                        }
                    }
                }
                if n["checked"].is_boolean() {
                    let ch = raw
                        .split_once('[')
                        .and_then(|(_, s)| s.chars().next())
                        .unwrap_or(' ');
                    n["data"] = json!({"taskChar":ch,"hProperties":{"dataTaskChar":ch}});
                }
            }
            "inlineCode" => {
                let inner = raw.trim_matches('`');
                if inner.starts_with([' ', '\n'])
                    && inner.ends_with([' ', '\n'])
                    && !inner.trim_matches([' ', '\n']).is_empty()
                    && inner.contains('\n')
                {
                    n["value"] = json!(&inner[1..inner.len() - 1])
                }
            }
            "code" => {
                if parent == "listItem" && raw.starts_with("    ") {
                    let value = raw
                        .split('\n')
                        .enumerate()
                        .map(|(i, row)| {
                            let strip = if i == 0 {
                                4
                            } else {
                                4 + self.indents[(line + i + 1).to_string()]
                                    .as_u64()
                                    .unwrap_or_default()
                                    as usize
                            };
                            row.get(strip..).unwrap_or_default()
                        })
                        .collect::<Vec<_>>()
                        .join("\n");
                    n["value"] = json!(value.trim_end_matches('\n'))
                }
                for k in ["lang", "meta"] {
                    if n.get(k).is_none() {
                        n[k] = V::Null
                    }
                }
            }
            "link" | "image" => {
                if kind == "image" && n["alt"] == "" {
                    n["alt"] = V::Null
                }
                if kind == "link" && kids(&n).iter().any(|x| typ(x) == "link") {
                    let flat: Vec<_> = kids(&n)
                        .iter()
                        .flat_map(|x| {
                            if typ(x) == "link" {
                                kids(x)
                            } else {
                                std::slice::from_ref(x)
                            }
                        })
                        .cloned()
                        .collect();
                    n["children"] = V::Array(flat)
                }
                if n.get("title").is_none() {
                    n["title"] = V::Null
                }
            }
            "inlineMath" | "math" => {
                let child = json!({"type":"text","value":n["value"]});
                if kind == "math" {
                    n["meta"] = V::Null;
                    n["data"] = json!({"hName":"pre","hChildren":[{"type":"element","tagName":"code","properties":{"className":["language-math","math-display"]},"children":[child]}]})
                } else {
                    n["data"] = json!({"hName":"code","hProperties":{"className":["language-math","math-inline"]},"hChildren":[child]})
                }
            }
            "tableCell" => {
                if let Some(c) = kids(&n).first() {
                    a = offset(c, "start");
                    if a > 0 && self.src.as_bytes()[a - 1] == b'\\' {
                        a -= 1
                    }
                    b = offset(&n["children"][kids(&n).len() - 1], "end");
                    let tail = self.slice(b, self.eol(b));
                    let extra = tail.len() - tail.trim_start_matches([' ', '\t']).len();
                    if extra > 1 {
                        b += extra - usize::from(tail.as_bytes().get(extra) == Some(&b'|'))
                    }
                } else {
                    b -= usize::from(raw.len() > 1 && raw.ends_with('|'));
                    a = b;
                }
            }
            _ => {}
        }
        if kind == "paragraph" {
            let e = self.eol(b);
            if self.slice(b, e).trim().is_empty() {
                if let Some(last) = n
                    .get_mut("children")
                    .and_then(V::as_array_mut)
                    .and_then(|c| c.last_mut())
                    .filter(|t| {
                        typ(t) == "text" && self.slice(offset(t, "end"), e).trim().is_empty()
                    })
                {
                    let tail = self.slice(offset(last, "end"), e);
                    last["value"] = json!(format!("{}{}", s(last, "value"), tail));
                    last["position"]["end"]["offset"] = json!(e);
                }
                b = e;
            }
        }
        n["position"] = self.pos(a, b);
        if kind == "text" && parent == "tableCell" && a > 0 && self.src.as_bytes()[a - 1] == b'\\' {
            n["position"]["start"] = self.point(a - 1);
        }
        if kind == "text" && (parent != "link" || raw.contains('\n')) {
            return self.tokens(n, a, b);
        }
        if let Some(children) = n.get_mut("children").and_then(V::as_array_mut) {
            let mut c = vec![];
            for child in std::mem::take(children) {
                c.extend(self.node(child, &kind))
            }
            for i in 1..c.len() {
                if typ(&c[i - 1]) == "break" {
                    c[i - 1]["position"]["start"] = if i > 1 {
                        c[i - 2]["position"]["end"].clone()
                    } else {
                        c[i - 1]["position"]["start"].clone()
                    };
                    c[i - 1]["position"]["end"] = c[i]["position"]["start"].clone()
                }
            }

            if matches!(
                kind.as_str(),
                "paragraph" | "heading" | "emphasis" | "strong"
            ) {
                for i in 1..c.len() {
                    let addr = s(&c[i - 1], "url");
                    let domain = addr.split_once("://").map(|(_, v)| v);
                    let suffix = s(&c[i], "value");
                    let end = self.byte(&c[i - 1], "end");
                    if typ(&c[i - 1]) == "link"
                        && typ(&c[i]) == "text"
                        && domain.is_some_and(|v| !v.contains('/'))
                        && suffix.starts_with('.')
                        && suffix[1..].starts_with(char::is_whitespace)
                        && !self
                            .slice(self.byte(&c[i - 1], "start"), end)
                            .starts_with(['[', '<'])
                    {
                        let new_url = format!("{addr}.");
                        let new_text = suffix[1..].to_owned();
                        c[i - 1]["url"] = json!(new_url);
                        c[i - 1]["position"]["end"] = self.point(end + 1);
                        let label = &mut c[i - 1]["children"][0];
                        label["value"] = json!(format!("{}.", s(label, "value")));
                        label["position"]["end"] = self.point(end + 1);
                        c[i]["value"] = json!(new_text);
                        c[i]["position"]["start"] = self.point(end + 1);
                    }
                }
            }
            if kind == "list" && parent == "listItem" {
                let mut j = 1;
                while j < c.len() {
                    let start = self.byte(&c[j], "start");
                    let prefix = self.slice(self.lines[self.line(start)], start);
                    let raw = self.slice(start, self.eol(start));
                    let nested = kids(&c[j - 1]).last().filter(|x| typ(x) == "list");
                    if let Some(list) = nested
                        && prefix.starts_with("  ")
                        && raw.starts_with("  ")
                        && self
                            .slice(
                                self.lines[self.line(self.byte(list, "start"))],
                                self.byte(list, "start"),
                            )
                            .contains('\t')
                    {
                        let shift = raw.len() - raw.trim_start_matches(' ').len();
                        let mut item = c.remove(j);
                        item["position"]["start"] = self.point(start + shift);
                        let end = item["position"]["end"].clone();
                        c[j - 1]["position"]["end"] = end.clone();
                        if let Some(child) = c[j - 1]["children"]
                            .as_array_mut()
                            .and_then(|v| v.last_mut())
                        {
                            child["position"]["end"] = end;
                            if let Some(items) = child["children"].as_array_mut() {
                                items.push(item)
                            }
                        }
                    } else {
                        j += 1
                    }
                }
            }
            if kind == "list" {
                for i in 1..c.len() {
                    let l = c[i]["position"]["start"]["line"]
                        .as_u64()
                        .unwrap_or_default() as usize;
                    let prev = c[i - 1]["position"]["end"]["line"]
                        .as_u64()
                        .unwrap_or_default() as usize;
                    if l >= prev + 2
                        && self.lines[prev] < self.src.len()
                        && self
                            .slice(self.lines[prev], self.eol(self.lines[prev]))
                            .trim()
                            .is_empty()
                    {
                        self.indent(prev, self.eol(self.lines[prev]) - self.lines[prev]);
                        c[i - 1]["position"]["end"] = self.point(self.eol(self.lines[prev]));
                    }
                }
            }

            if kind == "listItem" {
                self.revise_item(&mut c, a)
            }
            if kind == "listItem" {
                let mut revised = vec![];
                for mut row in c {
                    if typ(&row) == "paragraph" {
                        let r = self.byte(&row, "end");
                        let l = self.line(r);
                        let from = self.lines[l];
                        let text = self.slice(from, r);
                        let trimmed = text.trim_start();
                        let nested = text.starts_with("\t ") && trimmed.starts_with("- ");
                        let separator = !trimmed.is_empty() && trimmed.trim().is_empty()
                            || (!text.is_empty()
                                && text.trim().is_empty()
                                && text.contains(|x: char| !x.is_ascii()));
                        if self.byte(&row, "start") < from && (nested || separator) {
                            let idx = kids(&row).iter().rposition(|x| typ(x) == "break");
                            if let Some(index) = idx {
                                let mut part = row["children"]
                                    .as_array_mut()
                                    .map(|v| v.split_off(index))
                                    .unwrap_or_default();
                                let br = part.remove(0);
                                row["position"]["end"] = br["position"]["start"].clone();
                                if separator {
                                    let stop = from.saturating_sub(1);
                                    if let Some(last) = row["children"]
                                        .as_array_mut()
                                        .and_then(|v| v.last_mut())
                                        .filter(|t| typ(t) == "text")
                                    {
                                        let begin = self.byte(last, "start");
                                        *last = self.text(begin, stop, self.slice(begin, stop));
                                    }
                                    row["position"]["end"] = self.point(stop);
                                }
                                revised.push(row);
                                if nested {
                                    let content = trimmed[2..].trim_start();
                                    let check =
                                        content.starts_with("[x] ") || content.starts_with("[ ] ");
                                    let mut pos = r - content.len();
                                    let mut item = json!({"type":"listItem","spread":false,"checked":null,"position":self.pos(from+1,r)});
                                    if check {
                                        let ch = &content[1..2];
                                        item["checked"] = json!(ch != " ");
                                        item["data"] = json!({"taskChar":ch,"hProperties":{"dataTaskChar":ch}});
                                        pos += 4
                                    }
                                    self.indent(l, pos - from);
                                    item["children"] = json!([{"type":"paragraph","position":self.pos(pos,r),"children":self.tokens(self.text(pos,r,self.slice(pos,r)),pos,r)}]);
                                    revised.push(json!({"type":"list","ordered":false,"start":null,"spread":false,"position":self.pos(from+1,r),"children":[item]}))
                                } else {
                                    let skip = self.indents[(l + 1).to_string()]
                                        .as_u64()
                                        .unwrap_or_default()
                                        as usize;
                                    revised.push(json!({"type":"paragraph","position":self.pos(from+skip,r),"children":part}))
                                }
                                continue;
                            }
                        }
                    }
                    revised.push(row)
                }
                c = revised;
            }
            if kind == "listItem" {
                for row in &mut c {
                    if typ(row) != "paragraph" {
                        continue;
                    }
                    let r = self.byte(row, "end");
                    if self.line(r) > self.line(self.byte(row, "start"))
                        && self.slice(self.lines[self.line(r)], r).trim().is_empty()
                    {
                        Self::strip_break(self, row);
                    }
                }
            }
            if kind == "listItem"
                && let Some(last) = c.last_mut().filter(|x| typ(x) == "paragraph")
            {
                let l = last["position"]["end"]["line"].as_u64().unwrap_or_default() as usize;
                if self.line(b) == l && self.slice(self.lines[l], b).trim().is_empty() {
                    let strip = self.indents[(l + 1).to_string()]
                        .as_u64()
                        .unwrap_or_default() as usize;
                    if b > self.lines[l] + strip {
                        last["position"]["end"] = self.point(b);
                        if let Some(t) = last["children"]
                            .as_array_mut()
                            .and_then(|v| v.last_mut())
                            .filter(|t| typ(t) == "text")
                        {
                            let old = s(t, "value");
                            let v = old.trim_end_matches(' ');
                            let size = old.len() - v.len();
                            if size > 0 {
                                t["value"] = json!(v);
                                t["position"]["end"] =
                                    self.point(self.byte(t, "end").saturating_sub(size))
                            }
                        }
                    }
                }
            }

            if matches!(
                kind.as_str(),
                "paragraph" | "heading" | "tableCell" | "strong" | "emphasis" | "link"
            ) {
                let mut merged: Vec<V> = vec![];
                for child in c {
                    if typ(&child) == "text"
                        && let Some(last) = merged.last_mut().filter(|x| typ(x) == "text")
                    {
                        last["value"] =
                            json!(format!("{}{}", s(last, "value"), s(&child, "value")));
                        last["position"]["end"] = child["position"]["end"].clone();
                    } else {
                        merged.push(child)
                    }
                }
                c = merged;
                if kind != "link" {
                    c = self.merge_split_wikilinks(c);
                }
            }
            if kind == "paragraph"
                && let Some(last) = c.last()
            {
                let from = self.units.partition_point(|x| *x < offset(last, "end"));
                let tail = self.slice(from, b);
                if !tail.is_empty() && tail.bytes().all(|c| c == b' ' || c == b'\t') {
                    c.push(self.text(from, b, tail));
                }
            }
            if matches!(kind.as_str(), "paragraph" | "heading" | "tableCell") {
                c = self.inline_runs(c);
                if kind == "paragraph"
                    && raw.contains('\n')
                    && raw.contains("**")
                    && c.iter()
                        .all(|x| matches!(typ(x), "text" | "strong" | "break" | "emphasis"))
                    && !raw.contains(['\\', '&', '<'])
                    && raw.len() <= 4096
                {
                    let run = self.attention(a, b, 0);
                    if run.iter().any(|t| {
                        matches!(typ(t), "strong" | "emphasis")
                            && self
                                .slice(self.byte(t, "start"), self.byte(t, "end"))
                                .contains('\n')
                    }) {
                        c = self.split_lines(run);
                    }
                }
                if kind == "paragraph"
                    && raw.starts_with('<')
                    && raw.contains('\n')
                    && raw.contains("=\"")
                    && let Some(index) = raw.find(">\n</")
                {
                    let tag = &raw[..index + 1];
                    if !tag.contains("><") && tag.contains('\n') && tag.matches('<').count() == 1 {
                        let tail = &raw[index + 2..];
                        if tail.ends_with('>') {
                            c = vec![
                                json!({"type":"html","value":tag,"position":self.pos(a,a+index+1)}),
                                json!({"type":"break","position":self.pos(a+index+1,a+index+2)}),
                                json!({"type":"html","value":tail,"position":self.pos(a+index+2,b)}),
                            ]
                        }
                    }
                }
                if raw.ends_with("==")
                    && c.len() >= 2
                    && typ(&c[c.len() - 1]) == "link"
                    && s(&c[c.len() - 1], "url").ends_with("==")
                {
                    let z = c.len() - 1;
                    let from = self.byte(&c[z], "start");
                    if from >= 2 && self.slice(from - 2, from) == "==" && typ(&c[z - 1]) == "text" {
                        let start = self.byte(&c[z - 1], "start");
                        let url = self.slice(from, b - 2);
                        let link = json!({"type":"link","title":null,"url":url,"position":self.pos(from,b-2),"children":[self.text(from,b-2,url)]});
                        c.truncate(z - 1);
                        if from - 2 > start {
                            c.push(self.text(start, from - 2, self.slice(start, from - 2)))
                        }
                        c.push(json!({"type":"highlight","position":self.pos(from-2,b),"children":[link]}))
                    }
                }
            }

            if kind == "paragraph"
                && let Some(first) = c.first_mut().filter(|t| typ(t) == "text")
            {
                let raw_value = s(first, "value");
                let trimmed = raw_value.trim_start_matches([' ', '\t']);
                let width = raw_value.len() - trimmed.len();
                if width > 0 && !trimmed.is_empty() {
                    first["value"] = json!(trimmed);
                    first["position"]["start"] = self.point(self.byte(first, "start") + width)
                }
            }
            if kind == "paragraph"
                && let Some(first) = c.first()
            {
                let start = self.byte(first, "start");
                let pad = self.slice(a, start);
                if typ(first) != "text" && start > a && pad.trim().is_empty() {
                    c.insert(0, self.text(a, start, pad))
                }
            }
            if kind == "root" {
                c = self.finish_blocks(c)
            }
            if kind == "tableCell" || kind == "paragraph" {
                self.cell_wrappers(&mut c)
            }
            if kind == "listItem" {
                for p in &mut c {
                    if typ(p) == "paragraph"
                        && let Some(nodes) = p["children"].as_array_mut()
                    {
                        nodes.retain(|n| typ(n) != "text" || n["value"] != "")
                    }
                }
            }
            *children = c;
        }
        if kind == "blockquote" {
            self.callout(&mut n, a)
        }
        if raw.contains('\n')
            && kind == "paragraph"
            && kids(&n).len() == 1
            && typ(&n["children"][0]) == "comment"
        {
            return vec![n["children"][0].take()];
        }
        if kind == "root" {
            n["data"] = json!({"lineOffsets":self.indents})
        }
        vec![n]
    }
}
fn wiki(raw: &str) -> V {
    let embedded = raw.starts_with('!');
    let inner = raw[if embedded { 3 } else { 2 }..raw.len() - 2].trim_end();
    let (target, alias) = if inner.starts_with('|') {
        (inner, None)
    } else {
        inner
            .split_once('|')
            .map_or((inner, None), |(k, v)| (k, Some(v.trim_end())))
    };
    let (path, head) = target.split_once('#').map_or((target, ""), |(p, h)| (p, h));
    let p = path.trim_start().replace("\\#", "#");
    let h = head.replace("\\#", "#");
    let resolve = |v: &str| {
        v.trim_end()
            .trim_end_matches('\\')
            .replace('\u{a0}', " ")
            .nfc()
            .collect::<String>()
    };
    let (path, heading) = (resolve(&p), resolve(&h));
    let value = if embedded {
        path.clone()
    } else if let Some(v) = alias {
        v.into()
    } else {
        std::iter::once(p.as_str())
            .chain(h.split('#'))
            .filter(|x| !x.is_empty())
            .collect::<Vec<_>>()
            .join(" > ")
    };
    let mut n = json!({"type":"wikilink","embedded":embedded,"path":path,"heading":heading,"alias":alias.unwrap_or_default(),"value":value});
    if p != path {
        n["data"]["spelledPath"] = json!(p)
    }
    if h != heading {
        n["data"]["spelledHeading"] = json!(h)
    }
    n
}
pub fn parse_ofm(source: String) -> Result<String, String> {
    parse_ofm_with_math(source, true)
}

pub fn parse_ofm_with_math(source: String, math: bool) -> Result<String, String> {
    parse_markdown(source, math, true, true)
}

pub fn parse_markdown(source: String, math: bool, ofm: bool, gfm: bool) -> Result<String, String> {
    Ok(parse_markdown_value(&source, math, ofm, gfm)?.to_string())
}
/// Markdown to MDAST, as a value. The build used to serialize the tree here only to parse
/// it right back.
pub fn parse_markdown_value(source: &str, math: bool, ofm: bool, gfm: bool) -> Result<V, String> {
    parse_markdown_value_with_line_breaks(source, math, ofm, gfm, false)
}

pub fn parse_markdown_value_with_line_breaks(
    source: &str,
    math: bool,
    ofm: bool,
    gfm: bool,
    strict_line_breaks: bool,
) -> Result<V, String> {
    let src = source.strip_prefix('\u{feff}').unwrap_or(source);
    let mut opts = if gfm {
        markdown::ParseOptions::gfm()
    } else {
        markdown::ParseOptions::default()
    };
    opts.constructs.frontmatter = true;
    opts.constructs.math_flow = math;
    opts.constructs.math_text = math;
    opts.gfm_strikethrough_single_tilde = false;
    let ast = markdown::to_mdast(src, &opts).map_err(|_| "invalid markdown")?;
    let tree = serde_json::to_value(ast).map_err(|_| "invalid mdast")?;
    if !ofm {
        return Ok(tree);
    }
    let mut doc = Document::new(src);
    let mut root = doc.node(tree, "").pop().ok_or("no tree")?;
    if strict_line_breaks {
        doc.restore_soft_line_endings(&mut root);
    }
    sorted(&mut root);
    Ok(root)
}
