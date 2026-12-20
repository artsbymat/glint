#![forbid(unsafe_code)]
use quartz_path_core::{join_segments, slugify_file_path};
use serde_json::{Value as V, json};
use std::sync::LazyLock;

static PANELS: LazyLock<V> =
    LazyLock::new(|| serde_json::from_str(include_str!("../baseline.json")).unwrap());

fn replace_label(html: &mut String, after: &str, before: char, label: &V) {
    let Some(label) = label.as_str() else { return };
    let Some(start) = html.find(after).map(|at| at + after.len()) else {
        return;
    };
    let Some(end) = html[start..].find(before) else {
        return;
    };
    let text = label
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;");
    html.replace_range(start..start + end, &text);
}

fn panel(d: &V) -> Option<V> {
    let mut result = PANELS
        .get(d["kind"].as_str()?)?
        .get(d["locale"].as_str()?)?
        .clone();
    let class = d["displayClass"].as_str()?;
    if !class.is_empty() {
        result[0]["class"] = json!(format!("{class} {}", d["kind"].as_str()?));
    }
    let mut html = result[1].as_str()?.to_owned();
    for key in ["id", "list"] {
        let n = d[key].as_f64()?;
        if n.fract() != 0. || !(0.0..=9007199254740991.).contains(&n) {
            return None;
        }
        html = html.replace(&format!("@{key}@"), &(n as u64).to_string());
    }
    let labels = &d["labels"];
    match d["kind"].as_str()? {
        "search" => {
            replace_label(&mut html, "aria-label=\"", '"', &labels["search"]);
            replace_label(&mut html, "<title>", '<', &labels["search"]);
            replace_label(&mut html, "<p>", '<', &labels["search"]);
            replace_label(
                &mut html,
                "placeholder=\"",
                '"',
                &labels["searchPlaceholder"],
            );
            if let Some(input) = html.find("<input") {
                let mut remainder = html.split_off(input);
                replace_label(
                    &mut remainder,
                    "aria-label=\"",
                    '"',
                    &labels["searchPlaceholder"],
                );
                html.push_str(&remainder);
            }
        }
        "explorer" => {
            replace_label(&mut html, "aria-label=\"", '"', &labels["explorer"]);
            replace_label(&mut html, "<h2>", '<', &labels["explorer"]);
        }
        "graph" => {
            replace_label(&mut html, "<h3>", '<', &labels["graph"]);
            replace_label(&mut html, "aria-label=\"", '"', &labels["globalGraph"]);
        }
        _ => {}
    }
    result[1] = json!(html);
    Some(result)
}

// Wire format: segments, file index, folder flag, original segment hint, children.
fn trie(files: &[V]) -> Option<V> {
    let mut root = json!([[], null, false, null, []]);
    for (i, file) in files.iter().enumerate() {
        if file["has"] != true {
            continue;
        }
        let slug = match file["relativePath"].as_str() {
            Some(p) if !p.is_empty() => slugify_file_path(p.into(), false).ok()?,
            _ => file["slug"].as_str()?.into(),
        };
        let parts: Vec<_> = slug.split('/').collect();
        let mut node = &mut root;
        for (j, part) in parts.iter().enumerate() {
            node[2] = json!(true);
            let last = j + 1 == parts.len();
            if last && *part == "index" {
                node[1] = json!(i);
                break;
            }
            let children = node[4].as_array_mut()?;
            let pos = if last {
                None
            } else {
                children.iter().position(|n| n[0][j] == *part)
            };
            let idx = pos.unwrap_or_else(|| {
                children.push(json!([&parts[..=j], null, false, null, []]));
                children.len() - 1
            });
            node = &mut children[idx];
            if last {
                node[1] = json!(i)
            } else {
                node[3] = json!(
                    file["filePath"]
                        .as_str()?
                        .rsplit('/')
                        .nth(parts.len() - j - 1)
                );
            }
        }
    }
    Some(root)
}

