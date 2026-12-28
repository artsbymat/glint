use super::pipeline_md::media_tag;
use chrono::{DateTime, Datelike, Local, NaiveDate, NaiveDateTime, TimeZone, Timelike, Utc};
use paths_rs::port::{simplify_slug, slugify_file_path, slugify_path, transform_link};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write as _;

#[derive(Clone, Debug)]
pub enum FilterNode {
    Expr(String),
    And(Vec<FilterNode>),
    Or(Vec<FilterNode>),
    Not(Vec<FilterNode>),
}

impl FilterNode {
    fn reads(&self, property: &str) -> bool {
        match self {
            Self::Expr(expr) => expr.contains(property),
            Self::And(nodes) | Self::Or(nodes) | Self::Not(nodes) => {
                nodes.iter().any(|node| node.reads(property))
            }
        }
    }
}

const SORT_ICON: &str = r#"<svg viewBox="0 0 24 24" width="1em" height="1em" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" style="vertical-align:-0.125em;pointer-events:none"><path d="M21 16l-4 4-4-4M17 20V4M3 8l4-4 4 4M7 4v16"/></svg>"#;

#[derive(Clone, Debug)]
pub struct SortEntry {
    pub property: String,
    pub descending: bool,
}

#[derive(Clone, Debug)]
pub struct GroupBy {
    pub property: String,
    pub descending: bool,
}

#[derive(Clone, Debug, Default)]
pub struct PropertyConfig {
    pub display_name: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct BasesView {
    pub view_type: String,
    pub name: Option<String>,
    pub filters: Option<FilterNode>,
    pub order: Option<Vec<String>>,
    pub sort: Vec<SortEntry>,
    pub group_by: Option<GroupBy>,
    pub group_order: Option<Vec<Option<Value>>>,
    pub column_size: HashMap<String, f64>,
    pub row_height: Option<String>,
    pub limit: Option<usize>,
    pub summaries: HashMap<String, String>,
    pub image: Option<String>,
    pub image_fit: Option<String>,
    pub image_aspect_ratio: Option<f64>,
    pub card_size: Option<f64>,
    pub card_aspect: Option<f64>,
    pub markers: Option<String>,
    pub separator: Option<String>,
    pub indent_properties: bool,
    pub board_property: Option<String>,
    pub column_width: Option<f64>,
    pub coordinates: Option<String>,
    pub marker_icon: Option<String>,
    pub marker_color: Option<String>,
    pub default_center: Option<[f64; 2]>,
    pub default_zoom: Option<f64>,
    pub min_zoom: Option<f64>,
    pub max_zoom: Option<f64>,
    pub map_height: Option<String>,
    pub map_tiles: Option<Vec<String>>,
    pub map_tiles_dark: Option<Vec<String>>,
}

#[derive(Clone, Debug, Default)]
pub struct BasesData {
    pub filters: Option<FilterNode>,
    pub formulas: BTreeMap<String, String>,
    pub formula_order: Vec<String>,
    pub properties: HashMap<String, PropertyConfig>,
    pub property_order: Vec<String>,
    pub views: Vec<BasesView>,
    pub summaries: HashMap<String, String>,
}

#[derive(Clone, Debug)]
pub struct BasesFileRecord {
    pub slug: String,
    pub title: String,
    pub name: String,
    pub basename: String,
    pub fullname: String,
    pub path: String,
    pub folder: String,
    pub ext: String,
    pub tags: Vec<String>,
    pub links: Vec<String>,
    pub embeds: Vec<String>,
    pub backlinks: Vec<String>,
    pub created_ms: Option<i64>,
    pub modified_ms: Option<i64>,
    pub size: Option<u64>,
    pub raw_properties: Map<String, Value>,
    pub unlisted: bool,
    pub is_base_file: bool,
    /// Media file. A row only when a filter reads `file.ext`.
    pub is_attachment: bool,
}

#[derive(Clone, Debug)]
pub struct BasesRenderContext<'a> {
    pub glint: bool,
    pub files: &'a [BasesFileRecord],
    pub all_slugs: &'a [String],
    pub content_slugs: &'a [String],
    pub page_slug: &'a str,
    pub owner_slug: &'a str,
    pub locale: &'a str,
    pub link_resolution: &'a str,
    pub tag_pages: bool,
    pub open_links_in_new_tab: bool,
    pub external_link_icon: bool,
    pub lazy_load: bool,
    pub now_ms: i64,
}

#[derive(Clone, Debug)]
pub enum BaseVal {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Tag(String),
    Date {
        ms: i64,
        has_time: bool,
    },
    Duration {
        months: f64,
        days: f64,
        ms: f64,
    },
    List(Vec<BaseVal>),
    File(FileVal),
    SelfObj(FileVal, BTreeMap<String, BaseVal>),
    Object(BTreeMap<String, BaseVal>),
    Html(String),
    Image(String),
    Icon(String),
    Url {
        url: String,
        display: Option<String>,
    },
    Error(String),
}

#[derive(Clone, Debug)]
pub struct FileVal {
    pub name: String,
    pub basename: String,
    pub fullname: String,
    pub path: String,
    pub folder: String,
    pub ext: String,
    pub tags: Vec<String>,
    pub links: Vec<String>,
    pub embeds: Vec<String>,
    pub backlinks: Vec<String>,
    pub created_ms: Option<i64>,
    pub modified_ms: Option<i64>,
    pub size: Option<u64>,
    pub properties: BTreeMap<String, BaseVal>,
}

impl FileVal {
    fn from_record(rec: &BasesFileRecord) -> Self {
        let mut props = BTreeMap::new();
        for (k, v) in &rec.raw_properties {
            let bv = json_to_base_val(v);
            if k == "tags" {
                let tag_list = match bv {
                    BaseVal::List(arr) => BaseVal::List(
                        arr.into_iter()
                            .map(|item| match item {
                                BaseVal::Str(s) => BaseVal::Tag(with_hash(&s)),
                                other => other,
                            })
                            .collect(),
                    ),
                    BaseVal::Str(s) => BaseVal::List(vec![BaseVal::Tag(with_hash(&s))]),
                    other => other,
                };
                props.insert(k.clone(), tag_list);
            } else {
                props.insert(k.clone(), bv);
            }
        }
        Self {
            name: rec.name.clone(),
            basename: rec.basename.clone(),
            fullname: rec.fullname.clone(),
            path: rec.path.clone(),
            folder: rec.folder.clone(),
            ext: rec.ext.clone(),
            tags: rec.tags.clone(),
            links: rec.links.clone(),
            embeds: rec.embeds.clone(),
            backlinks: rec.backlinks.clone(),
            created_ms: rec.created_ms,
            modified_ms: rec.modified_ms,
            size: rec.size,
            properties: props,
        }
    }
}

fn with_hash(s: &str) -> String {
    let t = s.trim();
    if t.starts_with('#') {
        t.to_string()
    } else {
        format!("#{t}")
    }
}

pub fn json_to_base_val(v: &Value) -> BaseVal {
    match v {
        Value::Null => BaseVal::Null,
        Value::Bool(b) => BaseVal::Bool(*b),
        Value::Number(n) => BaseVal::Num(n.as_f64().unwrap_or(0.0)),
        Value::String(s) => BaseVal::Str(s.clone()),
        Value::Array(arr) => BaseVal::List(arr.iter().map(json_to_base_val).collect()),
        Value::Object(map) => {
            let mut m = BTreeMap::new();
            for (k, val) in map {
                m.insert(k.clone(), json_to_base_val(val));
            }
            BaseVal::Object(m)
        }
    }
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn extract_base_block(raw: &str) -> Option<String> {
    let lines: Vec<&str> = raw.split('\n').collect();
    let mut start = None;
    for (i, line) in lines.iter().enumerate() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("```")
            && rest.trim() == "base"
        {
            start = Some(i + 1);
            break;
        }
    }
    let start = start?;
    let end = (start..lines.len()).find(|&i| lines[i].trim().starts_with("```"))?;
    Some(lines[start..end].join("\n"))
}

fn parse_filter_node(val: &Value) -> Option<FilterNode> {
    match val {
        Value::String(s) => Some(FilterNode::Expr(s.clone())),
        Value::Object(map) => {
            if let Some(arr) = map.get("and").and_then(Value::as_array) {
                return Some(FilterNode::And(
                    arr.iter().filter_map(parse_filter_node).collect(),
                ));
            }
            if let Some(arr) = map.get("or").and_then(Value::as_array) {
                return Some(FilterNode::Or(
                    arr.iter().filter_map(parse_filter_node).collect(),
                ));
            }
            if let Some(arr) = map.get("not").and_then(Value::as_array) {
                return Some(FilterNode::Not(
                    arr.iter().filter_map(parse_filter_node).collect(),
                ));
            }
            None
        }
        _ => None,
    }
}

fn parse_sort_entries(val: Option<&Value>) -> Vec<SortEntry> {
    let Some(arr) = val.and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in arr {
        let Some(obj) = item.as_object() else {
            continue;
        };
        let prop = obj
            .get("property")
            .or_else(|| obj.get("column"))
            .and_then(Value::as_str);
        let Some(property) = prop else {
            continue;
        };
        let descending = obj
            .get("direction")
            .and_then(Value::as_str)
            .is_some_and(|d| d == "DESC");
        out.push(SortEntry {
            property: property.to_string(),
            descending,
        });
    }
    out
}

fn parse_coord_num(val: &BaseVal) -> Option<f64> {
    match val {
        BaseVal::Num(n) if n.is_finite() => Some(*n),
        BaseVal::Str(s) => s.trim().parse::<f64>().ok().filter(|n| n.is_finite()),
        _ => None,
    }
}

fn parse_lat_lng(val: &BaseVal) -> Option<[f64; 2]> {
    let (lat, lng) = match val {
        BaseVal::List(items) if items.len() >= 2 => {
            (parse_coord_num(&items[0])?, parse_coord_num(&items[1])?)
        }
        BaseVal::Str(s) => {
            let trimmed = s.trim();
            let inner = trimmed
                .strip_prefix('[')
                .and_then(|r| r.strip_suffix(']'))
                .unwrap_or(trimmed);
            let mut parts = inner.split(',').map(str::trim);
            let lat_s = parts.next()?;
            let lng_s = parts.next()?;
            if parts.next().is_some() {
                return None;
            }
            let lat = lat_s
                .trim_matches(['"', '\''])
                .parse::<f64>()
                .ok()
                .filter(|n| n.is_finite())?;
            let lng = lng_s
                .trim_matches(['"', '\''])
                .parse::<f64>()
                .ok()
                .filter(|n| n.is_finite())?;
            (lat, lng)
        }
        _ => return None,
    };
    if (-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lng) {
        Some([lat, lng])
    } else {
        None
    }
}

fn parse_zoom_opt(val: Option<&Value>) -> Option<f64> {
    val.and_then(Value::as_f64)
        .filter(|z| z.is_finite() && (0.0..=24.0).contains(z))
}

fn parse_map_height(val: Option<&Value>) -> Option<String> {
    let val = val?;
    if let Some(n) = val.as_f64() {
        if n.is_finite() && n > 0.0 {
            return Some(format!("{n}px"));
        }
        return None;
    }
    let s = val.as_str()?.trim();
    if s.is_empty() || s.len() > 24 {
        return None;
    }
    if let Ok(n) = s.parse::<f64>() {
        if n.is_finite() && n > 0.0 {
            return Some(format!("{n}px"));
        }
        return None;
    }
    for unit in ["px", "vh", "vw", "dvh", "rem", "em", "%"] {
        if let Some(num) = s.strip_suffix(unit)
            && let Ok(n) = num.trim().parse::<f64>()
            && n.is_finite()
            && n > 0.0
        {
            return Some(format!("{n}{unit}"));
        }
    }
    None
}

fn is_safe_tile_url(s: &str) -> bool {
    let t = s.trim();
    !t.is_empty()
        && (t.starts_with("https://") || t.starts_with("http://") || t.starts_with('/'))
        && !t.chars().any(char::is_whitespace)
}

fn parse_tiles_list(val: Option<&Value>) -> Option<Vec<String>> {
    let val = val?;
    let urls: Vec<String> = match val {
        Value::String(s) => {
            if is_safe_tile_url(s) {
                vec![s.trim().to_string()]
            } else {
                Vec::new()
            }
        }
        Value::Array(arr) => arr
            .iter()
            .filter_map(Value::as_str)
            .filter(|s| is_safe_tile_url(s))
            .map(|s| s.trim().to_string())
            .collect(),
        _ => Vec::new(),
    };
    (!urls.is_empty()).then_some(urls)
}

fn sanitize_icon_name(val: &BaseVal) -> Option<String> {
    let raw = match val {
        BaseVal::Icon(s) => s.as_str().to_string(),
        _ => to_string_val(val),
    };
    let mut s = raw.trim().to_ascii_lowercase();
    if let Some(stripped) = s.strip_prefix("lucide-") {
        s = stripped.to_string();
    }
    if s.is_empty()
        || s.len() > 64
        || s.starts_with('-')
        || s.ends_with('-')
        || !s
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return None;
    }
    Some(s)
}

fn sanitize_marker_color(val: &BaseVal) -> Option<String> {
    if is_empty_val(val) {
        return None;
    }
    let s = to_string_val(val).trim().to_string();
    if s.is_empty() || s.len() > 64 {
        return None;
    }
    let lower = s.to_ascii_lowercase();
    if lower.contains("url(")
        || lower.contains("expression(")
        || s.contains([';', '{', '}', '<', '>', '"', '\'', '\\'])
    {
        return None;
    }
    Some(s)
}

pub fn parse_bases_yaml(raw: &str) -> Option<BasesData> {
    let content = extract_base_block(raw).unwrap_or_else(|| raw.to_string());
    let yaml: serde_yaml::Value = serde_yaml::from_str(&content).ok()?;
    let val: Value = serde_json::to_value(yaml).ok()?;
    let obj = val.as_object()?;

    let mut data = BasesData::default();
    if let Some(f) = obj.get("filters") {
        data.filters = parse_filter_node(f);
    }
    if let Some(formulas) = obj.get("formulas").and_then(Value::as_object) {
        for (k, v) in formulas {
            if let Some(expr) = v.as_str() {
                data.formula_order.push(k.clone());
                data.formulas.insert(k.clone(), expr.to_string());
            }
        }
    }
    if let Some(props) = obj.get("properties").and_then(Value::as_object) {
        for (k, v) in props {
            data.property_order.push(k.clone());
            let display_name = v
                .as_object()
                .and_then(|p| p.get("displayName"))
                .and_then(Value::as_str)
                .map(str::to_string);
            data.properties
                .insert(k.clone(), PropertyConfig { display_name });
        }
    }
    if let Some(sums) = obj.get("summaries").and_then(Value::as_object) {
        for (k, v) in sums {
            if let Some(s) = v.as_str() {
                data.summaries.insert(k.clone(), s.to_string());
            }
        }
    }
    if let Some(views_val) = obj.get("views") {
        let arr = views_val.as_array()?;
        for item in arr {
            let Some(v) = item.as_object() else {
                continue;
            };
            let Some(view_type) = v.get("type").and_then(Value::as_str) else {
                continue;
            };
            let mut view = BasesView {
                view_type: view_type.to_string(),
                name: v.get("name").and_then(Value::as_str).map(str::to_string),
                filters: v.get("filters").and_then(parse_filter_node),
                order: v.get("order").and_then(Value::as_array).map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                }),
                sort: parse_sort_entries(v.get("sort")),
                group_by: v.get("groupBy").and_then(Value::as_object).and_then(|gb| {
                    let prop = gb.get("property").and_then(Value::as_str)?.to_string();
                    let descending = gb
                        .get("direction")
                        .and_then(Value::as_str)
                        .is_some_and(|d| d == "DESC");
                    Some(GroupBy {
                        property: prop,
                        descending,
                    })
                }),
                group_order: v.get("groupOrder").and_then(Value::as_array).map(|a| {
                    a.iter()
                        .map(|x| {
                            if x.is_null() || x == "" {
                                None
                            } else {
                                Some(x.clone())
                            }
                        })
                        .collect()
                }),
                row_height: v
                    .get("rowHeight")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                limit: v
                    .get("limit")
                    .and_then(Value::as_u64)
                    .and_then(|n| usize::try_from(n).ok()),
                image: v.get("image").and_then(Value::as_str).map(str::to_string),
                image_fit: v
                    .get("imageFit")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                image_aspect_ratio: v.get("imageAspectRatio").and_then(Value::as_f64),
                card_size: v.get("cardSize").and_then(Value::as_f64),
                card_aspect: v.get("cardAspect").and_then(Value::as_f64),
                markers: v.get("markers").and_then(Value::as_str).map(str::to_string),
                separator: v
                    .get("separator")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                indent_properties: v.get("indentProperties") == Some(&Value::Bool(true)),
                board_property: v
                    .get("boardProperty")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                column_width: v.get("columnWidth").and_then(Value::as_f64),
                coordinates: v
                    .get("coordinates")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                marker_icon: v
                    .get("markerIcon")
                    .or_else(|| v.get("icon"))
                    .and_then(Value::as_str)
                    .map(str::to_string),
                marker_color: v
                    .get("markerColor")
                    .or_else(|| v.get("color"))
                    .and_then(Value::as_str)
                    .map(str::to_string),
                default_center: v
                    .get("defaultCenter")
                    .or_else(|| v.get("center"))
                    .map(json_to_base_val)
                    .as_ref()
                    .and_then(parse_lat_lng),
                default_zoom: parse_zoom_opt(v.get("defaultZoom")),
                min_zoom: parse_zoom_opt(v.get("minZoom")),
                max_zoom: parse_zoom_opt(v.get("maxZoom")),
                map_height: parse_map_height(v.get("mapHeight")),
                map_tiles: parse_tiles_list(v.get("mapTiles")),
                map_tiles_dark: parse_tiles_list(v.get("mapTilesDark")),
                ..Default::default()
            };
            if let Some(cs) = v.get("columnSize").and_then(Value::as_object) {
                for (ck, cv) in cs {
                    if let Some(num) = cv.as_f64() {
                        view.column_size.insert(ck.clone(), num);
                    }
                }
            }
            if let Some(sm) = v.get("summaries").and_then(Value::as_object) {
                for (sk, sv) in sm {
                    if let Some(s) = sv.as_str() {
                        view.summaries.insert(sk.clone(), s.to_string());
                    }
                }
            }
            data.views.push(view);
        }
    }
    Some(data)
}

