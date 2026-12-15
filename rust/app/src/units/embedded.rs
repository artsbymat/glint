include!(concat!(env!("OUT_DIR"), "/embedded_assets.rs"));

pub fn lookup(table: &'static [(&'static str, &'static [u8])], key: &str) -> Option<&'static [u8]> {
    table.iter().find_map(|(k, v)| (*k == key).then_some(*v))
}
