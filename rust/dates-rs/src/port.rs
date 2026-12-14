//! The Rust port of `dates.ts`.

#![forbid(unsafe_code)]

use chrono::{DateTime, Days, FixedOffset, Local, NaiveDate, NaiveDateTime, NaiveTime, TimeZone};
use serde_json::{Value as V, json};

fn parse_tz(tz: &str) -> Option<FixedOffset> {
    if matches!(tz, "Z" | "z" | "GMT" | "UTC") {
        return FixedOffset::east_opt(0);
    }
    tz.parse::<FixedOffset>().ok()
}

fn parse_time(tp: &str) -> Option<(NaiveTime, Option<FixedOffset>)> {
    if tp.is_empty() {
        return Some((NaiveTime::from_hms_opt(0, 0, 0)?, None));
    }
    let (raw_t, tz) = if let Some(b) = tp.strip_suffix(['Z', 'z']) {
        (b, Some(FixedOffset::east_opt(0)?))
    } else if let Some(pos) = tp.rfind(['+', '-']) {
        (&tp[..pos], Some(parse_tz(&tp[pos..])?))
    } else {
        (tp, None)
    };
    let time = ["%H:%M:%S%.f", "%H:%M:%S", "%H:%M"]
        .iter()
        .find_map(|f| NaiveTime::parse_from_str(raw_t, f).ok())?;
    Some((time, tz))
}

fn parse_iso_rollover(s: &str) -> Option<i64> {
    let (dp, tp) = s.split_once(['T', 't', ' ']).unwrap_or((s, ""));
    let p: Vec<&str> = dp.split(['-', '/']).collect();
    let y_ok = p.first().is_some_and(|y| {
        y.len() == 4 || (matches!(y.as_bytes().first(), Some(b'+' | b'-')) && y.len() == 7)
    });
    if p.len() != 3 || !y_ok {
        return None;
    }
    let (y, m, d): (i32, u32, u32) = (p[0].parse().ok()?, p[1].parse().ok()?, p[2].parse().ok()?);
    let date = (1..=12)
        .contains(&m)
        .then(|| (1..=31).contains(&d))
        .filter(|&ok| ok)
        .and_then(|_| {
            NaiveDate::from_ymd_opt(y, m, 1)?.checked_add_days(Days::new(u64::from(d - 1)))
        })?;
    let (time, tz) = parse_time(tp)?;
    let ndt = NaiveDateTime::new(date, time);
    match tz {
        Some(off) => Some(off.from_local_datetime(&ndt).single()?.timestamp_millis()),
        None => Some(
            Local
                .from_local_datetime(&ndt)
                .earliest()?
                .timestamp_millis(),
        ),
    }
}

fn parse_date_string(raw: &str) -> Option<i64> {
    let b = raw.as_bytes();
    let owned;
    let s = if b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && b.iter()
            .enumerate()
            .all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
    {
        owned = format!("{raw}T00:00:00");
        owned.as_str()
    } else {
        raw.trim()
    };
    if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
        return Some(dt.timestamp_millis());
    }
    let rfc = s
        .strip_suffix(" GMT")
        .or_else(|| s.strip_suffix(" UTC"))
        .map(|p| format!("{p} +0000"));
    if let Ok(dt) = DateTime::parse_from_rfc2822(rfc.as_deref().unwrap_or(s)) {
        return Some(dt.timestamp_millis());
    }
    parse_iso_rollover(s).or_else(|| {
        ["%B %e, %Y", "%b %e, %Y", "%B %d, %Y", "%b %d, %Y"]
            .iter()
            .find_map(|f| NaiveDate::parse_from_str(s, f).ok())
            .and_then(|d| {
                Local
                    .from_local_datetime(&d.and_hms_opt(0, 0, 0)?)
                    .earliest()
            })
            .map(|dt| dt.timestamp_millis())
    })
}

fn parse_date_value(v: Option<&V>) -> V {
    let Some(val) = v else { return V::Null };
    let ms = match val {
        V::Null => return V::Null,
        V::String(s) if s.is_empty() => return V::Null,
        V::String(s) => parse_date_string(s),
        V::Number(n) => n
            .as_f64()
            .filter(|f| f.is_finite() && f.abs() <= 8_640_000_000_000_000.0)
            .map(|f| f.trunc() as i64),
        _ => None,
    };
    match ms {
        Some(t) if t != 0 => json!({"ms": t}),
        _ => json!({"invalid": true}),
    }
}

fn git_relative_path(wd: &str, fp: &str) -> String {
    fn norm(p: &str) -> Vec<&str> {
        p.split('/').fold(Vec::new(), |mut a, s| {
            if s == ".." {
                a.pop();
            } else if !s.is_empty() && s != "." {
                a.push(s);
            }
            a
        })
    }
    let (from, to) = (norm(wd), norm(fp));
    let c = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
    vec![".."; from.len() - c]
        .into_iter()
        .chain(to[c..].iter().copied())
        .collect::<Vec<_>>()
        .join("/")
}

/// Port of `dates` (`dates.ts`).
pub fn dates(raw: String) -> Result<String, String> {
    let Ok(V::Array(items)) = serde_json::from_str::<V>(&raw) else {
        return Ok("null".into());
    };
    let (Some(op), Some(d)) = (
        items.first().and_then(V::as_str),
        items.get(1).and_then(V::as_object),
    ) else {
        return Ok("null".into());
    };
    let out = match op {
        "parseDate" => parse_date_value(d.get("value")),
        "gitRel" => match (
            d.get("workdir").and_then(V::as_str),
            d.get("filePath").and_then(V::as_str),
        ) {
            (Some(w), Some(f)) if w.starts_with('/') && f.starts_with('/') => {
                json!(git_relative_path(w, f))
            }
            _ => return Ok("null".into()),
        },
        _ => V::Null,
    };
    serde_json::to_string(&out).map_err(|e| e.to_string())
}