// ---------- Date & Duration helpers ----------

fn parse_iso_date(input: &str) -> Option<(i64, bool)> {
    let s = input.trim();
    if s.len() == 8 && s.bytes().all(|b| b.is_ascii_digit()) {
        let y: i32 = s[0..4].parse().ok()?;
        let m: u32 = s[4..6].parse().ok()?;
        let d: u32 = s[6..8].parse().ok()?;
        let nd = NaiveDate::from_ymd_opt(y, m, d)?;
        let dt = Local
            .from_local_datetime(&nd.and_hms_opt(0, 0, 0)?)
            .single()?;
        return Some((dt.timestamp_millis(), false));
    }
    if s.len() < 10 || s.as_bytes().get(4) != Some(&b'-') || s.as_bytes().get(7) != Some(&b'-') {
        return None;
    }
    let y: i32 = s[0..4].parse().ok()?;
    let m: u32 = s[5..7].parse().ok()?;
    let d: u32 = s[8..10].parse().ok()?;
    let nd = NaiveDate::from_ymd_opt(y, m, d)?;
    if s.len() == 10 {
        let dt = Local
            .from_local_datetime(&nd.and_hms_opt(0, 0, 0)?)
            .single()?;
        return Some((dt.timestamp_millis(), false));
    }
    let rest = &s[10..];
    let after_sep = rest.strip_prefix('T').or_else(|| rest.strip_prefix(' '))?;
    // Parse HH:mm(:ss(.SSS)?)?(Z|[+-]HH:?mm)?
    let (time_part, zone_part) = if let Some(stripped) = after_sep.strip_suffix('Z') {
        (stripped, Some(0i32))
    } else if let Some(pos) = after_sep.rfind(['+', '-']) {
        let tz = &after_sep[pos..];
        let sign = if tz.starts_with('-') { -1 } else { 1 };
        let digits: String = tz[1..].chars().filter(char::is_ascii_digit).collect();
        if digits.len() == 4 {
            let hh: i32 = digits[0..2].parse().ok()?;
            let mm: i32 = digits[2..4].parse().ok()?;
            (&after_sep[..pos], Some(sign * (hh * 60 + mm)))
        } else {
            return None;
        }
    } else {
        (after_sep, None)
    };
    let mut parts = time_part.split(':');
    let hh: u32 = parts.next()?.parse().ok()?;
    let mm: u32 = parts.next()?.parse().ok()?;
    let (ss, ms_part) = if let Some(sec_str) = parts.next() {
        if let Some((s_str, ms_str)) = sec_str.split_once('.') {
            let padded = format!("{ms_str:0<3}");
            (s_str.parse::<u32>().ok()?, padded[..3].parse::<u32>().ok()?)
        } else {
            (sec_str.parse::<u32>().ok()?, 0u32)
        }
    } else {
        (0, 0)
    };
    if parts.next().is_some() || hh > 23 || mm > 59 || ss > 59 {
        return None;
    }
    let ndt = NaiveDateTime::new(
        nd,
        chrono::NaiveTime::from_hms_milli_opt(hh, mm, ss, ms_part)?,
    );
    if let Some(offset_min) = zone_part {
        let utc_ms = DateTime::<Utc>::from_naive_utc_and_offset(ndt, Utc).timestamp_millis()
            - i64::from(offset_min) * 60_000;
        Some((utc_ms, true))
    } else {
        let dt = Local.from_local_datetime(&ndt).single()?;
        Some((dt.timestamp_millis(), true))
    }
}

fn coerce_date_string(val: BaseVal) -> BaseVal {
    if let BaseVal::Str(ref s) = val
        && (10..=29).contains(&s.len())
        && s.as_bytes().get(4) == Some(&b'-')
        && let Some((ms, has_time)) = parse_iso_date(s)
    {
        return BaseVal::Date { ms, has_time };
    }
    val
}

fn date_iso_utc(ms: i64) -> String {
    let dt = DateTime::from_timestamp_millis(ms).unwrap_or_default();
    dt.format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string()
}

fn date_to_local_string(ms: i64, has_time: bool) -> String {
    let dt = DateTime::from_timestamp_millis(ms)
        .unwrap_or_default()
        .with_timezone(&Local);
    if !has_time {
        dt.format("%Y-%m-%d").to_string()
    } else {
        dt.format("%Y-%m-%dT%H:%M:%S").to_string()
    }
}

fn display_date_locale(ms: i64, has_time: bool, locale: &str) -> String {
    let dt = DateTime::from_timestamp_millis(ms)
        .unwrap_or_default()
        .with_timezone(&Local);
    let day = if locale.to_ascii_lowercase().starts_with("en") {
        format!("{:02}/{:02}/{:04}", dt.month(), dt.day(), dt.year())
    } else {
        format!("{:02}/{:02}/{:04}", dt.day(), dt.month(), dt.year())
    };
    if !has_time {
        return day;
    }
    if locale.to_ascii_lowercase().starts_with("en") {
        let h12 = match dt.hour() % 12 {
            0 => 12,
            h => h,
        };
        let ampm = if dt.hour() < 12 { "AM" } else { "PM" };
        format!("{day} {h12}:{:02} {ampm}", dt.minute())
    } else {
        format!("{day} {:02}.{:02}", dt.hour(), dt.minute())
    }
}

fn parse_duration_str(s: &str) -> Option<(f64, f64, f64)> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    let bytes = s.as_bytes();
    let mut idx = 0;
    let mut months = 0.0;
    let mut days = 0.0;
    let mut ms = 0.0;
    let mut matched_any = false;
    while idx < bytes.len() {
        while idx < bytes.len() && bytes[idx].is_ascii_whitespace() {
            idx += 1;
        }
        if idx >= bytes.len() {
            break;
        }
        let num_start = idx;
        if matches!(bytes[idx], b'+' | b'-') {
            idx += 1;
        }
        let mut has_digit = false;
        while idx < bytes.len() && (bytes[idx].is_ascii_digit() || bytes[idx] == b'.') {
            if bytes[idx].is_ascii_digit() {
                has_digit = true;
            }
            idx += 1;
        }
        if !has_digit {
            return None;
        }
        let n: f64 = s[num_start..idx].parse().ok()?;
        while idx < bytes.len() && bytes[idx].is_ascii_whitespace() {
            idx += 1;
        }
        let unit_start = idx;
        while idx < bytes.len() && bytes[idx].is_ascii_alphabetic() {
            idx += 1;
        }
        let unit = &s[unit_start..idx];
        matched_any = true;
        match unit {
            "y" | "yr" | "yrs" | "year" | "years" => months += n * 12.0,
            "mo" | "month" | "months" => months += n,
            "w" | "wk" | "wks" | "week" | "weeks" => days += n * 7.0,
            "d" | "day" | "days" => days += n,
            "h" | "hr" | "hrs" | "hour" | "hours" => ms += n * 3_600_000.0,
            "m" | "min" | "mins" | "minute" | "minutes" => ms += n * 60_000.0,
            "s" | "sec" | "secs" | "second" | "seconds" => ms += n * 1000.0,
            "ms" | "millisecond" | "milliseconds" => ms += n,
            _ => return None,
        }
    }
    matched_any.then_some((months, days, ms))
}

fn duration_total_ms(months: f64, days: f64, ms: f64) -> f64 {
    months * 30.0 * 86_400_000.0 + days * 86_400_000.0 + ms
}

fn humanize_duration(months: f64, days: f64, ms: f64, locale: &str) -> String {
    let total_ms = duration_total_ms(months, days, ms).abs();
    let total_sec = (total_ms / 1000.0).round() as i64;
    let en = locale.to_ascii_lowercase().starts_with("en");
    let fmt = |count: i64, en_sing: &str, en_plur: &str, id_unit: &str| {
        if en {
            if count == 1 {
                en_sing.to_string()
            } else {
                format!("{count} {en_plur}")
            }
        } else {
            format!("{count} {id_unit}")
        }
    };
    if total_sec < 45 {
        return if en {
            "a few seconds".into()
        } else {
            "beberapa detik".into()
        };
    }
    let min = (total_ms / 60_000.0).round() as i64;
    if min < 45 {
        return fmt(min, "a minute", "minutes", "menit");
    }
    let hr = (total_ms / 3_600_000.0).round() as i64;
    if hr < 22 {
        return fmt(hr, "an hour", "hours", "jam");
    }
    let d = (total_ms / 86_400_000.0).round() as i64;
    if d < 26 {
        return fmt(d, "a day", "days", "hari");
    }
    let mo = (total_ms / (30.0 * 86_400_000.0)).round() as i64;
    if mo < 11 {
        return fmt(mo, "a month", "months", "bulan");
    }
    let yr = (total_ms / (365.0 * 86_400_000.0)).round().max(1.0) as i64;
    fmt(yr, "a year", "years", "tahun")
}

fn relative_from_now(ms: i64, now_ms: i64, locale: &str) -> String {
    let diff = ms - now_ms;
    let future = diff >= 0;
    let abs_ms = diff.abs() as f64;
    let en = locale.to_ascii_lowercase().starts_with("en");
    let phr = humanize_duration(0.0, 0.0, abs_ms, locale);
    if en {
        if future {
            format!("in {phr}")
        } else {
            format!("{phr} ago")
        }
    } else if future {
        format!("dalam {phr}")
    } else {
        format!("{phr} yang lalu")
    }
}

// ---------- Expression Lexer & Parser ----------

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Num(f64),
    Str(String),
    Bool(bool),
    Null,
    Ident(String),
    LParen,
    RParen,
    LBracket,
    RBracket,
    Dot,
    Comma,
    Bang,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    EqEq,
    BangEq,
    Gt,
    Ge,
    Lt,
    Le,
    AndAnd,
    OrOr,
}

fn lex_expr(input: &str) -> Result<Vec<Tok>, String> {
    let mut out = Vec::new();
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        if ch.is_whitespace() {
            i += 1;
            continue;
        }
        if ch == '"' || ch == '\'' {
            let quote = ch;
            i += 1;
            let mut s = String::new();
            while i < chars.len() && chars[i] != quote {
                if chars[i] == '\\' && i + 1 < chars.len() {
                    i += 1;
                    match chars[i] {
                        'n' => s.push('\n'),
                        't' => s.push('\t'),
                        'r' => s.push('\r'),
                        other => s.push(other),
                    }
                } else {
                    s.push(chars[i]);
                }
                i += 1;
            }
            if i >= chars.len() {
                return Err("Unterminated string".into());
            }
            i += 1;
            out.push(Tok::Str(s));
            continue;
        }
        if ch.is_ascii_digit() {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                i += 1;
            }
            let raw: String = chars[start..i].iter().collect();
            let n: f64 = raw.parse().map_err(|_| "Invalid number".to_string())?;
            out.push(Tok::Num(n));
            continue;
        }
        if ch.is_alphabetic() || ch == '_' || ch == '$' {
            let start = i;
            while i < chars.len()
                && (chars[i].is_alphanumeric() || matches!(chars[i], '_' | '$' | '-'))
            {
                // Stop before binary minus unless it's part of a hyphenated identifier?
                // Wait: Obsidian JS identifiers don't allow `-`, so stop on `-`.
                if chars[i] == '-' {
                    break;
                }
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            match word.as_str() {
                "true" => out.push(Tok::Bool(true)),
                "false" => out.push(Tok::Bool(false)),
                "null" | "undefined" => out.push(Tok::Null),
                "not" => out.push(Tok::Bang),
                "and" => out.push(Tok::AndAnd),
                "or" => out.push(Tok::OrOr),
                _ => out.push(Tok::Ident(word)),
            }
            continue;
        }
        let next = chars.get(i + 1).copied();
        match (ch, next) {
            ('=', Some('=')) => {
                out.push(Tok::EqEq);
                i += 2;
            }
            ('!', Some('=')) => {
                out.push(Tok::BangEq);
                i += 2;
            }
            ('>', Some('=')) => {
                out.push(Tok::Ge);
                i += 2;
            }
            ('<', Some('=')) => {
                out.push(Tok::Le);
                i += 2;
            }
            ('&', Some('&')) => {
                out.push(Tok::AndAnd);
                i += 2;
            }
            ('|', Some('|')) => {
                out.push(Tok::OrOr);
                i += 2;
            }
            ('(', _) => {
                out.push(Tok::LParen);
                i += 1;
            }
            (')', _) => {
                out.push(Tok::RParen);
                i += 1;
            }
            ('[', _) => {
                out.push(Tok::LBracket);
                i += 1;
            }
            (']', _) => {
                out.push(Tok::RBracket);
                i += 1;
            }
            ('.', _) => {
                out.push(Tok::Dot);
                i += 1;
            }
            (',', _) => {
                out.push(Tok::Comma);
                i += 1;
            }
            ('!', _) => {
                out.push(Tok::Bang);
                i += 1;
            }
            ('+', _) => {
                out.push(Tok::Plus);
                i += 1;
            }
            ('-', _) => {
                out.push(Tok::Minus);
                i += 1;
            }
            ('*', _) => {
                out.push(Tok::Star);
                i += 1;
            }
            ('/', _) => {
                out.push(Tok::Slash);
                i += 1;
            }
            ('%', _) => {
                out.push(Tok::Percent);
                i += 1;
            }
            ('>', _) => {
                out.push(Tok::Gt);
                i += 1;
            }
            ('<', _) => {
                out.push(Tok::Lt);
                i += 1;
            }
            _ => return Err(format!("Unexpected token: {ch}")),
        }
    }
    Ok(out)
}

#[derive(Clone, Debug)]
enum Ast {
    Num(f64),
    Str(String),
    Bool(bool),
    Null,
    Ident(String),
    List(Vec<Ast>),
    Unary(char, Box<Ast>),
    Binary(String, Box<Ast>, Box<Ast>),
    Member(Box<Ast>, String),
    Index(Box<Ast>, Box<Ast>),
    Call(Box<Ast>, Vec<Ast>),
}

struct Parser {
    toks: Vec<Tok>,
    pos: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.pos)
    }

    fn next(&mut self) -> Option<Tok> {
        let t = self.toks.get(self.pos).cloned();
        if t.is_some() {
            self.pos += 1;
        }
        t
    }

    fn prec(tok: &Tok) -> u8 {
        match tok {
            Tok::OrOr => 1,
            Tok::AndAnd => 2,
            Tok::EqEq | Tok::BangEq => 3,
            Tok::Gt | Tok::Ge | Tok::Lt | Tok::Le => 4,
            Tok::Plus | Tok::Minus => 5,
            Tok::Star | Tok::Slash | Tok::Percent => 6,
            Tok::LParen | Tok::Dot | Tok::LBracket => 8,
            _ => 0,
        }
    }

    fn parse(&mut self, min_prec: u8) -> Result<Ast, String> {
        let mut left = self.parse_prefix()?;
        while let Some(tok) = self.peek().cloned() {
            let p = Self::prec(&tok);
            if p <= min_prec {
                break;
            }
            left = self.parse_infix(left, tok, p)?;
        }
        Ok(left)
    }

    fn parse_prefix(&mut self) -> Result<Ast, String> {
        let tok = self.next().ok_or_else(|| "Unexpected end".to_string())?;
        match tok {
            Tok::Num(n) => Ok(Ast::Num(n)),
            Tok::Str(s) => Ok(Ast::Str(s)),
            Tok::Bool(b) => Ok(Ast::Bool(b)),
            Tok::Null => Ok(Ast::Null),
            Tok::Ident(name) => Ok(Ast::Ident(name)),
            Tok::Bang => Ok(Ast::Unary('!', Box::new(self.parse(7)?))),
            Tok::Minus => Ok(Ast::Unary('-', Box::new(self.parse(7)?))),
            Tok::LParen => {
                let expr = self.parse(0)?;
                if self.next() != Some(Tok::RParen) {
                    return Err("Expected ')'".into());
                }
                Ok(expr)
            }
            Tok::LBracket => {
                let mut items = Vec::new();
                if self.peek() != Some(&Tok::RBracket) {
                    loop {
                        items.push(self.parse(0)?);
                        if self.peek() == Some(&Tok::Comma) {
                            self.next();
                        } else {
                            break;
                        }
                    }
                }
                if self.next() != Some(Tok::RBracket) {
                    return Err("Expected ']'".into());
                }
                Ok(Ast::List(items))
            }
            _ => Err("Unexpected token".into()),
        }
    }

    fn parse_infix(&mut self, left: Ast, tok: Tok, p: u8) -> Result<Ast, String> {
        self.next();
        match tok {
            Tok::Dot => match self.next() {
                Some(Tok::Ident(prop)) => Ok(Ast::Member(Box::new(left), prop)),
                _ => Err("Expected property after '.'".into()),
            },
            Tok::LBracket => {
                let idx = self.parse(0)?;
                if self.next() != Some(Tok::RBracket) {
                    return Err("Expected ']'".into());
                }
                Ok(Ast::Index(Box::new(left), Box::new(idx)))
            }
            Tok::LParen => {
                let mut args = Vec::new();
                if self.peek() != Some(&Tok::RParen) {
                    loop {
                        args.push(self.parse(0)?);
                        if self.peek() == Some(&Tok::Comma) {
                            self.next();
                        } else {
                            break;
                        }
                    }
                }
                if self.next() != Some(Tok::RParen) {
                    return Err("Expected ')'".into());
                }
                Ok(Ast::Call(Box::new(left), args))
            }
            other => {
                let op = match other {
                    Tok::Plus => "+",
                    Tok::Minus => "-",
                    Tok::Star => "*",
                    Tok::Slash => "/",
                    Tok::Percent => "%",
                    Tok::EqEq => "==",
                    Tok::BangEq => "!=",
                    Tok::Gt => ">",
                    Tok::Ge => ">=",
                    Tok::Lt => "<",
                    Tok::Le => "<=",
                    Tok::AndAnd => "&&",
                    Tok::OrOr => "||",
                    _ => return Err("Unsupported binary op".into()),
                };
                let right = self.parse(p)?;
                Ok(Ast::Binary(op.into(), Box::new(left), Box::new(right)))
            }
        }
    }
}

// ---------- Evaluator ----------

