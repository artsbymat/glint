use chrono::{Datelike, NaiveDate};
use serde_json::Value;
use std::sync::LazyLock;

static LABELS: LazyLock<Value> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../baseline/resources/locales.json")).unwrap()
});

pub(super) fn supports(locale: &str) -> bool {
    LABELS.get(locale).is_some()
}

pub(super) fn labels(locale: &str) -> &'static Value {
    LABELS.get(locale).unwrap_or(&LABELS["en-US"])
}

pub(super) fn label(locale: &str, key: &str) -> &'static str {
    labels(locale)[key].as_str().unwrap()
}

pub(super) fn counted(locale: &str, key: &str, n: usize) -> String {
    let index = match n {
        1 => 0,
        2 => 1,
        _ => 2,
    };
    labels(locale)[key][index]
        .as_str()
        .unwrap()
        .replace("{}", &n.to_string())
}

// The 33-year Persian calendar cycle used by Intl for contemporary dates.
fn persian(date: NaiveDate) -> (i32, u32, u32) {
    let epoch = NaiveDate::from_ymd_opt(622, 3, 21).unwrap();
    let days = (date - epoch).num_days();
    let year = (33 * days + 3).div_euclid(12053) + 1;
    let day = days - 365 * (year - 1) - (8 * year + 21).div_euclid(33);
    let month = if day < 186 {
        day / 31
    } else {
        ((day - 6) / 30).min(11)
    };
    (
        year as i32,
        month as u32,
        (day - month * 30 - month.min(6) + 1) as u32,
    )
}

pub(super) fn date(locale: &str, date: NaiveDate) -> String {
    let (year, month, day) = match locale {
        "fa-IR" => persian(date),
        "th-TH" => (date.year() + 543, date.month0(), date.day()),
        _ => (date.year(), date.month0(), date.day()),
    };
    let text = labels(locale)["months"][month as usize]
        .as_str()
        .unwrap()
        .replace("{d}", &format!("{day:02}"))
        .replace("{y}", &year.to_string());
    let zero = match locale {
        "ar-SA" => '٠',
        "fa-IR" => '۰',
        _ => return text,
    };
    text.chars()
        .map(|ch| {
            ch.to_digit(10)
                .and_then(|d| char::from_u32(zero as u32 + d))
                .unwrap_or(ch)
        })
        .collect()
}

#[test]
fn localized_dates() {
    let sample = NaiveDate::from_ymd_opt(2025, 3, 25).unwrap();
    assert_eq!(date("fa-IR", sample), "۰۵ فروردین ۱۴۰۴");
    assert_eq!(date("th-TH", sample), "25 มี.ค. 2568");
    assert_eq!(
        persian(NaiveDate::from_ymd_opt(2025, 3, 20).unwrap()),
        (1403, 11, 30)
    );
    for locale in LABELS.as_object().unwrap().keys() {
        assert!(!date(locale, sample).is_empty());
    }
}