fn list(files: &[V]) -> V {
    let mut ids = vec![];
    let mut links = serde_json::Map::new();
    for (i, f) in files.iter().enumerate() {
        let Some(s) = f["slug"].as_str() else {
            continue;
        };
        if s.is_empty() || f["unlisted"] == true {
            continue;
        }
        if f["filePath"].as_str().is_some_and(|p| !p.is_empty()) {
            ids.push(i)
        }
        if s.ends_with(".base") {
            continue;
        }
        let mut seen = std::collections::HashSet::new();
        for t in f["links"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(V::as_str)
        {
            if seen.insert(t) {
                links
                    .entry(t)
                    .or_insert_with(|| json!([]))
                    .as_array_mut()
                    .unwrap()
                    .push(json!(s));
            }
        }
    }
    json!([ids, links.into_iter().collect::<Vec<_>>()])
}

fn virtual_page(d: &V) -> Option<V> {
    let path = d["path"].as_str()?;
    let (folder, name) = path.rsplit_once('/').unwrap_or(("/", path));
    let base = name
        .strip_suffix(".base")
        .or_else(|| name.strip_suffix(".canvas"))
        .unwrap_or(name);
    let context=path.ends_with(".base").then(||json!({"note":{},"file":{"name":name,"basename":base,"fullname":name,"path":path,"folder":folder,"ext":"base","tags":[],"links":[]}}));
    Some(json!([
        slugify_file_path(path.into(), false).ok()?,
        base,
        join_segments(vec![d["dir"].as_str()?.into(), path.into()]).ok()?,
        context
    ]))
}

type Point = [f64; 2];
fn anchor(b: &V, other: &V, side: &V) -> Option<(&'static str, Point, Point)> {
    let w = b["width"].as_f64()? / 2.;
    let h = b["height"].as_f64()? / 2.;
    let x = b["x"].as_f64()? + w;
    let y = b["y"].as_f64()? + h;
    let dx = other["x"].as_f64()? + other["width"].as_f64()? / 2. - x;
    let dy = other["y"].as_f64()? + other["height"].as_f64()? / 2. - y;
    let side = match side.as_str() {
        Some(s @ ("top" | "bottom" | "left" | "right")) => s,
        _ if dx.abs() / w > dy.abs() / h => {
            if dx > 0. {
                "right"
            } else {
                "left"
            }
        }
        _ if dy > 0. => "bottom",
        _ => "top",
    };
    Some(match side {
        "left" => ("left", [b["x"].as_f64()?, y], [-1., 0.]),
        "right" => (
            "right",
            [b["x"].as_f64()? + b["width"].as_f64()?, y],
            [1., 0.],
        ),
        "bottom" => (
            "bottom",
            [x, b["y"].as_f64()? + b["height"].as_f64()?],
            [0., 1.],
        ),
        _ => ("top", [x, b["y"].as_f64()?], [0., -1.]),
    })
}
fn edge(d: &V) -> Option<String> {
    let (from, a, da) = anchor(&d["from"], &d["to"], &d["fromSide"])?;
    let (to, b, db) = anchor(&d["to"], &d["from"], &d["toSide"])?;
    let shift = |p: Point, v: Point, k: f64| [p[0] + v[0] * k, p[1] + v[1] * k];
    let s = shift(a, da, 7.);
    let e = shift(b, db, 7.);
    let k = ((e[0] - s[0]).hypot(e[1] - s[1]) / 2.).clamp(70., 150.);
    let c = shift(s, da, k);
    let end = shift(e, db, k);
    let round = |x: f64| {
        let n = x * 100.;
        (if n - n.floor() >= 0.5 {
            n.floor() + 1.
        } else {
            n.floor()
        }) / 100.
            + 0.
    };
    let num = |x| ryu_js::Buffer::new().format(round(x)).to_string();
    let point = |p: Point| format!("{} {}", num(p[0]), num(p[1]));
    let mid = |i: usize| {
        let n = (s[i] + 3. * c[i] + 3. * end[i] + e[i]) / 8.;
        if n.is_finite() { num(n) } else { "null".into() }
    };
    let path = format!(
        "M {} L {} C {}, {}, {} L {}",
        point(a),
        point(s),
        point(c),
        point(end),
        point(e),
        point(b)
    );
    Some(format!(
        r#"{{"d":"{path}","mid":{{"x":{},"y":{}}},"fromSide":"{from}","toSide":"{to}"}}"#,
        mid(0),
        mid(1)
    ))
}
fn apply(v: &V) -> Option<V> {
    let d = &v[1];
    match v[0].as_str()? {
        "panel" => panel(d),

        "virtual" => virtual_page(d),
        "trie" => trie(d["files"].as_array()?),
        "list" => Some(list(d["files"].as_array()?)),
        "files" => {
            let ext = d["ext"].as_str()?;
            Some(json!(
                d["files"]
                    .as_array()?
                    .iter()
                    .filter_map(V::as_str)
                    .filter(|p| p.ends_with(ext))
                    .collect::<Vec<_>>()
            ))
        }
        _ => None,
    }
}
pub fn navigation(raw: String) -> Result<String, String> {
    let v: V = serde_json::from_str(&raw).unwrap_or(V::Null);
    if v[0] == "edge" {
        return Ok(edge(&v[1]).unwrap_or_else(|| "null".into()));
    }
    Ok(apply(&v).unwrap_or(V::Null).to_string())
}