struct EvalEnv<'a> {
    file: &'a FileVal,
    self_ctx: Option<(&'a FileVal, &'a BTreeMap<String, BaseVal>)>,
    formulas: &'a BTreeMap<String, String>,
    formula_cache: BTreeMap<String, BaseVal>,
    formula_stack: HashSet<String>,
    file_lookup: &'a HashMap<String, FileVal>,
    locale: &'a str,
    now_ms: i64,
    values: Option<&'a [BaseVal]>,
    lambda_val: Option<BaseVal>,
    lambda_idx: Option<usize>,
    lambda_acc: Option<BaseVal>,
}

fn is_truthy(val: &BaseVal) -> bool {
    match val {
        BaseVal::Null => false,
        BaseVal::Bool(b) => *b,
        BaseVal::Num(n) => *n != 0.0 && !n.is_nan(),
        BaseVal::Str(s) | BaseVal::Tag(s) => !s.is_empty(),
        BaseVal::List(l) => !l.is_empty(),
        BaseVal::Object(m) => !m.is_empty(),
        _ => true,
    }
}

fn to_string_val(val: &BaseVal) -> String {
    match val {
        BaseVal::Null => String::new(),
        BaseVal::Bool(b) => b.to_string(),
        BaseVal::Num(n) => {
            if *n == f64::INFINITY {
                "Infinity".into()
            } else if *n == f64::NEG_INFINITY {
                "-Infinity".into()
            } else if n.fract() == 0.0 && n.abs() < 1e15 {
                format!("{}", *n as i64)
            } else {
                n.to_string()
            }
        }
        BaseVal::Str(s)
        | BaseVal::Tag(s)
        | BaseVal::Html(s)
        | BaseVal::Image(s)
        | BaseVal::Icon(s) => s.clone(),
        BaseVal::Url { url, .. } => url.clone(),
        BaseVal::Date { ms, has_time } => date_to_local_string(*ms, *has_time),
        BaseVal::Duration { months, days, ms } => humanize_duration(*months, *days, *ms, "en"),
        BaseVal::List(l) => l.iter().map(to_string_val).collect::<Vec<_>>().join(", "),
        BaseVal::File(f) | BaseVal::SelfObj(f, _) => f.name.clone(),
        BaseVal::Object(_) => "[object Object]".into(),
        BaseVal::Error(e) => format!("Error: {e}"),
    }
}

fn to_num(val: &BaseVal) -> Option<f64> {
    match val {
        BaseVal::Num(n) if !n.is_nan() => Some(*n),
        BaseVal::Str(s) => s.trim().parse::<f64>().ok().filter(|n| !n.is_nan()),
        BaseVal::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
        _ => None,
    }
}

fn loose_eq(a: &BaseVal, b: &BaseVal) -> bool {
    match (a, b) {
        (BaseVal::Null, BaseVal::Null) => true,
        (BaseVal::Null, _) | (_, BaseVal::Null) => false,
        (BaseVal::Bool(x), BaseVal::Bool(y)) => x == y,
        (BaseVal::Num(x), BaseVal::Num(y)) => x == y,
        (BaseVal::Str(x) | BaseVal::Tag(x), BaseVal::Str(y) | BaseVal::Tag(y)) => x == y,
        (BaseVal::Date { ms: x, .. }, BaseVal::Date { ms: y, .. }) => x == y,
        (
            BaseVal::Duration {
                months: m1,
                days: d1,
                ms: x1,
            },
            BaseVal::Duration {
                months: m2,
                days: d2,
                ms: x2,
            },
        ) => duration_total_ms(*m1, *d1, *x1) == duration_total_ms(*m2, *d2, *x2),
        (BaseVal::File(x), BaseVal::File(y)) => x.path == y.path,
        _ => to_string_val(a) == to_string_val(b),
    }
}

fn file_prop(f: &FileVal, prop: &str) -> BaseVal {
    match prop {
        "name" => BaseVal::Str(f.name.clone()),
        "basename" => BaseVal::Str(f.basename.clone()),
        "fullname" => BaseVal::Str(f.fullname.clone()),
        "path" => BaseVal::Str(f.path.clone()),
        "folder" => BaseVal::Str(f.folder.clone()),
        "ext" => BaseVal::Str(f.ext.clone()),
        "tags" => BaseVal::List(f.tags.iter().cloned().map(BaseVal::Tag).collect()),
        "links" => BaseVal::List(f.links.iter().cloned().map(BaseVal::Str).collect()),
        "embeds" => BaseVal::List(f.embeds.iter().cloned().map(BaseVal::Str).collect()),
        "backlinks" => BaseVal::List(f.backlinks.iter().cloned().map(BaseVal::Str).collect()),
        "ctime" => f
            .created_ms
            .map_or(BaseVal::Null, |ms| BaseVal::Date { ms, has_time: true }),
        "mtime" => f
            .modified_ms
            .map_or(BaseVal::Null, |ms| BaseVal::Date { ms, has_time: true }),
        "created" => f
            .created_ms
            .map_or(BaseVal::Null, |ms| BaseVal::Str(date_iso_utc(ms))),
        "modified" => f
            .modified_ms
            .map_or(BaseVal::Null, |ms| BaseVal::Str(date_iso_utc(ms))),
        "size" => f.size.map_or(BaseVal::Null, |n| BaseVal::Num(n as f64)),
        "properties" => BaseVal::Object(f.properties.clone()),
        "file" => BaseVal::File(f.clone()),
        _ => BaseVal::Null,
    }
}

fn tag_matches(tag: &str, query: &str) -> bool {
    let t = tag.trim_start_matches('#').to_ascii_lowercase();
    let q = query
        .trim()
        .trim_start_matches('#')
        .trim_end_matches('/')
        .to_ascii_lowercase();
    !q.is_empty() && (t == q || t.starts_with(&format!("{q}/")))
}

fn parse_wikilink_simple(s: &str) -> Option<&str> {
    let t = s.trim();
    let inner = t.strip_prefix("[[")?.strip_suffix("]]")?;
    let target = inner.split(['|', '#']).next()?.trim();
    (!target.is_empty()).then_some(target)
}

fn list_contains_link_target(list: &[String], name: &str, self_path: Option<&str>) -> bool {
    let slug_name = slugify_path(name);
    let self_slug = self_path.and_then(|p| slugify_file_path(p.to_string(), false).ok());
    list.iter().any(|value| {
        let item = parse_wikilink_simple(value)
            .map(|t| t.strip_suffix(".md").unwrap_or(t))
            .unwrap_or(value.as_str());
        if self_path.is_some_and(|sp| item == sp) || item == name {
            return true;
        }
        let slug_item = slugify_path(item);
        if slug_item == slug_name || slug_item.ends_with(&format!("/{slug_name}")) {
            return true;
        }
        if item == slug_name || item.ends_with(&format!("/{slug_name}")) {
            return true;
        }
        self_slug.as_ref().is_some_and(|ss| {
            item == ss || ss.ends_with(&format!("/{item}")) || item.ends_with(&format!("/{ss}"))
        })
    })
}

fn resolve_member(target: BaseVal, name: &str) -> BaseVal {
    match target {
        BaseVal::Null => BaseVal::Null,
        BaseVal::File(ref f) => file_prop(f, name),
        BaseVal::SelfObj(ref f, ref props) => {
            if name == "file" {
                BaseVal::File(f.clone())
            } else if name == "note" {
                BaseVal::Object(props.clone())
            } else {
                props
                    .get(name)
                    .cloned()
                    .map(coerce_date_string)
                    .unwrap_or(BaseVal::Null)
            }
        }
        BaseVal::Object(ref map) => map
            .get(name)
            .cloned()
            .map(coerce_date_string)
            .unwrap_or(BaseVal::Null),
        BaseVal::List(ref arr) => {
            if name == "length" {
                BaseVal::Num(arr.len() as f64)
            } else if let Ok(idx) = name.parse::<usize>() {
                arr.get(idx).cloned().unwrap_or(BaseVal::Null)
            } else {
                BaseVal::Null
            }
        }
        BaseVal::Str(ref s) => {
            if name == "length" {
                BaseVal::Num(s.chars().count() as f64)
            } else if let Ok(idx) = name.parse::<usize>() {
                s.chars()
                    .nth(idx)
                    .map(|c| BaseVal::Str(c.to_string()))
                    .unwrap_or(BaseVal::Null)
            } else {
                BaseVal::Null
            }
        }
        BaseVal::Date { ms, .. } => {
            let dt = DateTime::from_timestamp_millis(ms)
                .unwrap_or_default()
                .with_timezone(&Local);
            match name {
                "year" => BaseVal::Num(dt.year() as f64),
                "month" => BaseVal::Num(dt.month() as f64),
                "day" => BaseVal::Num(dt.day() as f64),
                "hour" => BaseVal::Num(dt.hour() as f64),
                "minute" => BaseVal::Num(dt.minute() as f64),
                "second" => BaseVal::Num(dt.second() as f64),
                "millisecond" => BaseVal::Num((dt.nanosecond() / 1_000_000) as f64),
                _ => BaseVal::Null,
            }
        }
        BaseVal::Duration { months, days, ms } => {
            let total_ms = duration_total_ms(months, days, ms);
            let total_days = if months == 0.0 && days == 0.0 {
                total_ms / 86_400_000.0
            } else {
                months * 30.0 + days + ms / 86_400_000.0
            };
            let total_months = if ms == 0.0 && days == 0.0 {
                months
            } else {
                total_days / 30.0
            };
            match name {
                "days" => BaseVal::Num(total_days),
                "weeks" => BaseVal::Num(total_days / 7.0),
                "hours" => BaseVal::Num(total_days * 24.0),
                "minutes" => BaseVal::Num(total_days * 1440.0),
                "seconds" => BaseVal::Num(total_days * 86_400.0),
                "milliseconds" => BaseVal::Num(total_days * 86_400_000.0),
                "months" => BaseVal::Num(total_months),
                "years" => BaseVal::Num(total_months / 12.0),
                _ => BaseVal::Null,
            }
        }
        _ => BaseVal::Null,
    }
}

fn eval_global(name: &str, args: Vec<BaseVal>, env: &mut EvalEnv<'_>) -> BaseVal {
    match name {
        "if" => {
            let cond = args.first().is_some_and(is_truthy);
            if cond {
                args.get(1).cloned().unwrap_or(BaseVal::Null)
            } else {
                args.get(2).cloned().unwrap_or(BaseVal::Null)
            }
        }
        "contains" => {
            let hay = args.first().cloned().unwrap_or(BaseVal::Null);
            let needle = args.get(1).cloned().unwrap_or(BaseVal::Null);
            eval_method(hay, "contains", vec![needle], env)
        }
        "date" => match args.first() {
            Some(d @ BaseVal::Date { .. }) => d.clone(),
            Some(BaseVal::Str(s)) => parse_iso_date(s)
                .map(|(ms, has_time)| BaseVal::Date { ms, has_time })
                .unwrap_or(BaseVal::Null),
            _ => BaseVal::Null,
        },
        "duration" => match args.first() {
            Some(d @ BaseVal::Duration { .. }) => d.clone(),
            Some(BaseVal::Str(s)) => parse_duration_str(s)
                .map(|(months, days, ms)| BaseVal::Duration { months, days, ms })
                .unwrap_or(BaseVal::Null),
            _ => BaseVal::Null,
        },
        "now" => BaseVal::Date {
            ms: env.now_ms,
            has_time: true,
        },
        "today" => {
            let dt = DateTime::from_timestamp_millis(env.now_ms)
                .unwrap_or_default()
                .with_timezone(&Local);
            let mid = Local
                .with_ymd_and_hms(dt.year(), dt.month(), dt.day(), 0, 0, 0)
                .single()
                .map_or(env.now_ms, |d| d.timestamp_millis());
            BaseVal::Date {
                ms: mid,
                has_time: false,
            }
        }
        "number" => to_num(args.first().unwrap_or(&BaseVal::Null))
            .map(BaseVal::Num)
            .unwrap_or(BaseVal::Null),
        "min" => {
            let nums: Vec<f64> = args.iter().filter_map(to_num).collect();
            nums.into_iter()
                .reduce(f64::min)
                .map_or(BaseVal::Null, BaseVal::Num)
        }
        "max" => {
            let nums: Vec<f64> = args.iter().filter_map(to_num).collect();
            nums.into_iter()
                .reduce(f64::max)
                .map_or(BaseVal::Null, BaseVal::Num)
        }
        "list" => match args.first() {
            Some(BaseVal::List(l)) => BaseVal::List(l.clone()),
            Some(BaseVal::Null) | None => BaseVal::List(Vec::new()),
            Some(other) => BaseVal::List(vec![other.clone()]),
        },
        "link" => {
            let target = args.first().map(to_string_val).unwrap_or_default();
            let display = args.get(1).map(|d| match d {
                BaseVal::File(f) => f.basename.clone(),
                other => to_string_val(other),
            });
            if let Some(d) = display.filter(|s| !s.is_empty()) {
                BaseVal::Str(format!("[[{target}|{d}]]"))
            } else {
                BaseVal::Str(format!("[[{target}]]"))
            }
        }
        "image" => BaseVal::Image(args.first().map(image_source).unwrap_or_default()),
        "icon" => BaseVal::Icon(args.first().map(to_string_val).unwrap_or_default()),
        "html" => BaseVal::Html(args.first().map(to_string_val).unwrap_or_default()),
        "escapeHTML" => BaseVal::Str(html_escape(
            &args.first().map(to_string_val).unwrap_or_default(),
        )),
        "file" => {
            let path = args.first().map(to_string_val).unwrap_or_default();
            if let Some(f) = lookup_file(env.file_lookup, &path) {
                BaseVal::File(f)
            } else {
                BaseVal::Null
            }
        }
        _ => BaseVal::Error(format!("Cannot find function \"{name}\"")),
    }
}

fn lookup_file(map: &HashMap<String, FileVal>, raw: &str) -> Option<FileVal> {
    let t = raw.trim();
    if t.is_empty() {
        return None;
    }
    let no_md = t.strip_suffix(".md").unwrap_or(t);
    map.get(t)
        .or_else(|| map.get(no_md))
        .or_else(|| map.get(&format!("{t}.md")))
        .cloned()
}

