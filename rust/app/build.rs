use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

fn collect_files(dir: &Path, root: &Path, out: &mut Vec<(String, PathBuf)>) {
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = rd.filter_map(Result::ok).collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let path = entry.path();
        if path.is_dir() {
            collect_files(&path, root, out);
        } else if path.is_file() {
            let rel = path
                .strip_prefix(root)
                .expect("strip prefix")
                .to_string_lossy()
                .replace('\\', "/");
            out.push((rel, path));
        }
    }
}

fn emit_slice(out: &mut impl std::io::Write, name: &str, root: &Path) {
    println!("cargo:rerun-if-changed={}", root.display());
    let mut files = Vec::new();
    collect_files(root, root, &mut files);
    writeln!(out, "pub const {name}: &[(&str, &[u8])] = &[").unwrap();
    for (rel, abs) in &files {
        println!("cargo:rerun-if-changed={}", abs.display());
        let abs_str = abs.canonicalize().unwrap_or_else(|_| abs.clone());
        writeln!(
            out,
            "    ({:?}, include_bytes!({:?})),",
            rel,
            abs_str.to_string_lossy()
        )
        .unwrap();
    }
    writeln!(out, "];").unwrap();
}

fn emit_merged_slice(out: &mut impl std::io::Write, name: &str, roots: &[PathBuf]) {
    let mut merged = BTreeMap::new();
    for root in roots {
        println!("cargo:rerun-if-changed={}", root.display());
        let mut files = Vec::new();
        collect_files(root, root, &mut files);
        for (rel, abs) in files {
            merged.insert(rel, abs);
        }
    }
    writeln!(out, "pub const {name}: &[(&str, &[u8])] = &[").unwrap();
    for (rel, abs) in &merged {
        println!("cargo:rerun-if-changed={}", abs.display());
        let abs_str = abs.canonicalize().unwrap_or_else(|_| abs.clone());
        writeln!(
            out,
            "    ({:?}, include_bytes!({:?})),",
            rel,
            abs_str.to_string_lossy()
        )
        .unwrap();
    }
    writeln!(out, "];").unwrap();
}

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());

    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let dest = out_dir.join("embedded_assets.rs");
    let mut file = fs::File::create(&dest).expect("create embedded_assets.rs");

    let baseline = manifest_dir.join("baseline");
    for (name, dir) in [
        ("PACKED_ASSETS", "pack"),
        ("PELE_PLUGIN_ASSETS", "pele"),
        ("GLINT_STYLE_SOURCES", "styles"),
        ("COMPONENT_SOURCES", "components"),
    ] {
        emit_slice(&mut file, name, &baseline.join(dir));
    }
    emit_merged_slice(
        &mut file,
        "GLINT_STATIC_ASSETS",
        &[
            baseline.join("static"),
            manifest_dir.join("src/units/brand"),
        ],
    );
    emit_slice(
        &mut file,
        "GLINT_DEFAULTS",
        &manifest_dir.join("src/units/glint_defaults"),
    );
    emit_slice(
        &mut file,
        "DRAWING_FONTS",
        &manifest_dir.join("src/units/drawing_fonts"),
    );
    emit_slice(
        &mut file,
        "DEFAULT_FONTS",
        &manifest_dir.join("src/units/fonts"),
    );
}