fn eval_method(target: BaseVal, name: &str, args: Vec<BaseVal>, env: &mut EvalEnv<'_>) -> BaseVal {
    if name == "toString" {
        return BaseVal::Str(to_string_val(&target));
    }
    if name == "isType" {
        let wanted = args
            .first()
            .map(to_string_val)
            .unwrap_or_default()
            .to_ascii_lowercase();
        let actual = match &target {
            BaseVal::Null => "null",
            BaseVal::Bool(_) => "boolean",
            BaseVal::Num(_) => "number",
            BaseVal::Str(_) | BaseVal::Tag(_) => "string",
            BaseVal::Date { .. } => "date",
            BaseVal::Duration { .. } => "duration",
            BaseVal::List(_) => "list",
            BaseVal::File(_) => "file",
            BaseVal::Object(_) | BaseVal::SelfObj(_, _) => "object",
            BaseVal::Url { .. } => "url",
            BaseVal::Html(_) | BaseVal::Image(_) | BaseVal::Icon(_) => "object",
            BaseVal::Error(_) => "error",
        };
        return BaseVal::Bool(actual == wanted);
    }

    match target {
        BaseVal::Null => {
            if name == "isEmpty" {
                BaseVal::Bool(true)
            } else {
                BaseVal::Null
            }
        }
        BaseVal::File(f) => match name {
            "hasTag" => {
                let matched = args.iter().any(|arg| {
                    let q = to_string_val(arg);
                    f.tags.iter().any(|t| tag_matches(t, &q))
                });
                BaseVal::Bool(matched)
            }
            "inFolder" => {
                let q = args
                    .first()
                    .map(to_string_val)
                    .unwrap_or_default()
                    .trim_matches('/')
                    .to_string();
                let folder = f.folder.trim_matches('/');
                let ok = if q.is_empty() {
                    folder.is_empty()
                } else {
                    folder == q || folder.starts_with(&format!("{q}/"))
                };
                BaseVal::Bool(ok)
            }
            "hasLink" => {
                let Some(arg) = args.first() else {
                    return BaseVal::Bool(false);
                };
                let (needle, self_path) = match arg {
                    BaseVal::File(other) => (
                        other
                            .path
                            .strip_suffix(".md")
                            .unwrap_or(&other.path)
                            .to_string(),
                        Some(other.path.as_str()),
                    ),
                    BaseVal::SelfObj(other, _) => (
                        other
                            .path
                            .strip_suffix(".md")
                            .unwrap_or(&other.path)
                            .to_string(),
                        Some(other.path.as_str()),
                    ),
                    other => (to_string_val(other), None),
                };
                let all_targets: Vec<String> =
                    f.links.iter().chain(f.embeds.iter()).cloned().collect();
                BaseVal::Bool(list_contains_link_target(&all_targets, &needle, self_path))
            }
            "hasProperty" => {
                let key = args.first().map(to_string_val).unwrap_or_default();
                let k = key.strip_prefix("note.").unwrap_or(&key);
                BaseVal::Bool(f.properties.contains_key(k))
            }
            "asLink" => {
                let display = args.first().map(to_string_val).unwrap_or_default();
                let target = f.path.strip_suffix(".md").unwrap_or(&f.path);
                if display.is_empty() {
                    BaseVal::Str(format!("[[{target}]]"))
                } else {
                    BaseVal::Str(format!("[[{target}|{display}]]"))
                }
            }
            _ => BaseVal::Null,
        },
        BaseVal::SelfObj(f, _) => eval_method(BaseVal::File(f), name, args, env),
        BaseVal::Str(s) | BaseVal::Tag(s) => match name {
            "contains" => {
                let q = args
                    .first()
                    .map(to_string_val)
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                BaseVal::Bool(s.to_ascii_lowercase().contains(&q))
            }
            "containsAll" => BaseVal::Bool(args.iter().all(|a| {
                s.to_ascii_lowercase()
                    .contains(&to_string_val(a).to_ascii_lowercase())
            })),
            "containsAny" => BaseVal::Bool(args.iter().any(|a| {
                s.to_ascii_lowercase()
                    .contains(&to_string_val(a).to_ascii_lowercase())
            })),
            "startsWith" => {
                BaseVal::Bool(s.starts_with(&args.first().map(to_string_val).unwrap_or_default()))
            }
            "endsWith" => {
                BaseVal::Bool(s.ends_with(&args.first().map(to_string_val).unwrap_or_default()))
            }
            "lower" => BaseVal::Str(s.to_lowercase()),
            "upper" => BaseVal::Str(s.to_uppercase()),
            "trim" => BaseVal::Str(s.trim().to_string()),
            "replace" => {
                let pat = args.first().map(to_string_val).unwrap_or_default();
                let rep = args.get(1).map(to_string_val).unwrap_or_default();
                BaseVal::Str(s.replace(&pat, &rep))
            }
            "slice" => {
                let chars: Vec<char> = s.chars().collect();
                let len = chars.len() as i64;
                let st = args.first().and_then(to_num).map(|n| n as i64).unwrap_or(0);
                let en = args
                    .get(1)
                    .and_then(to_num)
                    .map(|n| n as i64)
                    .unwrap_or(len);
                let clamp = |x: i64| -> usize {
                    if x < 0 {
                        (len + x).max(0) as usize
                    } else {
                        x.min(len) as usize
                    }
                };
                let a = clamp(st);
                let b = clamp(en);
                if a >= b {
                    BaseVal::Str(String::new())
                } else {
                    BaseVal::Str(chars[a..b].iter().collect())
                }
            }
            "split" => {
                let sep = args.first().map(to_string_val).unwrap_or_default();
                let parts: Vec<BaseVal> =
                    s.split(&sep).map(|p| BaseVal::Str(p.to_string())).collect();
                BaseVal::List(parts)
            }
            "isEmpty" => BaseVal::Bool(s.is_empty()),
            "repeat" => {
                let count = args
                    .first()
                    .and_then(to_num)
                    .map(|n| n.max(0.0) as usize)
                    .unwrap_or(0);
                BaseVal::Str(s.repeat(count))
            }
            "reverse" => BaseVal::Str(s.chars().rev().collect()),
            "title" => {
                let res = s
                    .split_whitespace()
                    .map(|w| {
                        let mut c = w.chars();
                        match c.next() {
                            Some(first) => {
                                format!("{}{}", first.to_uppercase(), c.as_str().to_lowercase())
                            }
                            None => String::new(),
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(" ");
                BaseVal::Str(res)
            }
            "asFile" => lookup_file(env.file_lookup, &s).map_or(BaseVal::Null, BaseVal::File),
            _ => BaseVal::Null,
        },
        BaseVal::Num(n) => match name {
            "toFixed" => {
                let d = args
                    .first()
                    .and_then(to_num)
                    .map(|x| x.clamp(0.0, 20.0) as usize)
                    .unwrap_or(0);
                BaseVal::Str(format!("{n:.d$}"))
            }
            "round" => {
                let d = args.first().and_then(to_num).map(|x| x as i32).unwrap_or(0);
                let f = 10f64.powi(d);
                BaseVal::Num((n * f).round() / f)
            }
            "floor" => BaseVal::Num(n.floor()),
            "ceil" => BaseVal::Num(n.ceil()),
            "abs" => BaseVal::Num(n.abs()),
            "isEmpty" => BaseVal::Bool(false),
            _ => BaseVal::Null,
        },
        BaseVal::Date { ms, .. } => {
            let dt = DateTime::from_timestamp_millis(ms)
                .unwrap_or_default()
                .with_timezone(&Local);
            match name {
                "year" => BaseVal::Num(dt.year() as f64),
                "month" => BaseVal::Num(dt.month() as f64),
                "day" => BaseVal::Num(dt.day() as f64),
                "date" => {
                    let mid = Local
                        .with_ymd_and_hms(dt.year(), dt.month(), dt.day(), 0, 0, 0)
                        .single()
                        .map_or(ms, |d| d.timestamp_millis());
                    BaseVal::Date {
                        ms: mid,
                        has_time: false,
                    }
                }
                "time" => BaseVal::Str(dt.format("%H:%M:%S").to_string()),
                "relative" => BaseVal::Str(relative_from_now(ms, env.now_ms, env.locale)),
                "format" => {
                    let fmt = args.first().map(to_string_val).unwrap_or_default();
                    let formatted = fmt
                        .replace("YYYY", &format!("{:04}", dt.year()))
                        .replace("MM", &format!("{:02}", dt.month()))
                        .replace("DD", &format!("{:02}", dt.day()))
                        .replace("HH", &format!("{:02}", dt.hour()))
                        .replace("mm", &format!("{:02}", dt.minute()))
                        .replace("ss", &format!("{:02}", dt.second()));
                    BaseVal::Str(formatted)
                }
                "isEmpty" => BaseVal::Bool(false),
                _ => BaseVal::Null,
            }
        }
        BaseVal::Duration { .. } => {
            if name == "isEmpty" {
                BaseVal::Bool(false)
            } else {
                BaseVal::Null
            }
        }
        BaseVal::List(arr) => match name {
            "count" => BaseVal::Num(arr.len() as f64),
            "isEmpty" => BaseVal::Bool(arr.is_empty()),
            "join" => {
                let sep = args
                    .first()
                    .map(to_string_val)
                    .unwrap_or_else(|| ",".into());
                BaseVal::Str(arr.iter().map(to_string_val).collect::<Vec<_>>().join(&sep))
            }
            "reverse" => {
                let mut rev = arr;
                rev.reverse();
                BaseVal::List(rev)
            }
            "flat" => {
                let mut flat = Vec::new();
                for item in arr {
                    match item {
                        BaseVal::List(inner) => flat.extend(inner),
                        other => flat.push(other),
                    }
                }
                BaseVal::List(flat)
            }
            "unique" => {
                let mut seen = HashSet::new();
                let mut uniq = Vec::new();
                for item in arr {
                    if seen.insert(to_string_val(&item)) {
                        uniq.push(item);
                    }
                }
                BaseVal::List(uniq)
            }
            "contains" => {
                let Some(arg) = args.first() else {
                    return BaseVal::Bool(false);
                };
                if arr.iter().any(|x| matches!(x, BaseVal::Tag(_))) {
                    let q = to_string_val(arg);
                    return BaseVal::Bool(arr.iter().any(|x| tag_matches(&to_string_val(x), &q)));
                }
                BaseVal::Bool(arr.iter().any(|x| loose_eq(x, arg)))
            }
            "containsAll" => BaseVal::Bool(args.iter().all(|arg| {
                if arr.iter().any(|x| matches!(x, BaseVal::Tag(_))) {
                    let q = to_string_val(arg);
                    arr.iter().any(|x| tag_matches(&to_string_val(x), &q))
                } else {
                    arr.iter().any(|x| loose_eq(x, arg))
                }
            })),
            "containsAny" => BaseVal::Bool(args.iter().any(|arg| {
                if arr.iter().any(|x| matches!(x, BaseVal::Tag(_))) {
                    let q = to_string_val(arg);
                    arr.iter().any(|x| tag_matches(&to_string_val(x), &q))
                } else {
                    arr.iter().any(|x| loose_eq(x, arg))
                }
            })),
            "sum" => {
                let sum: f64 = arr
                    .iter()
                    .filter(|v| !matches!(v, BaseVal::Str(_) | BaseVal::Bool(_)))
                    .filter_map(to_num)
                    .sum();
                BaseVal::Num(sum)
            }
            "mean" => {
                let nums: Vec<f64> = arr
                    .iter()
                    .filter(|v| !matches!(v, BaseVal::Str(_) | BaseVal::Bool(_)))
                    .filter_map(to_num)
                    .collect();
                if nums.is_empty() {
                    BaseVal::Null
                } else {
                    BaseVal::Num(nums.iter().sum::<f64>() / nums.len() as f64)
                }
            }
            _ => BaseVal::Null,
        },
        BaseVal::Object(map) => match name {
            "isEmpty" => BaseVal::Bool(map.is_empty()),
            "keys" => BaseVal::List(map.keys().cloned().map(BaseVal::Str).collect()),
            "values" => BaseVal::List(map.values().cloned().collect()),
            _ => BaseVal::Null,
        },
        _ => BaseVal::Null,
    }
}

fn eval_ast(ast: &Ast, env: &mut EvalEnv<'_>) -> BaseVal {
    match ast {
        Ast::Num(n) => BaseVal::Num(*n),
        Ast::Str(s) => BaseVal::Str(s.clone()),
        Ast::Bool(b) => BaseVal::Bool(*b),
        Ast::Null => BaseVal::Null,
        Ast::List(items) => BaseVal::List(items.iter().map(|a| eval_ast(a, env)).collect()),
        Ast::Ident(name) => match name.as_str() {
            "this" => env
                .self_ctx
                .map(|(f, p)| BaseVal::SelfObj(f.clone(), p.clone()))
                .unwrap_or_else(|| BaseVal::Object(BTreeMap::new())),
            "file" => BaseVal::File(env.file.clone()),
            "note" => BaseVal::Object(env.file.properties.clone()),
            "formula" => {
                let names = env.formulas.keys().cloned().collect::<Vec<_>>();
                let mut m = BTreeMap::new();
                for k in names {
                    m.insert(k.clone(), eval_formula(&k, env));
                }
                BaseVal::Object(m)
            }
            "value" => env.lambda_val.clone().unwrap_or(BaseVal::Null),
            "index" => env
                .lambda_idx
                .map(|i| BaseVal::Num(i as f64))
                .unwrap_or(BaseVal::Null),
            "acc" => env.lambda_acc.clone().unwrap_or(BaseVal::Null),
            "values" => env
                .values
                .map(|v| BaseVal::List(v.to_vec()))
                .unwrap_or(BaseVal::Null),
            other => env
                .file
                .properties
                .get(other)
                .cloned()
                .map(coerce_date_string)
                .unwrap_or(BaseVal::Null),
        },
        Ast::Member(obj, prop) => {
            if let Ast::Ident(root) = obj.as_ref()
                && root == "formula"
            {
                return eval_formula(prop, env);
            }
            let target = eval_ast(obj, env);
            resolve_member(target, prop)
        }
        Ast::Index(obj, idx) => {
            let target = eval_ast(obj, env);
            let index = eval_ast(idx, env);
            match target {
                BaseVal::List(arr) => to_num(&index)
                    .map(|n| n as usize)
                    .and_then(|i| arr.get(i).cloned())
                    .unwrap_or(BaseVal::Null),
                BaseVal::Object(map) | BaseVal::SelfObj(_, map) => map
                    .get(&to_string_val(&index))
                    .cloned()
                    .map(coerce_date_string)
                    .unwrap_or(BaseVal::Null),
                BaseVal::Str(s) => to_num(&index)
                    .and_then(|n| s.chars().nth(n as usize))
                    .map(|c| BaseVal::Str(c.to_string()))
                    .unwrap_or(BaseVal::Null),
                _ => BaseVal::Null,
            }
        }
        Ast::Unary(op, inner) => {
            let v = eval_ast(inner, env);
            match op {
                '!' => BaseVal::Bool(!is_truthy(&v)),
                '-' => to_num(&v)
                    .map(|n| BaseVal::Num(-n))
                    .unwrap_or(BaseVal::Null),
                _ => BaseVal::Null,
            }
        }
        Ast::Binary(op, l_ast, r_ast) => {
            if op == "&&" {
                let l = eval_ast(l_ast, env);
                return if !is_truthy(&l) {
                    BaseVal::Bool(false)
                } else {
                    BaseVal::Bool(is_truthy(&eval_ast(r_ast, env)))
                };
            }
            if op == "||" {
                let l = eval_ast(l_ast, env);
                return if is_truthy(&l) {
                    BaseVal::Bool(true)
                } else {
                    BaseVal::Bool(is_truthy(&eval_ast(r_ast, env)))
                };
            }
            let l = eval_ast(l_ast, env);
            let r = eval_ast(r_ast, env);
            eval_binary(op, l, r)
        }
        Ast::Call(callee, args_ast) => match callee.as_ref() {
            Ast::Ident(name) => {
                let args = args_ast.iter().map(|a| eval_ast(a, env)).collect();
                eval_global(name, args, env)
            }
            Ast::Member(target_ast, method) => {
                let target = eval_ast(target_ast, env);
                if let BaseVal::List(ref arr) = target
                    && matches!(
                        method.as_str(),
                        "filter" | "map" | "flatMap" | "find" | "some" | "every" | "reduce"
                    )
                    && let Some(body_ast) = args_ast.first()
                {
                    return eval_lazy_list_method(method, arr, body_ast, args_ast.get(1), env);
                }
                let args = args_ast.iter().map(|a| eval_ast(a, env)).collect();
                eval_method(target, method, args, env)
            }
            _ => BaseVal::Null,
        },
    }
}

fn eval_lazy_list_method(
    method: &str,
    arr: &[BaseVal],
    body: &Ast,
    init_ast: Option<&Ast>,
    env: &mut EvalEnv<'_>,
) -> BaseVal {
    let saved_val = env.lambda_val.take();
    let saved_idx = env.lambda_idx.take();
    let saved_acc = env.lambda_acc.take();

    let res = match method {
        "filter" => {
            let mut out = Vec::new();
            for (idx, item) in arr.iter().enumerate() {
                env.lambda_val = Some(item.clone());
                env.lambda_idx = Some(idx);
                if is_truthy(&eval_ast(body, env)) {
                    out.push(item.clone());
                }
            }
            BaseVal::List(out)
        }
        "map" => {
            let mut out = Vec::with_capacity(arr.len());
            for (idx, item) in arr.iter().enumerate() {
                env.lambda_val = Some(item.clone());
                env.lambda_idx = Some(idx);
                out.push(eval_ast(body, env));
            }
            BaseVal::List(out)
        }
        "flatMap" => {
            let mut out = Vec::new();
            for (idx, item) in arr.iter().enumerate() {
                env.lambda_val = Some(item.clone());
                env.lambda_idx = Some(idx);
                match eval_ast(body, env) {
                    BaseVal::List(sub) => out.extend(sub),
                    other => out.push(other),
                }
            }
            BaseVal::List(out)
        }
        "find" => {
            let mut found = BaseVal::Null;
            for (idx, item) in arr.iter().enumerate() {
                env.lambda_val = Some(item.clone());
                env.lambda_idx = Some(idx);
                if is_truthy(&eval_ast(body, env)) {
                    found = item.clone();
                    break;
                }
            }
            found
        }
        "some" => {
            let mut ok = false;
            for (idx, item) in arr.iter().enumerate() {
                env.lambda_val = Some(item.clone());
                env.lambda_idx = Some(idx);
                if is_truthy(&eval_ast(body, env)) {
                    ok = true;
                    break;
                }
            }
            BaseVal::Bool(ok)
        }
        "every" => {
            let mut ok = true;
            for (idx, item) in arr.iter().enumerate() {
                env.lambda_val = Some(item.clone());
                env.lambda_idx = Some(idx);
                if !is_truthy(&eval_ast(body, env)) {
                    ok = false;
                    break;
                }
            }
            BaseVal::Bool(ok)
        }
        "reduce" => {
            let mut acc = init_ast.map(|a| eval_ast(a, env)).unwrap_or(BaseVal::Null);
            for (idx, item) in arr.iter().enumerate() {
                env.lambda_val = Some(item.clone());
                env.lambda_idx = Some(idx);
                env.lambda_acc = Some(acc);
                acc = eval_ast(body, env);
            }
            acc
        }
        _ => BaseVal::Null,
    };

    env.lambda_val = saved_val;
    env.lambda_idx = saved_idx;
    env.lambda_acc = saved_acc;
    res
}

fn eval_binary(op: &str, l: BaseVal, r: BaseVal) -> BaseVal {
    if matches!(op, ">" | "<" | ">=" | "<=")
        && (matches!(l, BaseVal::Null) || matches!(r, BaseVal::Null))
    {
        return BaseVal::Null;
    }
    match op {
        "+" => match (l, r) {
            (BaseVal::List(mut a), BaseVal::List(b)) => {
                a.extend(b);
                BaseVal::List(a)
            }
            (BaseVal::Str(a), b) => BaseVal::Str(format!("{a}{}", to_string_val(&b))),
            (a, BaseVal::Str(b)) => BaseVal::Str(format!("{}{b}", to_string_val(&a))),
            (a, b) => match (to_num(&a), to_num(&b)) {
                (Some(x), Some(y)) => BaseVal::Num(x + y),
                _ => BaseVal::Null,
            },
        },
        "-" => match (l, r) {
            (BaseVal::Date { ms: x, .. }, BaseVal::Date { ms: y, .. }) => BaseVal::Duration {
                months: 0.0,
                days: 0.0,
                ms: (x - y) as f64,
            },
            (a, b) => match (to_num(&a), to_num(&b)) {
                (Some(x), Some(y)) => BaseVal::Num(x - y),
                _ => BaseVal::Null,
            },
        },
        "*" => match (to_num(&l), to_num(&r)) {
            (Some(x), Some(y)) => BaseVal::Num(x * y),
            _ => BaseVal::Null,
        },
        "/" => match (to_num(&l), to_num(&r)) {
            (Some(x), Some(y)) => BaseVal::Num(x / y),
            _ => BaseVal::Null,
        },
        "%" => match (to_num(&l), to_num(&r)) {
            (Some(x), Some(y)) => BaseVal::Num(x % y),
            _ => BaseVal::Null,
        },
        "==" => BaseVal::Bool(loose_eq(&l, &r)),
        "!=" => BaseVal::Bool(!loose_eq(&l, &r)),
        ">" | "<" | ">=" | "<=" => {
            let cmp = if let (BaseVal::Date { ms: x, .. }, BaseVal::Date { ms: y, .. }) = (&l, &r) {
                x.cmp(y)
            } else if !matches!(l, BaseVal::Str(_)) || !matches!(r, BaseVal::Str(_)) {
                if let (Some(x), Some(y)) = (to_num(&l), to_num(&r)) {
                    x.total_cmp(&y)
                } else {
                    to_string_val(&l).cmp(&to_string_val(&r))
                }
            } else {
                to_string_val(&l).cmp(&to_string_val(&r))
            };
            let ok = match op {
                ">" => cmp.is_gt(),
                "<" => cmp.is_lt(),
                ">=" => cmp.is_ge(),
                "<=" => cmp.is_le(),
                _ => false,
            };
            BaseVal::Bool(ok)
        }
        _ => BaseVal::Null,
    }
}

fn eval_expr(expr: &str, env: &mut EvalEnv<'_>) -> BaseVal {
    let Ok(toks) = lex_expr(expr) else {
        return BaseVal::Error("Invalid expression".into());
    };
    let mut parser = Parser { toks, pos: 0 };
    match parser.parse(0) {
        Ok(ast) => eval_ast(&ast, env),
        Err(e) => BaseVal::Error(e),
    }
}

fn eval_formula(name: &str, env: &mut EvalEnv<'_>) -> BaseVal {
    if let Some(cached) = env.formula_cache.get(name) {
        return cached.clone();
    }
    if env.formula_stack.contains(name) {
        return BaseVal::Error("Infinite loop detected in formula".into());
    }
    let Some(expr) = env.formulas.get(name).cloned() else {
        return BaseVal::Null;
    };
    env.formula_stack.insert(name.to_string());
    let val = eval_expr(&expr, env);
    env.formula_stack.remove(name);
    env.formula_cache.insert(name.to_string(), val.clone());
    val
}

fn eval_filter(node: Option<&FilterNode>, env: &mut EvalEnv<'_>) -> bool {
    let Some(n) = node else {
        return true;
    };
    match n {
        FilterNode::Expr(expr) => {
            let val = eval_expr(expr, env);
            !matches!(val, BaseVal::Error(_)) && is_truthy(&val)
        }
        FilterNode::And(items) => items.iter().all(|c| eval_filter(Some(c), env)),
        FilterNode::Or(items) => items.iter().any(|c| eval_filter(Some(c), env)),
        FilterNode::Not(items) => !items.iter().any(|c| eval_filter(Some(c), env)),
    }
}

// ---------- Entry resolution, sorting, grouping & rendering ----------

#[derive(Clone, Debug)]
struct ResolvedEntry {
    slug: String,
    title: String,
    file: FileVal,
    formulas: BTreeMap<String, BaseVal>,
}

fn resolve_entry_col(col: &str, entry: &ResolvedEntry) -> BaseVal {
    let t = col.trim();
    if let Some(rest) = t.strip_prefix("file.") {
        let mut p = rest;
        while let Some(sub) = p.strip_prefix("file.") {
            p = sub;
        }
        return file_prop(&entry.file, p);
    }
    if let Some(rest) = t.strip_prefix("formula.") {
        return entry.formulas.get(rest).cloned().unwrap_or(BaseVal::Null);
    }
    let key = t.strip_prefix("note.").unwrap_or(t);
    entry
        .file
        .properties
        .get(key)
        .cloned()
        .unwrap_or(BaseVal::Null)
}

fn is_empty_val(v: &BaseVal) -> bool {
    match v {
        BaseVal::Null => true,
        BaseVal::Str(s) => s.is_empty(),
        BaseVal::List(l) => l.is_empty(),
        _ => false,
    }
}

fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    let ac: Vec<char> = a.chars().collect();
    let bc: Vec<char> = b.chars().collect();
    let (mut i, mut j) = (0, 0);
    while i < ac.len() && j < bc.len() {
        if ac[i].is_ascii_digit() && bc[j].is_ascii_digit() {
            let (i0, j0) = (i, j);
            while i < ac.len() && ac[i].is_ascii_digit() {
                i += 1;
            }
            while j < bc.len() && bc[j].is_ascii_digit() {
                j += 1;
            }
            let na: u64 = ac[i0..i].iter().collect::<String>().parse().unwrap_or(0);
            let nb: u64 = bc[j0..j].iter().collect::<String>().parse().unwrap_or(0);
            match na.cmp(&nb) {
                std::cmp::Ordering::Equal => {}
                ord => return ord,
            }
        } else {
            let la = ac[i].to_lowercase().to_string();
            let lb = bc[j].to_lowercase().to_string();
            match la.cmp(&lb) {
                std::cmp::Ordering::Equal => {
                    i += 1;
                    j += 1;
                }
                ord => return ord,
            }
        }
    }
    ac.len().cmp(&bc.len())
}

fn compare_for_sort(a: &BaseVal, b: &BaseVal) -> std::cmp::Ordering {
    match (a, b) {
        (BaseVal::Num(x), BaseVal::Num(y)) => x.total_cmp(y),
        (BaseVal::Date { ms: x, .. }, BaseVal::Date { ms: y, .. }) => x.cmp(y),
        _ => natural_cmp(&to_string_val(a), &to_string_val(b)),
    }
}

fn resolve_bases_entries(
    data: &BasesData,
    view: Option<&BasesView>,
    ctx: &BasesRenderContext<'_>,
) -> (Vec<ResolvedEntry>, usize) {
    let mut lookup = HashMap::new();
    let mut file_vals = Vec::with_capacity(ctx.files.len());
    for rec in ctx.files {
        let fv = FileVal::from_record(rec);
        if !rec.unlisted {
            lookup.insert(rec.path.clone(), fv.clone());
            if let Some(no_md) = rec.path.strip_suffix(".md") {
                lookup.insert(no_md.to_string(), fv.clone());
            }
            lookup.entry(rec.slug.clone()).or_insert_with(|| fv.clone());
            lookup
                .entry(rec.basename.clone())
                .or_insert_with(|| fv.clone());
        }
        file_vals.push((rec, fv));
    }

    let owner_pair = ctx
        .files
        .iter()
        .zip(file_vals.iter())
        .find(|(r, _)| r.slug == ctx.owner_slug)
        .map(|(_, (_, fv))| (fv, &fv.properties));

    // Obsidian lists attachments in every base. Published bases would then gain rows
    // that their authors never saw here, so the base has to select by file type.
    let attachments = [data.filters.as_ref(), view.and_then(|v| v.filters.as_ref())]
        .into_iter()
        .flatten()
        .any(|filter| filter.reads("file.ext"));
    let mut entries = Vec::new();
    for (rec, fv) in &file_vals {
        if rec.unlisted || (rec.is_attachment && !attachments) {
            continue;
        }
        let mut env = EvalEnv {
            file: fv,
            self_ctx: owner_pair,
            formulas: &data.formulas,
            formula_cache: BTreeMap::new(),
            formula_stack: HashSet::new(),
            file_lookup: &lookup,
            locale: ctx.locale,
            now_ms: ctx.now_ms,
            values: None,
            lambda_val: None,
            lambda_idx: None,
            lambda_acc: None,
        };
        for name in &data.formula_order {
            eval_formula(name, &mut env);
        }
        if !eval_filter(data.filters.as_ref(), &mut env) {
            continue;
        }
        if let Some(vf) = view.and_then(|v| v.filters.as_ref())
            && !eval_filter(Some(vf), &mut env)
        {
            continue;
        }
        let title = fv
            .properties
            .get("title")
            .and_then(|v| match v {
                BaseVal::Str(s) if !s.is_empty() => Some(s.clone()),
                _ => None,
            })
            .unwrap_or_else(|| {
                if !rec.basename.is_empty() {
                    rec.basename.clone()
                } else {
                    rec.title.clone()
                }
            });
        entries.push(ResolvedEntry {
            slug: rec.slug.clone(),
            title,
            file: fv.clone(),
            formulas: env.formula_cache,
        });
    }

    let total = entries.len();
    let mut sort_keys = Vec::new();
    if let Some(v) = view {
        if !v.sort.is_empty() {
            sort_keys.extend(v.sort.clone());
        } else if let Some(gb) = &v.group_by {
            sort_keys.push(SortEntry {
                property: gb.property.clone(),
                descending: gb.descending,
            });
        }
    }
    sort_keys.push(SortEntry {
        property: "file.name".into(),
        descending: false,
    });
    sort_keys.push(SortEntry {
        property: "file.path".into(),
        descending: false,
    });

    entries.sort_by(|a, b| {
        for key in &sort_keys {
            let va = resolve_entry_col(&key.property, a);
            let vb = resolve_entry_col(&key.property, b);
            let ea = is_empty_val(&va);
            let eb = is_empty_val(&vb);
            if ea || eb {
                if ea != eb {
                    return if ea {
                        std::cmp::Ordering::Greater
                    } else {
                        std::cmp::Ordering::Less
                    };
                }
                continue;
            }
            let ord = compare_for_sort(&va, &vb);
            if ord != std::cmp::Ordering::Equal {
                return if key.descending { ord.reverse() } else { ord };
            }
        }
        std::cmp::Ordering::Equal
    });

    if let Some(lim) = view.and_then(|v| v.limit)
        && entries.len() > lim
    {
        entries.truncate(lim);
    }
    (entries, total)
}

fn format_data_value(val: &BaseVal) -> String {
    match val {
        BaseVal::Null => String::new(),
        BaseVal::Duration { months, days, ms } => {
            format!("{}", duration_total_ms(*months, *days, *ms))
        }
        BaseVal::Error(_) => String::new(),
        BaseVal::Date { ms, .. } => date_iso_utc(*ms),
        BaseVal::List(l) => l.iter().map(to_string_val).collect::<Vec<_>>().join(", "),
        other => to_string_val(other),
    }
}

fn is_note_property(col: &str) -> bool {
    !(col.starts_with("formula.") || col.starts_with("file.") || col.starts_with("this."))
}

fn is_tag_property(col: &str) -> bool {
    matches!(col, "tags" | "note.tags" | "file.tags")
}

fn qualified_col(col: &str) -> String {
    if col.starts_with("note.")
        || col.starts_with("file.")
        || col.starts_with("formula.")
        || col.starts_with("this.")
    {
        col.to_string()
    } else {
        format!("note.{col}")
    }
}

fn get_column_label(col: &str, data: &BasesData) -> String {
    // Obsidian writes renamed note properties under note.* even when the view uses a bare key.
    let qualified = qualified_col(col);
    let bare = qualified.strip_prefix("note.");
    let display_name = data
        .properties
        .get(&qualified)
        .and_then(|cfg| cfg.display_name.as_ref())
        .or_else(|| {
            bare.and_then(|key| data.properties.get(key))
                .and_then(|cfg| cfg.display_name.as_ref())
        });
    if let Some(name) = display_name {
        return name.clone();
    }
    if let Some(rest) = col.strip_prefix("file.") {
        return format!("file {rest}");
    }
    col.strip_prefix("note.")
        .or_else(|| col.strip_prefix("formula."))
        .unwrap_or(col)
        .to_string()
}

fn get_columns(view: &BasesView, data: &BasesData, entries: &[ResolvedEntry]) -> Vec<String> {
    if let Some(order) = &view.order
        && !order.is_empty()
    {
        return order.clone();
    }
    let mut cols = vec!["file.name".to_string()];
    if !data.property_order.is_empty() {
        for k in &data.property_order {
            if !cols.contains(k) {
                cols.push(k.clone());
            }
        }
    } else if let Some(first) = entries.first() {
        for k in first.file.properties.keys() {
            if !cols.contains(k) {
                cols.push(k.clone());
            }
        }
    }
    cols
}

fn xform_link(cur_slug: &str, target: &str, strategy: &str, all_slugs: &[String]) -> String {
    transform_link(
        cur_slug.to_string(),
        target.to_string(),
        strategy.to_string(),
        all_slugs.to_vec(),
    )
    .unwrap_or_else(|_| target.to_string())
}

fn target_slug_for_href(href: &str, page_slug: &str) -> Option<String> {
    if href.starts_with("http://") || href.starts_with("https://") || href.starts_with('#') {
        return None;
    }
    let clean_base = page_slug.trim_start_matches('/');
    let mut base_segs: Vec<&str> = clean_base.split('/').collect();
    if !base_segs.is_empty() {
        base_segs.pop();
    }
    let path_only = href.split(['?', '#']).next().unwrap_or(href);
    let mut segs: Vec<String> = if path_only.starts_with('/') {
        Vec::new()
    } else {
        base_segs
            .into_iter()
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect()
    };
    for part in path_only.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                segs.pop();
            }
            other => segs.push(other.to_string()),
        }
    }
    let mut joined = segs.join("/");
    if path_only.ends_with('/') && !joined.is_empty() {
        joined.push_str("/index");
    } else if joined.is_empty() {
        joined = "index".into();
    }
    Some(joined)
}

fn render_external_link_html(
    href: &str,
    display: Option<&str>,
    ctx: &BasesRenderContext<'_>,
) -> String {
    let target_attr = if ctx.open_links_in_new_tab {
        r#" target="_blank""#
    } else {
        ""
    };
    let icon = if ctx.external_link_icon {
        r#"<svg aria-hidden="true" class="external-icon" style="max-width:0.8em;max-height:0.8em;" viewBox="0 0 512 512"><path d="M320 0H288V64h32 82.7L201.4 265.4 178.7 288 224 333.3l22.6-22.6L448 109.3V192v32h64V192 32 0H480 320zM32 32H0V64 480v32H32 456h32V480 352 320H424v32 96H64V96h96 32V32H160 32z"></path></svg>"#
    } else {
        ""
    };
    format!(
        r#"<a href="{}" class="external external-link"{target_attr} rel="noopener noreferrer">{}{icon}</a>"#,
        html_escape(href),
        html_escape(display.filter(|s| !s.is_empty()).unwrap_or(href))
    )
}

fn render_text_with_links(text: &str, ctx: &BasesRenderContext<'_>) -> String {
    let trimmed = text.trim();
    if (trimmed.starts_with("http://") || trimmed.starts_with("https://"))
        && !trimmed.contains(char::is_whitespace)
        && !trimmed.contains('<')
        && !trimmed.contains('>')
    {
        return render_external_link_html(trimmed, None, ctx);
    }
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find("[[") {
        out.push_str(&html_escape(&rest[..start]));
        let after = &rest[start + 2..];
        if let Some(end) = after.find("]]") {
            let inner = &after[..end];
            let (raw_target, alias) = inner
                .split_once('|')
                .map(|(t, d)| (t.trim(), Some(d)))
                .unwrap_or((inner.trim(), None));
            let href = xform_link(
                ctx.page_slug,
                raw_target,
                ctx.link_resolution,
                ctx.all_slugs,
            );
            let data_slug = target_slug_for_href(&href, ctx.page_slug);
            let broken = data_slug.as_ref().is_some_and(|ds| {
                !ctx.all_slugs
                    .iter()
                    .any(|s| s == ds || s == &format!("{ds}/index"))
            });
            let cls = if broken {
                "internal internal-link broken"
            } else {
                "internal internal-link"
            };
            let slug_attr = data_slug
                .map(|ds| format!(r#" data-slug="{}""#, html_escape(&ds)))
                .unwrap_or_default();
            let disp = alias.map(str::to_string).unwrap_or_else(|| {
                if let Some((f, sub)) = raw_target.split_once('#') {
                    let sub_fmt: String = sub
                        .split('#')
                        .filter(|s| !s.is_empty())
                        .collect::<Vec<_>>()
                        .join(" > ");
                    if f.is_empty() {
                        sub_fmt
                    } else {
                        format!("{f} > {sub_fmt}")
                    }
                } else {
                    raw_target.to_string()
                }
            });
            let _ = write!(
                out,
                r#"<a href="{}" class="{cls}"{slug_attr}>{}</a>"#,
                html_escape(&href),
                html_escape(&disp)
            );
            rest = &after[end + 2..];
        } else {
            out.push_str("[[");
            rest = after;
        }
    }
    out.push_str(&html_escape(rest));
    out
}

fn render_tag_html(tag: &str, ctx: &BasesRenderContext<'_>) -> String {
    let name = tag.trim_start_matches('#');
    let slug_part: String = name
        .split('/')
        .map(|part| slugify_path(part).trim_matches('-').to_string())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("/");
    let target = format!("tags/{slug_part}");
    let href = xform_link(ctx.page_slug, &target, "absolute", ctx.all_slugs);
    let valid = !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '/'));
    let exists = ctx.all_slugs.iter().any(|s| s == &target);
    if !valid || !ctx.tag_pages || !exists {
        format!(r#"<span class="tag-link">{}</span>"#, html_escape(name))
    } else {
        format!(
            r#"<a href="{}" class="internal tag-link" data-slug="{}">{}</a>"#,
            html_escape(&href),
            html_escape(&target),
            html_escape(name)
        )
    }
}

fn render_cell_value(raw: BaseVal, ctx: &BasesRenderContext<'_>, col: Option<&str>) -> String {
    let val = if col.is_some_and(is_tag_property) {
        match raw {
            BaseVal::List(arr) => BaseVal::List(
                arr.into_iter()
                    .map(|x| match x {
                        BaseVal::Str(s) if !s.trim().is_empty() => BaseVal::Tag(with_hash(&s)),
                        other => other,
                    })
                    .collect(),
            ),
            BaseVal::Str(s) if !s.trim().is_empty() => BaseVal::Tag(with_hash(&s)),
            other => other,
        }
    } else if col.is_some_and(is_note_property) {
        coerce_date_string(raw)
    } else {
        raw
    };

    match val {
        BaseVal::Null => r#"<span class="bases-empty-value"></span>"#.into(),
        BaseVal::Error(msg) => format!(
            r#"<span class="bases-formula-error" title="{}"><span class="bases-formula-error-icon" aria-hidden="true"></span><span class="bases-formula-error-message">{}</span></span>"#,
            html_escape(&msg),
            html_escape(&msg)
        ),
        BaseVal::Url { url, display } => render_external_link_html(&url, display.as_deref(), ctx),
        BaseVal::Html(h) => format!(r#"<span class="bases-html">{h}</span>"#),
        BaseVal::Image(raw_src) => {
            let src = resolve_image_src(&raw_src, ctx).0;
            if src.is_empty() {
                return r#"<span class="bases-empty-value"></span>"#.into();
            }
            let lazy = if ctx.lazy_load {
                r#" loading="lazy""#
            } else {
                ""
            };
            format!(
                r#"<img class="bases-image" src="{}" alt=""{lazy}>"#,
                html_escape(&src)
            )
        }
        BaseVal::Icon(name) => format!(
            r#"<span class="bases-icon lucide lucide-{}"></span>"#,
            html_escape(&name)
        ),
        BaseVal::Tag(tag) => render_tag_html(&tag, ctx),
        BaseVal::Duration { months, days, ms } => format!(
            r#"<span class="bases-duration">{}</span>"#,
            html_escape(&humanize_duration(months, days, ms, ctx.locale))
        ),
        BaseVal::Date { ms, has_time } => format!(
            r#"<time class="bases-date" datetime="{}">{}</time>"#,
            html_escape(&date_iso_utc(ms)),
            html_escape(&display_date_locale(ms, has_time, ctx.locale))
        ),
        BaseVal::Bool(b) => {
            let label = col
                .map(|c| {
                    c.strip_prefix("note.")
                        .or_else(|| c.strip_prefix("file."))
                        .or_else(|| c.strip_prefix("formula."))
                        .unwrap_or(c)
                })
                .unwrap_or(if b { "true" } else { "false" });
            let checked = if b { " checked" } else { "" };
            format!(
                r#"<input type="checkbox"{checked} disabled aria-label="{}">"#,
                html_escape(label)
            )
        }
        BaseVal::Num(n) => {
            let shown = if n == f64::INFINITY {
                "∞".into()
            } else if n == f64::NEG_INFINITY {
                "-∞".into()
            } else if n.fract() == 0.0 && n.abs() < 1e15 {
                format!("{}", n as i64)
            } else {
                n.to_string()
            };
            format!(r#"<span class="bases-number">{shown}</span>"#)
        }
        BaseVal::Str(s) => format!(
            r#"<span class="bases-text">{}</span>"#,
            render_text_with_links(&s, ctx)
        ),
        BaseVal::List(arr) => {
            let mut inner = String::new();
            for (idx, item) in arr.into_iter().enumerate() {
                if idx > 0 {
                    inner.push_str(r#"<span class="bases-separator">, </span>"#);
                }
                inner.push_str(&render_cell_value(item, ctx, None));
            }
            format!(r#"<span class="bases-list">{inner}</span>"#)
        }
        BaseVal::SelfObj(f, _) => render_cell_value(BaseVal::File(f), ctx, None),
        BaseVal::File(f) => {
            let target = f.path.strip_suffix(".md").unwrap_or(&f.path);
            let href = xform_link(
                ctx.page_slug,
                &slugify_path(target),
                ctx.link_resolution,
                ctx.all_slugs,
            );
            let slug_attr = target_slug_for_href(&href, ctx.page_slug)
                .map(|ds| format!(r#" data-slug="{}""#, html_escape(&ds)))
                .unwrap_or_default();
            let disp = if f.name.is_empty() {
                &f.basename
            } else {
                &f.name
            };
            format!(
                r#"<a href="{}" class="internal internal-link"{slug_attr}>{}</a>"#,
                html_escape(&href),
                html_escape(disp)
            )
        }
        BaseVal::Object(_) => "<code>{}</code>".into(),
    }
}

fn image_source(value: &BaseVal) -> String {
    match value {
        BaseVal::File(f) => f.path.clone(),
        other => to_string_val(other),
    }
}

fn resolve_image_src(raw: &str, ctx: &BasesRenderContext<'_>) -> (String, bool) {
    let t = raw.trim();
    if t.is_empty() {
        return (String::new(), false);
    }
    if t.starts_with('#')
        && matches!(t.len(), 4 | 7)
        && t[1..].bytes().all(|b| b.is_ascii_hexdigit())
    {
        return (t.to_string(), true);
    }
    let target = parse_wikilink_simple(t).unwrap_or(t);
    let external = target.starts_with("//") || target.contains(':');
    if !external && media_tag(target) != Some("img") && !target.ends_with(".ico") {
        return (String::new(), false);
    }
    if parse_wikilink_simple(t).is_none()
        && (t.starts_with("http://")
            || t.starts_with("https://")
            || t.starts_with("data:")
            || t.starts_with('/'))
    {
        return (t.to_string(), false);
    }
    let resolved = xform_link(ctx.page_slug, target, ctx.link_resolution, ctx.all_slugs);
    (resolved, false)
}

struct EntryGroup {
    label: String,
    is_empty: bool,
    value: Option<BaseVal>,
    entries: Vec<ResolvedEntry>,
}

fn group_entries(
    entries: &[ResolvedEntry],
    view: &BasesView,
    prop_override: Option<&str>,
    empty_first: bool,
) -> Option<Vec<EntryGroup>> {
    let prop = prop_override.or_else(|| view.group_by.as_ref().map(|g| g.property.as_str()))?;
    let mut order_keys = Vec::new();
    let mut map: HashMap<String, EntryGroup> = HashMap::new();
    let mut empty_group: Option<EntryGroup> = None;

    for e in entries {
        let v = resolve_entry_col(prop, e);
        let label = if is_empty_val(&v) {
            String::new()
        } else {
            format_data_value(&v)
        };
        if label.is_empty() {
            empty_group
                .get_or_insert_with(|| EntryGroup {
                    label: "None".into(),
                    is_empty: true,
                    value: None,
                    entries: Vec::new(),
                })
                .entries
                .push(e.clone());
            continue;
        }
        if !map.contains_key(&label) {
            order_keys.push(label.clone());
            map.insert(
                label.clone(),
                EntryGroup {
                    label: label.clone(),
                    is_empty: false,
                    value: Some(v),
                    entries: Vec::new(),
                },
            );
        }
        map.get_mut(&label).unwrap().entries.push(e.clone());
    }

    if let Some(go) = &view.group_order
        && !go.is_empty()
    {
        let mut out = Vec::new();
        for wanted in go {
            match wanted {
                None => {
                    if let Some(eg) = empty_group.take() {
                        out.push(eg);
                    }
                }
                Some(w) => {
                    let lbl = format_data_value(&json_to_base_val(w));
                    if let Some(g) = map.remove(&lbl) {
                        out.push(g);
                    }
                }
            }
        }
        return Some(out);
    }

    let mut out: Vec<EntryGroup> = order_keys
        .into_iter()
        .filter_map(|k| map.remove(&k))
        .collect();
    if let Some(eg) = empty_group {
        if empty_first {
            out.insert(0, eg);
        } else {
            out.push(eg);
        }
    }
    Some(out)
}

fn render_group_label_html(
    g: &EntryGroup,
    ctx: &BasesRenderContext<'_>,
    prop: Option<&str>,
) -> String {
    if g.is_empty {
        return html_escape(&g.label);
    }
    match &g.value {
        Some(v) => render_cell_value(v.clone(), ctx, prop),
        None => html_escape(&g.label),
    }
}

fn entry_link_html(
    entry: &ResolvedEntry,
    label: &str,
    class_attr: &str,
    ctx: &BasesRenderContext<'_>,
) -> String {
    let href = xform_link(
        ctx.page_slug,
        &entry.slug,
        ctx.link_resolution,
        ctx.all_slugs,
    );
    format!(
        r#"<a href="{}" class="{class_attr}" data-slug="{}">{}</a>"#,
        html_escape(&href),
        html_escape(&entry.slug),
        html_escape(label)
    )
}

fn compute_summary(vals: &[BaseVal], name: &str) -> BaseVal {
    match name {
        "Empty" => BaseVal::Num(vals.iter().filter(|v| is_empty_val(v)).count() as f64),
        "Filled" => {
            let c = vals.iter().filter(|v| !is_empty_val(v)).count();
            if c == 0 {
                BaseVal::Null
            } else {
                BaseVal::Num(c as f64)
            }
        }
        "Checked" => BaseVal::Num(
            vals.iter()
                .filter(|v| matches!(v, BaseVal::Bool(true)))
                .count() as f64,
        ),
        "Unchecked" => BaseVal::Num(
            vals.iter()
                .filter(|v| matches!(v, BaseVal::Bool(false)))
                .count() as f64,
        ),
        "Unique" => {
            let set: HashSet<String> = vals
                .iter()
                .map(|v| {
                    if is_empty_val(v) {
                        String::new()
                    } else {
                        to_string_val(v)
                    }
                })
                .collect();
            BaseVal::Num(set.len() as f64)
        }
        "Sum" | "Average" | "Min" | "Max" => {
            let nums: Vec<f64> = vals
                .iter()
                .filter_map(|v| match v {
                    BaseVal::Num(n) if !n.is_nan() => Some(*n),
                    _ => None,
                })
                .collect();
            if nums.is_empty() {
                return BaseVal::Null;
            }
            let sum: f64 = nums.iter().sum();
            let round2 = |v: f64| (v * 100.0).round() / 100.0;
            match name {
                "Sum" => BaseVal::Num(round2(sum)),
                "Average" => BaseVal::Num(round2(sum / vals.len() as f64)),
                "Min" => BaseVal::Num(round2(nums.into_iter().reduce(f64::min).unwrap_or(0.0))),
                "Max" => BaseVal::Num(round2(nums.into_iter().reduce(f64::max).unwrap_or(0.0))),
                _ => BaseVal::Null,
            }
        }
        _ => BaseVal::Null,
    }
}

fn render_table_view(
    entries: &[ResolvedEntry],
    total: usize,
    view: &BasesView,
    data: &BasesData,
    ctx: &BasesRenderContext<'_>,
    inline: bool,
) -> String {
    let cols = get_columns(view, data, entries);
    let mut out = String::new();
    let _ = write!(
        out,
        r#"<div class="bases-table-wrapper"><div class="bases-view-meta">Showing {} of {total} entries</div>"#,
        entries.len()
    );
    let row_height = match view.row_height.as_deref() {
        Some("medium") => Some("60px"),
        Some("tall") => Some("120px"),
        Some("extra") => Some("240px"),
        _ => None,
    };
    let rh_attr = row_height
        .map(|_| {
            format!(
                r#" data-row-height="{}""#,
                html_escape(view.row_height.as_deref().unwrap_or(""))
            )
        })
        .unwrap_or_default();
    let rh_style = row_height
        .map(|h| format!(r#" style="--bases-table-row-height:{h};""#))
        .unwrap_or_default();
    if ctx.glint {
        out.push_str(r#"<div class="glint-bases-table-scroll" tabindex="0" role="region" aria-label="Table results">"#);
    }
    // Quartz wraps Markdown tables only. Standalone Bases handles scrolling itself.
    if inline && !ctx.glint {
        out.push_str(r#"<div class="table-container">"#);
    }
    let _ = write!(
        out,
        r#"<table class="bases-table" data-view-type="table"{rh_attr}{rh_style}><thead><tr>"#
    );
    for (index, col) in cols.iter().enumerate() {
        let style = view
            .column_size
            .get(col)
            .map(|w| format!(r#" style="width:{w}px;min-width:{w}px;""#))
            .unwrap_or_default();
        if ctx.glint {
            let _ = write!(
                out,
                r#"<th scope="col"{style}><button type="button" data-base-column="{index}">{} <span aria-hidden="true">{SORT_ICON}</span></button></th>"#,
                html_escape(&get_column_label(col, data))
            );
            continue;
        }
        let _ = write!(
            out,
            r#"<th data-column="{}" data-sortable="true"{style}><span class="bases-table-header">{}</span><span class="bases-table-header-sort" aria-hidden="true"></span></th>"#,
            html_escape(col),
            html_escape(&get_column_label(col, data))
        );
    }
    out.push_str("</tr></thead>");
    if !ctx.glint {
        out.push_str("<tbody>");
    }

    let has_summary = cols.iter().any(|c| view.summaries.contains_key(c));
    let render_summary_cells = |rows: &[ResolvedEntry]| -> String {
        let mut s = String::new();
        for col in &cols {
            let Some(sum_name) = view.summaries.get(col) else {
                s.push_str("<td></td>");
                continue;
            };
            let vals: Vec<BaseVal> = rows
                .iter()
                .map(|r| {
                    let v = resolve_entry_col(col, r);
                    if is_note_property(col) {
                        coerce_date_string(v)
                    } else {
                        v
                    }
                })
                .collect();
            let computed = compute_summary(&vals, sum_name);
            let cell = if matches!(computed, BaseVal::Null) {
                r#"<span class="bases-summary-empty">Empty</span>"#.into()
            } else {
                render_cell_value(computed, ctx, None)
            };
            let _ = write!(
                s,
                r#"<td><span class="bases-summary"><span class="bases-summary-label">{}</span> <span class="bases-summary-value">{cell}</span></span></td>"#,
                html_escape(sum_name)
            );
        }
        s
    };

    let render_row = |entry: &ResolvedEntry| -> String {
        let mut row = format!("<tr{}>", sort_item_attr(entry, ctx));
        for col in &cols {
            let val = resolve_entry_col(col, entry);
            let disp = format_data_value(&val);
            let is_primary = col == "file.name" || col == "title";
            let style = view
                .column_size
                .get(col)
                .map(|w| format!(r#" style="width:{w}px;min-width:{w}px;""#))
                .unwrap_or_default();
            let cell = if is_primary {
                let text = if disp.is_empty() { &entry.title } else { &disp };
                entry_link_html(entry, text, "internal internal-link", ctx)
            } else {
                render_cell_value(val, ctx, Some(col))
            };
            let _ = write!(
                row,
                r#"<td data-value="{}"{style}>{cell}</td>"#,
                html_escape(&disp)
            );
        }
        row.push_str("</tr>");
        row
    };

    let group_prop = view.group_by.as_ref().map(|g| g.property.as_str());
    if let Some(groups) = group_entries(entries, view, None, false) {
        let gp_label = group_prop
            .map(|p| get_column_label(p, data))
            .unwrap_or_default();
        for g in groups {
            if ctx.glint {
                out.push_str("<tbody>");
            }
            let _ = write!(
                out,
                r#"<tr class="bases-table-group-header"><td colspan="{}">"#,
                cols.len()
            );
            if !gp_label.is_empty() {
                let _ = write!(
                    out,
                    r#"<span class="bases-table-group-property">{} </span>"#,
                    html_escape(&gp_label)
                );
            }
            let _ = write!(
                out,
                r#"<span class="bases-table-group-label">{}</span><span class="bases-table-group-count">{}</span></td></tr>"#,
                render_group_label_html(&g, ctx, group_prop),
                g.entries.len()
            );
            if has_summary {
                let _ = write!(
                    out,
                    r#"<tr class="bases-summary-row bases-group-summary-row">{}</tr>"#,
                    render_summary_cells(&g.entries)
                );
            }
            for e in &g.entries {
                out.push_str(&render_row(e));
            }
            if ctx.glint {
                out.push_str("</tbody>");
            }
        }
    } else {
        if ctx.glint {
            out.push_str("<tbody>");
        }
        for e in entries {
            out.push_str(&render_row(e));
        }
        if ctx.glint {
            out.push_str("</tbody>");
        }
    }
    if !ctx.glint {
        out.push_str("</tbody>");
    }
    if has_summary {
        let _ = write!(
            out,
            r#"<tfoot><tr class="bases-summary-row">{}</tr></tfoot>"#,
            render_summary_cells(entries)
        );
    }
    out.push_str("</table></div>");
    if inline || ctx.glint {
        out.push_str("</div>");
    }
    out
}

fn render_list_view(
    entries: &[ResolvedEntry],
    total: usize,
    view: &BasesView,
    data: &BasesData,
    ctx: &BasesRenderContext<'_>,
) -> String {
    let cols = get_columns(view, data, entries);
    let markers = match view.markers.as_deref() {
        Some("number") => "number",
        Some("none") => "none",
        _ => "bullet",
    };
    let sep = view.separator.as_deref().unwrap_or(", ");
    let primary_col = cols.first().map(String::as_str).unwrap_or("file.name");
    let secondary_cols = cols.get(1..).unwrap_or(&[]);

    let marker_html = |pos: usize, kind: &str| match kind {
        "number" => format!(r#"<span class="list-number">{pos}.</span>"#),
        "bullet" if ctx.glint => r#"<span class="list-bullet" aria-hidden="true">•</span>"#.into(),
        "bullet" => r#"<span class="list-bullet">-</span>"#.into(),
        _ => String::new(),
    };

    let render_item = |entry: &ResolvedEntry, pos: usize| -> String {
        let primary_val = if primary_col == "file.name" {
            let label = if entry.file.name.is_empty() {
                &entry.title
            } else {
                &entry.file.name
            };
            entry_link_html(entry, label, "internal internal-link", ctx)
        } else {
            render_cell_value(
                resolve_entry_col(primary_col, entry),
                ctx,
                Some(primary_col),
            )
        };
        let mut secs = Vec::new();
        for c in secondary_cols {
            let v = resolve_entry_col(c, entry);
            if !is_empty_val(&v) {
                secs.push(format!(
                    r#"<span class="bases-rendered-value">{}</span>"#,
                    render_cell_value(v, ctx, Some(c))
                ));
            }
        }
        let mut s = format!(
            r#"<div class="bases-list-item"{}><div class="bases-list-item-properties"><span class="bases-list-property">{}<span class="bases-rendered-value">{primary_val}</span></span>"#,
            sort_item_attr(entry, ctx),
            marker_html(pos, markers)
        );
        if !view.indent_properties {
            for sv in &secs {
                let _ = write!(
                    s,
                    r#"<span class="bases-list-separator">{}</span><span class="bases-list-property">{sv}</span>"#,
                    html_escape(sep)
                );
            }
        }
        s.push_str("</div>");
        if view.indent_properties && !secs.is_empty() {
            s.push_str(r#"<div class="bases-list-item-properties nested">"#);
            let sub_kind = if markers == "none" { "none" } else { "bullet" };
            for sv in &secs {
                let _ = write!(
                    s,
                    r#"<span class="bases-list-property">{}{sv}</span>"#,
                    marker_html(1, sub_kind)
                );
            }
            s.push_str("</div>");
        }
        s.push_str("</div>");
        s
    };

    let mut out = format!(
        r#"<div class="bases-list-wrapper" data-markers="{markers}"><div class="bases-view-meta">Showing {} of {total} entries</div>"#,
        entries.len()
    );
    let group_prop = view.group_by.as_ref().map(|g| g.property.as_str());
    if let Some(groups) = group_entries(entries, view, None, false) {
        for g in groups {
            out.push_str(r#"<div class="bases-list-group"><div class="bases-group-heading">"#);
            if let Some(gp) = group_prop {
                let _ = write!(
                    out,
                    r#"<span class="bases-group-property">{}</span><span class="bases-group-value">{}</span>"#,
                    html_escape(&get_column_label(gp, data)),
                    render_group_label_html(&g, ctx, Some(gp))
                );
            }
            let _ = write!(
                out,
                r#"<span class="bases-group-count">{}</span></div><div class="bases-list-group-list">"#,
                g.entries.len()
            );
            for (idx, e) in g.entries.iter().enumerate() {
                out.push_str(&render_item(e, idx + 1));
            }
            out.push_str("</div></div>");
        }
    } else {
        out.push_str(r#"<div class="bases-list-group"><div class="bases-list-group-list">"#);
        for (idx, e) in entries.iter().enumerate() {
            out.push_str(&render_item(e, idx + 1));
        }
        out.push_str("</div></div>");
    }
    out.push_str("</div>");
    out
}

fn render_cards_view(
    entries: &[ResolvedEntry],
    total: usize,
    view: &BasesView,
    data: &BasesData,
    ctx: &BasesRenderContext<'_>,
) -> String {
    let gallery = ctx.glint && view.view_type == "gallery";
    let img_prop = view.image.as_deref().filter(|s| !s.is_empty());
    let cols: Vec<String> = view
        .order
        .clone()
        .unwrap_or_else(|| vec!["file.name".into()])
        .into_iter()
        .filter(|c| Some(c.as_str()) != img_prop)
        .collect();
    let ratio = view
        .image_aspect_ratio
        .or(view.card_aspect)
        .filter(|r| r.is_finite() && *r > 0.0)
        .unwrap_or(1.0);
    let fit = if view.image_fit.as_deref() == Some("contain") {
        "contain"
    } else {
        "cover"
    };
    let grid_style = if gallery {
        let count = view
            .card_size
            .filter(|n| *n > 0.0)
            .map(|n| n.round() as usize)
            .unwrap_or(3)
            .max(1);
        format!(r#" style="--gallery-columns:{count};""#)
    } else {
        view
        .card_size
        .filter(|n| *n > 0.0)
        .map(|s| format!(r#" style="grid-template-columns:repeat(auto-fill, minmax(min({s}px, 100%), 1fr));""#))
        .unwrap_or_default()
    };

    let mut out = format!(
        r#"<div class="bases-cards-wrapper"><div class="bases-view-meta">Showing {} of {total} entries</div>"#,
        entries.len()
    );
    let group_prop = view.group_by.as_ref().map(|g| g.property.as_str());
    let render_card_list = |list: &[ResolvedEntry]| -> String {
        let mut s = format!(r#"<div class="bases-cards"{grid_style}>"#);
        for e in list {
            let name = if e.file.name.is_empty() {
                &e.title
            } else {
                &e.file.name
            };
            let _ = write!(
                s,
                r#"<div class="bases-card" data-slug="{}"{}>"#,
                html_escape(&e.slug),
                sort_item_attr(e, ctx)
            );
            if gallery || img_prop.is_some() {
                let raw_img = img_prop
                    .map(|ip| image_source(&resolve_entry_col(ip, e)))
                    .unwrap_or_default();
                let (src, is_color) = resolve_image_src(&raw_img, ctx);
                let mut cover_style = format!("aspect-ratio:1 / {ratio};");
                if !src.is_empty() && is_color {
                    let _ = write!(cover_style, "background-color:{};", html_escape(&src));
                } else if !src.is_empty() {
                    let css_src = src
                        .replace('\\', "\\\\")
                        .replace('"', "\\\"")
                        .replace('\n', "\\a ");
                    let _ = write!(
                        cover_style,
                        "background-image:url(&quot;{}&quot;);background-size:{fit};",
                        html_escape(&css_src)
                    );
                }
                let empty_cls = if src.is_empty() { " is-empty" } else { "" };
                let aria = if !src.is_empty() && !is_color {
                    format!(r#" role="img" aria-label="{}""#, html_escape(name))
                } else {
                    String::new()
                };
                let _ = write!(
                    s,
                    r#"<div class="bases-card-cover{empty_cls}" style="{cover_style}"{aria}></div>"#
                );
            }
            if !ctx.glint && !cols.iter().any(|c| c == "file.name") {
                let target = simplify_slug(e.slug.clone()).unwrap_or_else(|_| e.slug.clone());
                let href = xform_link(ctx.page_slug, &target, ctx.link_resolution, ctx.all_slugs);
                let _ = write!(
                    s,
                    r#"<a href="{}" class="internal bases-card-link" data-slug="{}" aria-label="{}"></a>"#,
                    html_escape(&href),
                    html_escape(&e.slug),
                    html_escape(name)
                );
            }
            s.push_str(r#"<div class="bases-card-body">"#);
            if ctx.glint && !cols.iter().any(|c| c == "file.name") {
                s.push_str(&entry_link_html(e, name, "internal bases-card-title", ctx));
            }
            for col in &cols {
                if col == "file.name" {
                    s.push_str(&entry_link_html(
                        e,
                        name,
                        "internal bases-card-title bases-card-link",
                        ctx,
                    ));
                } else {
                    let v = resolve_entry_col(col, e);
                    if !is_empty_val(&v) {
                        let _ = write!(
                            s,
                            r#"<div class="bases-card-row" data-property="{}"><span class="bases-card-label">{}</span><span class="bases-card-value">{}</span></div>"#,
                            html_escape(col),
                            html_escape(&get_column_label(col, data)),
                            render_cell_value(v, ctx, Some(col))
                        );
                    }
                }
            }
            s.push_str("</div></div>");
        }
        s.push_str("</div>");
        s
    };

    if let Some(groups) = group_entries(entries, view, None, false) {
        for g in groups {
            out.push_str(r#"<div class="bases-group-heading">"#);
            if let Some(gp) = group_prop {
                let _ = write!(
                    out,
                    r#"<span class="bases-group-property">{}</span>"#,
                    html_escape(&get_column_label(gp, data))
                );
            }
            let _ = write!(
                out,
                r#"<span class="bases-group-value">{}</span></div>"#,
                render_group_label_html(&g, ctx, group_prop)
            );
            out.push_str(&render_card_list(&g.entries));
        }
    } else {
        out.push_str(&render_card_list(entries));
    }
    out.push_str("</div>");
    out
}

fn render_gallery_view(
    entries: &[ResolvedEntry],
    total: usize,
    view: &BasesView,
    ctx: &BasesRenderContext<'_>,
) -> String {
    let img_prop = view.image.as_deref();
    let cols = view
        .card_size
        .filter(|n| *n > 0.0)
        .map(|n| n.round() as usize)
        .unwrap_or(3);
    let mut out = format!(
        r#"<div class="bases-gallery-wrapper"><div class="bases-view-meta">Showing {} of {total} entries</div><div class="bases-gallery" style="grid-template-columns:repeat({cols}, minmax(0, 1fr));">"#,
        entries.len()
    );
    for e in entries {
        let raw_img = img_prop
            .map(|p| image_source(&resolve_entry_col(p, e)))
            .unwrap_or_default();
        let (src, is_color) = resolve_image_src(&raw_img, ctx);
        out.push_str(r#"<div class="bases-gallery-item"><div class="bases-gallery-image">"#);
        if !src.is_empty() && !is_color {
            let _ = write!(
                out,
                r#"<img src="{}" alt="{}" loading="lazy">"#,
                html_escape(&src),
                html_escape(&e.title)
            );
        } else if !src.is_empty() {
            let _ = write!(
                out,
                r#"<span class="bases-gallery-placeholder" style="background:{};"></span>"#,
                html_escape(&src)
            );
        } else {
            out.push_str(
                r#"<span class="bases-gallery-placeholder" role="img" aria-label="No image available"></span>"#,
            );
        }
        let _ = write!(
            out,
            r#"</div><div class="bases-gallery-title">{}</div></div>"#,
            entry_link_html(e, &e.title, "internal internal-link", ctx)
        );
    }
    out.push_str("</div></div>");
    out
}

fn render_board_view(
    entries: &[ResolvedEntry],
    total: usize,
    view: &BasesView,
    data: &BasesData,
    ctx: &BasesRenderContext<'_>,
) -> String {
    let group_prop = view
        .group_by
        .as_ref()
        .map(|g| g.property.as_str())
        .or(view.board_property.as_deref());
    let cols: Vec<String> = get_columns(view, data, entries)
        .into_iter()
        .filter(|c| Some(c.as_str()) != group_prop)
        .collect();
    let groups = group_entries(entries, view, group_prop, true).unwrap_or_else(|| {
        vec![EntryGroup {
            label: "All entries".into(),
            is_empty: false,
            value: None,
            entries: entries.to_vec(),
        }]
    });
    let col_style = view
        .column_width
        .filter(|w| *w > 0.0)
        .map(|w| format!(r#" style="width:{w}px;min-width:{w}px;""#))
        .unwrap_or_default();

    let scroll_attrs = if ctx.glint {
        r#" tabindex="0" role="region" aria-label="Board results""#
    } else {
        ""
    };
    let mut out = format!(
        r#"<div class="bases-board-wrapper"{scroll_attrs}><div class="bases-view-meta">Showing {} of {total} entries</div><div class="bases-board">"#,
        entries.len()
    );
    for g in groups {
        let _ = write!(
            out,
            r#"<div class="bases-board-column"{col_style}><div class="bases-board-column-header"><span>{}</span><span class="bases-board-count">{}</span></div><div class="bases-board-column-body">"#,
            render_group_label_html(&g, ctx, group_prop),
            g.entries.len()
        );
        for e in &g.entries {
            let _ = write!(
                out,
                r#"<div class="bases-board-card"{}>"#,
                sort_item_attr(e, ctx)
            );
            out.push_str(&entry_link_html(e, &e.title, "internal internal-link", ctx));
            if !cols.is_empty() {
                out.push_str(r#"<div class="bases-board-card-meta">"#);
                for c in &cols {
                    let repeats_title = match c.as_str() {
                        "file.name" => e.file.name.trim_end_matches(".md") == e.title,
                        "title" | "note.title" => true,
                        _ => false,
                    };
                    if ctx.glint && repeats_title {
                        continue;
                    }
                    let v = resolve_entry_col(c, e);
                    if !is_empty_val(&v) {
                        let _ = write!(
                            out,
                            r#"<div class="bases-board-card-row"><span class="bases-board-card-label">{}</span><span class="bases-board-card-value">{}</span></div>"#,
                            html_escape(&get_column_label(c, data)),
                            render_cell_value(v, ctx, Some(c))
                        );
                    }
                }
                out.push_str("</div>");
            }
            out.push_str("</div>");
        }
        out.push_str("</div></div>");
    }
    out.push_str("</div></div>");
    out
}

fn resolve_map_coordinates(view: &BasesView, entry: &ResolvedEntry) -> Option<[f64; 2]> {
    if let Some(prop) = view.coordinates.as_deref().filter(|s| !s.trim().is_empty()) {
        return parse_lat_lng(&resolve_entry_col(prop, entry));
    }
    parse_lat_lng(&resolve_entry_col("note.coordinates", entry))
        .or_else(|| parse_lat_lng(&resolve_entry_col("note.location", entry)))
}

fn render_map_view(
    entries: &[ResolvedEntry],
    total: usize,
    view: &BasesView,
    data: &BasesData,
    ctx: &BasesRenderContext<'_>,
    inline: bool,
) -> String {
    let mut cfg = Map::new();
    if let Some([lat, lng]) = view.default_center {
        cfg.insert("defaultCenter".into(), serde_json::json!([lat, lng]));
    }
    if let Some(zoom) = view.default_zoom {
        cfg.insert("defaultZoom".into(), serde_json::json!(zoom));
    }
    if let Some(min_z) = view.min_zoom {
        cfg.insert("minZoom".into(), serde_json::json!(min_z));
    }
    if let Some(max_z) = view.max_zoom {
        cfg.insert("maxZoom".into(), serde_json::json!(max_z));
    }
    if let Some(tiles) = &view.map_tiles {
        cfg.insert("mapTiles".into(), serde_json::json!(tiles));
    }
    if let Some(tiles_dark) = &view.map_tiles_dark {
        cfg.insert("mapTilesDark".into(), serde_json::json!(tiles_dark));
    }
    let cfg_json = Value::Object(cfg).to_string();

    let height_style = view
        .map_height
        .as_deref()
        .map(|h| format!(r#" style="--bases-map-height:{};""#, html_escape(h)))
        .unwrap_or_default();

    let icon_prop = view
        .marker_icon
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("note.icon");
    let color_prop = view
        .marker_color
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("note.color");

    let card_cols: Vec<&str> = match view.order.as_deref() {
        Some(order) if !order.is_empty() => order
            .iter()
            .map(String::as_str)
            .filter(|col| {
                !["file.name", "note.title", "title", icon_prop, color_prop].contains(col)
            })
            .collect(),
        _ => vec!["note.description"],
    };

    let mut links_html = String::new();
    let mut pin_count = 0usize;
    for e in entries {
        let Some([lat, lng]) = resolve_map_coordinates(view, e) else {
            continue;
        };
        pin_count += 1;
        let label = if e.title.is_empty() {
            &e.file.name
        } else {
            &e.title
        };
        let href = xform_link(ctx.page_slug, &e.slug, ctx.link_resolution, ctx.all_slugs);
        let icon_attr = sanitize_icon_name(&resolve_entry_col(icon_prop, e))
            .map(|ic| format!(r#" data-icon="{}""#, html_escape(&ic)))
            .unwrap_or_default();
        let color_attr = sanitize_marker_color(&resolve_entry_col(color_prop, e))
            .map(|col| format!(r#" data-color="{}""#, html_escape(&col)))
            .unwrap_or_default();
        let esc_label = html_escape(label);
        let esc_slug = html_escape(&e.slug);
        let mut rows = String::new();
        for col in &card_cols {
            let value = resolve_entry_col(col, e);
            if !is_empty_val(&value) {
                let _ = write!(
                    rows,
                    r#"<div><dt>{}</dt><dd>{}</dd></div>"#,
                    html_escape(&get_column_label(col, data)),
                    render_cell_value(value, ctx, Some(col))
                );
            }
        }
        if !rows.is_empty() {
            rows = format!("<dl>{rows}</dl>");
        }
        let _ = write!(
            links_html,
            r#"<li data-base-item="{esc_slug}"><a href="{}" class="internal bases-map-pin-link" data-slug="{esc_slug}" data-lat="{lat}" data-lng="{lng}"{icon_attr}{color_attr} aria-label="{esc_label}" title="{esc_label}">{esc_label}</a><div class="bases-map-card" hidden><a href="{0}" class="internal bases-map-card-title" data-slug="{esc_slug}">{esc_label}</a>{rows}</div></li>"#,
            html_escape(&href),
        );
    }

    let loc_word = if pin_count == 1 {
        "location"
    } else {
        "locations"
    };
    let fallback_msg = if pin_count == 0 {
        "No locations with valid coordinates.".to_string()
    } else {
        format!("Map view unavailable. Showing {pin_count} {loc_word}:")
    };

    format!(
        r#"<div class="bases-map-wrapper" data-map-inline="{inline}"><div class="bases-view-meta">Showing {} of {total} entries</div><div class="bases-map" data-map-config="{}"{height_style}><div class="bases-map-canvas"></div><div class="bases-map-fallback" hidden><p class="bases-map-fallback-msg">{fallback_msg}</p><ul class="bases-map-links">{links_html}</ul></div></div></div>"#,
        entries.len(),
        html_escape(&cfg_json),
    )
}

pub fn render_bases_page(
    data: &BasesData,
    ctx: &BasesRenderContext<'_>,
    links: &mut Vec<String>,
) -> String {
    let mut seen = std::collections::HashSet::new();
    render_views(data, ctx, None, false, None, |entry| {
        if !ctx.glint && seen.insert(entry.slug.clone()) {
            links.push(entry.slug.clone());
        }
    })
}

pub fn render_bases_inline_html(
    data: &BasesData,
    ctx: &BasesRenderContext<'_>,
    view_name: Option<&str>,
    view_exact: bool,
    id_prefix: &str,
) -> String {
    render_views(data, ctx, view_name, view_exact, Some(id_prefix), |_| {})
}

fn sort_item_attr(entry: &ResolvedEntry, ctx: &BasesRenderContext<'_>) -> String {
    if ctx.glint {
        format!(r#" data-base-item="{}""#, html_escape(&entry.slug))
    } else {
        String::new()
    }
}

fn render_view_picker(views: &[&BasesView]) -> String {
    let label = |view: &BasesView| html_escape(view.name.as_deref().unwrap_or(&view.view_type));
    if views.len() == 1 {
        return format!(
            r#"<span class="glint-bases-name">{}</span>"#,
            label(views[0])
        );
    }
    let mut out = String::from(r#"<select data-base-picker aria-label="View">"#);
    for (i, view) in views.iter().enumerate() {
        let _ = write!(out, r#"<option value="{i}">{}</option>"#, label(view));
    }
    out.push_str("</select>");
    out
}

fn sortable_columns(view: &BasesView, data: &BasesData, entries: &[ResolvedEntry]) -> Vec<String> {
    match view.view_type.as_str() {
        "cards" | "gallery" => view
            .order
            .clone()
            .unwrap_or_else(|| vec!["file.name".into()])
            .into_iter()
            .filter(|col| Some(col.as_str()) != view.image.as_deref())
            .collect(),
        "board" | "kanban" => {
            let group = view
                .group_by
                .as_ref()
                .map(|g| g.property.as_str())
                .or(view.board_property.as_deref());
            get_columns(view, data, entries)
                .into_iter()
                .filter(|col| Some(col.as_str()) != group)
                .collect()
        }
        "map" => Vec::new(),
        _ => get_columns(view, data, entries),
    }
}

fn render_bases_toolbar(
    index: usize,
    entries: &[ResolvedEntry],
    total: usize,
    view: &BasesView,
    cols: &[String],
    data: &BasesData,
) -> String {
    let shown = entries.len();
    let pins = if view.view_type == "map" {
        entries
            .iter()
            .filter(|entry| resolve_map_coordinates(view, entry).is_some())
            .count()
    } else {
        total
    };
    let count = if pins < total {
        format!("{pins} of {total} on the map")
    } else if shown == total {
        format!("{shown} {}", if shown == 1 { "result" } else { "results" })
    } else {
        format!("{shown} of {total} results")
    };
    let hidden = if index == 0 { "" } else { " hidden" };
    let mut out = format!(
        r#"<div class="glint-bases-tools" data-base-tools="{index}"{hidden}><span class="glint-bases-count">{count}</span>"#
    );
    if shown > 0 && !cols.is_empty() && view.view_type != "table" {
        out.push_str(r#"<select data-base-sort aria-label="Sort results"><option value="">Original order</option>"#);
        for (i, col) in cols.iter().enumerate() {
            let label = html_escape(&get_column_label(col, data));
            let _ = write!(
                out,
                r#"<option value="{}">{label} ↑</option><option value="{}">{label} ↓</option>"#,
                i * 2 + 1,
                i * 2 + 2
            );
        }
        out.push_str("</select>");
    }
    out.push_str("</div>");
    out
}

// Publish orders for the visible results using the same value and tie comparators as the author sort.
fn render_sort_data(entries: &[ResolvedEntry], cols: &[String]) -> String {
    let mut orders = vec![
        entries
            .iter()
            .map(|entry| entry.slug.as_str())
            .collect::<Vec<_>>(),
    ];
    for col in cols {
        let values: Vec<_> = entries
            .iter()
            .map(|entry| {
                let value = resolve_entry_col(col, entry);
                if is_note_property(col) {
                    coerce_date_string(value)
                } else {
                    value
                }
            })
            .collect();
        for descending in [false, true] {
            let mut indices: Vec<_> = (0..entries.len()).collect();
            indices.sort_by(|&a, &b| {
                let left = &values[a];
                let right = &values[b];
                let empty = is_empty_val(left).cmp(&is_empty_val(right));
                empty
                    .then_with(|| {
                        let order = if is_empty_val(left) {
                            std::cmp::Ordering::Equal
                        } else {
                            compare_for_sort(left, right)
                        };
                        if descending { order.reverse() } else { order }
                    })
                    .then_with(|| natural_cmp(&entries[a].file.name, &entries[b].file.name))
                    .then_with(|| natural_cmp(&entries[a].file.path, &entries[b].file.path))
            });
            orders.push(
                indices
                    .into_iter()
                    .map(|i| entries[i].slug.as_str())
                    .collect(),
            );
        }
    }
    format!(
        r#" data-base-orders="{}""#,
        html_escape(&serde_json::json!(orders).to_string())
    )
}

fn render_views(
    data: &BasesData,
    ctx: &BasesRenderContext<'_>,
    view_name: Option<&str>,
    view_exact: bool,
    inline_prefix: Option<&str>,
    mut record: impl FnMut(&ResolvedEntry),
) -> String {
    let id_prefix = inline_prefix.unwrap_or("bases");
    let mut views: Vec<&BasesView> = data.views.iter().collect();
    if let Some(vn) = view_name {
        let slug_n = |s: &str| -> String {
            s.to_ascii_lowercase()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join("-")
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
                .collect()
        };
        let found = views.iter().copied().find(|v| {
            if view_exact {
                v.name.as_deref() == Some(vn)
            } else {
                v.name.as_deref().is_some_and(|n| slug_n(n) == slug_n(vn))
            }
        });
        let Some(v) = found else {
            return format!(
                r#"<div class="bases-empty">View &quot;{}&quot; not found</div>"#,
                html_escape(vn)
            );
        };
        views = vec![v];
    }
    if views.is_empty() {
        return r#"<div class="bases-empty">No views defined.</div>"#.into();
    }

    let mut selector = String::new();
    if ctx.glint {
        selector = format!(
            r#"<div class="glint-bases-header">{}"#,
            render_view_picker(&views)
        );
    } else if views.len() > 1 {
        selector.push_str(
            r#"<div class="bases-view-tabs" role="tablist" aria-orientation="horizontal">"#,
        );
        for (i, v) in views.iter().enumerate() {
            let active = i == 0;
            let label = v.name.as_deref().unwrap_or(&v.view_type);
            let _ = write!(
                selector,
                r#"<button type="button" role="tab" id="{id_prefix}-tab-{i}" aria-controls="{id_prefix}-view-{i}" aria-selected="{}" tabindex="{}" class="{}" data-view-index="{i}">{}</button>"#,
                if active { "true" } else { "false" },
                if active { 0 } else { -1 },
                if active { "is-active" } else { "" },
                html_escape(label)
            );
        }
        selector.push_str("</div>");
    }

    let mut panels = String::new();
    for (i, v) in views.iter().enumerate() {
        let (entries, total) = resolve_bases_entries(data, Some(v), ctx);
        entries.iter().for_each(&mut record);
        let active_cls = if i == 0 { " is-active" } else { "" };
        let standalone_map = ctx.glint && inline_prefix.is_none() && v.view_type == "map";
        let inner = if entries.is_empty() && !standalone_map {
            r#"<div class="bases-empty">No data found.</div>"#.into()
        } else {
            match v.view_type.as_str() {
                "table" => {
                    render_table_view(&entries, total, v, data, ctx, inline_prefix.is_some())
                }
                "list" => render_list_view(&entries, total, v, data, ctx),
                "cards" => render_cards_view(&entries, total, v, data, ctx),
                "gallery" if ctx.glint => render_cards_view(&entries, total, v, data, ctx),
                "gallery" => render_gallery_view(&entries, total, v, ctx),
                "board" | "kanban" => render_board_view(&entries, total, v, data, ctx),
                "map" if ctx.glint => {
                    render_map_view(&entries, total, v, data, ctx, inline_prefix.is_some())
                }
                other => format!(
                    r#"<div class="bases-empty">Unknown view type: {}</div>"#,
                    html_escape(other)
                ),
            }
        };
        let panel_attrs = if ctx.glint {
            let cols = sortable_columns(v, data, &entries);
            let board = matches!(v.view_type.as_str(), "board" | "kanban");
            let group = board
                .then(|| {
                    v.group_by
                        .as_ref()
                        .map(|g| g.property.as_str())
                        .or(v.board_property.as_deref())
                })
                .flatten();
            let shown: Option<Vec<ResolvedEntry>> = if v.group_order.is_some() {
                group_entries(&entries, v, group, board)
                    .map(|groups| groups.into_iter().flat_map(|group| group.entries).collect())
            } else {
                None
            };
            let shown = shown.as_deref().unwrap_or(&entries);
            selector.push_str(&render_bases_toolbar(i, shown, total, v, &cols, data));
            if v.view_type == "map" {
                String::new()
            } else {
                render_sort_data(shown, &cols)
            }
        } else if views.len() > 1 {
            format!(
                r#" id="{id_prefix}-view-{i}" role="tabpanel" aria-labelledby="{id_prefix}-tab-{i}" tabindex="0""#
            )
        } else {
            String::new()
        };
        let _ = write!(
            panels,
            r#"<div class="bases-view{active_cls}"{panel_attrs} data-view-index="{i}" data-view-type="{}">{inner}</div>"#,
            html_escape(&v.view_type)
        );
    }

    if ctx.glint {
        selector.push_str("</div>");
    }
    let body = format!(r#"{selector}<div class="bases-view-container">{panels}</div>"#);
    if ctx.glint {
        format!(r#"<div class="glint-bases">{body}</div>"#)
    } else {
        body
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefers_obsidian_display_names_for_note_property_aliases() {
        let data = parse_bases_yaml(
            r#"
properties:
  description:
    displayName: Description
  note.description:
    displayName: Summary
  topic:
    displayName: Subject
  note.topic: {}
  file.name:
    displayName: Page
views: []
"#,
        )
        .unwrap();
        assert_eq!(get_column_label("description", &data), "Summary");
        assert_eq!(get_column_label("note.description", &data), "Summary");
        assert_eq!(get_column_label("topic", &data), "Subject");
        assert_eq!(get_column_label("note.topic", &data), "Subject");
        assert_eq!(get_column_label("file.name", &data), "Page");
    }

    const DOCS_BASE: &str = include_str!("../../../../fixtures/site/content/Base.base");

    #[test]
    fn parses_and_renders_docs_base_formulas_filters_groups_and_views() {
        let data = parse_bases_yaml(DOCS_BASE).expect("docs Base.base should parse");
        assert_eq!(data.views.len(), 5);
        assert_eq!(data.formulas.len(), 3);

        let files = vec![
            BasesFileRecord {
                slug: "plugins/basespage".into(),
                title: "BasesPage".into(),
                name: "BasesPage".into(),
                basename: "BasesPage".into(),
                fullname: "BasesPage.md".into(),
                path: "plugins/BasesPage.md".into(),
                folder: "plugins".into(),
                ext: "md".into(),
                tags: vec!["#plugin/emitter".into()],
                links: vec!["features/bases".into()],
                embeds: vec![],
                backlinks: vec![],
                created_ms: Some(1_735_689_600_000),
                modified_ms: Some(1_735_689_600_000),
                size: Some(512),
                raw_properties:
                    serde_json::json!({"title": "BasesPage", "tags": ["plugin/emitter"]})
                        .as_object()
                        .unwrap()
                        .clone(),
                unlisted: false,
                is_base_file: false,
                is_attachment: false,
            },
            BasesFileRecord {
                slug: "features/bases".into(),
                title: "Bases Support".into(),
                name: "Bases".into(),
                basename: "Bases".into(),
                fullname: "Bases.md".into(),
                path: "features/Bases.md".into(),
                folder: "features".into(),
                ext: "md".into(),
                tags: vec!["#component".into()],
                links: vec![],
                embeds: vec![],
                backlinks: vec!["plugins/basespage".into()],
                created_ms: Some(1_735_689_600_000),
                modified_ms: Some(1_735_689_600_000),
                size: Some(256),
                raw_properties:
                    serde_json::json!({"title": "Bases Support", "tags": ["component"]})
                        .as_object()
                        .unwrap()
                        .clone(),
                unlisted: false,
                is_base_file: false,
                is_attachment: false,
            },
        ];
        let slugs = vec!["plugins/basespage".into(), "features/bases".into()];
        let ctx = BasesRenderContext {
            glint: false,
            files: &files,
            all_slugs: &slugs,
            content_slugs: &slugs,
            page_slug: "index",
            owner_slug: "index",
            locale: "en-US",
            link_resolution: "shortest",
            tag_pages: true,
            open_links_in_new_tab: false,
            external_link_icon: true,
            lazy_load: false,
            now_ms: 1_735_776_000_000,
        };
        let html = render_bases_inline_html(&data, &ctx, None, false, "bases-0");
        assert!(html.contains(r#"<div class="bases-view-tabs" role="tablist""#));
        assert!(html.contains(r#"class="table-container"><table"#));
        let page = render_bases_page(&data, &ctx, &mut Vec::new());
        assert!(page.contains(r#"class="bases-table""#));
        assert!(!page.contains("table-container"));
        assert!(html.contains("All Notes"));
        assert!(html.contains(r#"class="bases-table-group-header""#));
        assert!(html.contains(">plugins<"));
        assert!(html.contains(">features<"));
        assert!(html.contains("Showing 2 of 2 entries"));
        assert!(html.contains("bases-board-wrapper"));
        assert!(html.contains("bases-gallery-wrapper"));
        assert!(html.contains("bases-cards-wrapper"));
        assert!(
            html.contains(r#"<div class="bases-list-group"><div class="bases-list-group-list">"#)
        );
        assert!(!html.contains(r#"<div class="bases-list">"#));

        // Verify Image Cards cover URLs are properly HTML-escaped inside style="..."
        let img_base = parse_bases_yaml(
            "views:\n  - type: cards\n    name: Image Cards\n    image: note.image\n    order:\n      - file.name\n",
        )
        .unwrap();
        let mut img_files = files.clone();
        img_files[0].raw_properties.insert(
            "image".into(),
            Value::String("https://images.unsplash.com/photo-1601735479770-bb5de9dbe844".into()),
        );
        let img_ctx = BasesRenderContext {
            files: &img_files,
            ..ctx
        };
        let img_html = render_bases_inline_html(&img_base, &img_ctx, None, false, "bases-img");
        assert!(img_html.contains(
            r#"background-image:url(&quot;https://images.unsplash.com/photo-1601735479770-bb5de9dbe844&quot;)"#
        ));
    }

    #[test]
    fn supports_inline_base_codeblock_filters_dates_and_this() {
        let md = r#"```base
filters:
  and:
    - 'file.hasTag("blog")'
    - 'file.name != this.file.name'
views:
  - type: table
    order:
      - file.name
      - created
      - modified
    sort:
      - property: created
        direction: DESC
    columnSize:
      file.name: 217
```"#;
        let data = parse_bases_yaml(md).expect("fenced base yaml should parse");
        let files = vec![
            BasesFileRecord {
                slug: "index".into(),
                title: "Home".into(),
                name: "index".into(),
                basename: "index".into(),
                fullname: "index.md".into(),
                path: "index.md".into(),
                folder: "/".into(),
                ext: "md".into(),
                tags: vec!["#blog".into()],
                links: vec![],
                embeds: vec![],
                backlinks: vec![],
                created_ms: None,
                modified_ms: None,
                size: None,
                raw_properties: Map::new(),
                unlisted: false,
                is_base_file: false,
                is_attachment: false,
            },
            BasesFileRecord {
                slug: "blog/post-1".into(),
                title: "Post 1".into(),
                name: "Post 1".into(),
                basename: "Post 1".into(),
                fullname: "Post 1.md".into(),
                path: "blog/Post 1.md".into(),
                folder: "blog".into(),
                ext: "md".into(),
                tags: vec!["#blog".into()],
                links: vec![],
                embeds: vec![],
                backlinks: vec![],
                created_ms: None,
                modified_ms: None,
                size: None,
                raw_properties: serde_json::json!({
                    "created": "2025-09-27",
                    "modified": "2025-09-28"
                })
                .as_object()
                .unwrap()
                .clone(),
                unlisted: false,
                is_base_file: false,
                is_attachment: false,
            },
        ];
        let slugs = vec!["index".into(), "blog/post-1".into()];
        let ctx = BasesRenderContext {
            glint: false,
            files: &files,
            all_slugs: &slugs,
            content_slugs: &slugs,
            page_slug: "index",
            owner_slug: "index",
            locale: "id-ID",
            link_resolution: "shortest",
            tag_pages: true,
            open_links_in_new_tab: false,
            external_link_icon: true,
            lazy_load: false,
            now_ms: 1_760_000_000_000,
        };
        let html = render_bases_inline_html(&data, &ctx, None, false, "bases-0");
        assert!(html.contains("Showing 1 of 1 entries"));
        assert!(html.contains(r#"style="width:217px;min-width:217px;""#));
        assert!(html.contains(r#"<td data-value="2025-09-27"><time class="bases-date""#));
        assert!(html.contains(">27/09/2025</time>"));
        assert!(html.contains(r#"href="./blog/post-1""#));
    }

    #[test]
    fn renders_map_view_with_pins_icons_colors_and_fallbacks_in_glint() {
        let yaml = r#"
formulas:
  coords: "[lat, lng]"
views:
  - type: map
    name: Places Map
    coordinates: note.coordinates
    markerIcon: note.icon
    markerColor: note.color
    defaultCenter: [48.85837, 2.294481]
    defaultZoom: 11
    minZoom: 2
    maxZoom: 18
    mapHeight: 500
    mapTiles: https://tiles.example.org/light.json
    mapTilesDark:
      - https://tiles.example.org/dark/{z}/{x}/{y}.png
  - type: map
    name: Fallback Map
    coordinates: formula.coords
"#;
        let data = parse_bases_yaml(yaml).expect("map base yaml should parse");
        let make_rec = |slug: &str, title: &str, props: Value| BasesFileRecord {
            slug: slug.into(),
            title: title.into(),
            name: title.into(),
            basename: title.into(),
            fullname: format!("{title}.md"),
            path: format!("{slug}.md"),
            folder: "places".into(),
            ext: "md".into(),
            tags: vec!["#places".into()],
            links: vec![],
            embeds: vec![],
            backlinks: vec![],
            created_ms: None,
            modified_ms: None,
            size: None,
            raw_properties: props.as_object().unwrap().clone(),
            unlisted: false,
            is_base_file: false,
            is_attachment: false,
        };
        let files = vec![
            make_rec(
                "places/eiffel",
                "Eiffel Tower",
                serde_json::json!({
                    "coordinates": "48.85837, 2.294481",
                    "icon": "landmark",
                    "color": "#e11d48",
                    "lat": 48.85837,
                    "lng": 2.294481
                }),
            ),
            make_rec(
                "places/cafe",
                "Cafe",
                serde_json::json!({
                    "coordinates": ["-6.200000", "106.816666"],
                    "icon": "lucide-coffee",
                    "color": "var(--color-blue)"
                }),
            ),
            make_rec(
                "places/invalid",
                "Invalid Coords",
                serde_json::json!({
                    "coordinates": "99.5, 200.0",
                    "icon": "../evil",
                    "color": "red; background:url(javascript:1)"
                }),
            ),
            make_rec(
                "places/unsafe-attrs",
                "Sanitized Attrs",
                serde_json::json!({
                    "coordinates": [35.6762, 139.6503],
                    "icon": "bad icon!",
                    "color": "red; color:url(x)"
                }),
            ),
        ];
        let slugs = files.iter().map(|f| f.slug.clone()).collect::<Vec<_>>();
        let glint_ctx = BasesRenderContext {
            glint: true,
            files: &files,
            all_slugs: &slugs,
            content_slugs: &slugs,
            page_slug: "index",
            owner_slug: "index",
            locale: "en-US",
            link_resolution: "shortest",
            tag_pages: true,
            open_links_in_new_tab: false,
            external_link_icon: true,
            lazy_load: false,
            now_ms: 1_760_000_000_000,
        };

        let mut links = Vec::new();
        let page_html = render_bases_page(&data, &glint_ctx, &mut links);
        assert!(links.is_empty());
        assert!(page_html.contains(r#"data-view-type="map""#));
        assert!(page_html.contains(r#"data-map-inline="false""#));
        assert!(page_html.contains(r#"--bases-map-height:500px;"#));
        assert!(page_html.contains(r#"defaultZoom"#));
        assert!(page_html.contains(r#"https://tiles.example.org/light.json"#));
        assert!(page_html.contains(r#"class="internal bases-map-pin-link""#));
        assert!(page_html.contains(r#"data-slug="places/eiffel""#));
        assert!(page_html.contains(r#"data-icon="landmark""#));
        assert!(page_html.contains(r##"data-color="#e11d48""##));
        assert!(page_html.contains(r#"data-icon="coffee""#));
        assert!(page_html.contains(r#"data-color="var(--color-blue)""#));
        assert!(!page_html.contains(r#"data-slug="places/invalid""#));
        assert!(page_html.contains(" on the map</span>"));
        assert!(page_html.contains(r#"<div class="bases-map-card" hidden>"#));
        assert!(page_html.contains(r#"data-slug="places/unsafe-attrs""#));
        assert!(!page_html.contains("bad icon!"));
        assert!(!page_html.contains("url(x)"));
        assert!(!page_html.contains("data-base-sort"));

        let inline_html = render_bases_inline_html(&data, &glint_ctx, None, false, "bases-0");
        assert!(inline_html.contains(r#"data-map-inline="true""#));

        // Non-glint mode preserves upstream Quartz parity (Unknown view type).
        let parity_ctx = BasesRenderContext {
            glint: false,
            ..glint_ctx
        };
        let parity_html = render_bases_inline_html(&data, &parity_ctx, None, false, "bases-0");
        assert!(parity_html.contains("Unknown view type: map"));
    }
}
