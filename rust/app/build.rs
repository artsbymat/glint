use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::io::Write as _;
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
    let repo_root = manifest_dir
        .join("../..")
        .canonicalize()
        .expect("repo root");

    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let dest = out_dir.join("embedded_assets.rs");
    let mut file = fs::File::create(&dest).expect("create embedded_assets.rs");

    emit_slice(
        &mut file,
        "PACKED_ASSETS",
        &repo_root.join("rust/assets-pack"),
    );
    // Default product static assets: upstream runtime support files (giscus CSS)
    // with the glint brand logo layered over Quartz's icon and social image.
    // Fixtures and parity pass the upstream static directory explicitly instead.
    emit_merged_slice(
        &mut file,
        "QUARTZ_STATIC_ASSETS",
        &[
            repo_root.join("packages/quartz/quartz/static"),
            manifest_dir.join("src/units/brand"),
        ],
    );
    emit_slice(
        &mut file,
        "UPSTREAM_STATIC_ASSETS",
        &repo_root.join("packages/quartz/quartz/static"),
    );
    emit_slice(
        &mut file,
        "PELE_PLUGIN_ASSETS",
        &repo_root.join("packages/quartz/node_modules/pele/dist/esm"),
    );
    emit_slice(
        &mut file,
        "QUARTZ_STYLE_SOURCES",
        &repo_root.join("packages/quartz/quartz/styles"),
    );

    emit_slice(
        &mut file,
        "COMPONENT_SOURCES",
        &repo_root.join("rust/component-sources"),
    );
    emit_slice(
        &mut file,
        "GLINT_DEFAULTS",
        &manifest_dir.join("src/units/glint_defaults"),
    );
    emit_slice(
        &mut file,
        "DEFAULT_FONTS",
        &manifest_dir.join("src/units/fonts"),
    );
    let popover_scss = repo_root
        .join("packages/quartz/quartz/components/styles/popover.scss")
        .canonicalize()
        .expect("Run bash rust/setup-quartz.sh before building glint");
    println!("cargo:rerun-if-changed={}", popover_scss.display());
    writeln!(
        file,
        "pub const POPOVER_SCSS: &[u8] = include_bytes!({:?});",
        popover_scss.to_string_lossy()
    )
    .unwrap();

    let default_tpl = repo_root
        .join("packages/quartz/quartz/cli/templates/default.yaml")
        .canonicalize()
        .expect("default.yaml");
    println!("cargo:rerun-if-changed={}", default_tpl.display());
    let template = fs::read_to_string(default_tpl).expect("read Quartz template");
    let mut cfg: serde_yaml::Value = serde_yaml::from_str(&template).expect("Quartz template");
    cfg["configuration"]["assets"]["webp"] = serde_yaml::Value::Bool(false);
    // Keep authored outlines in Glint's defaults while the reference pin
    // still clears the right sidebar on folder and tag pages.
    for page_type in ["folder", "tag"] {
        let layout = cfg["layout"]["byPageType"][page_type]
            .as_mapping_mut()
            .expect("page layout");
        layout.remove("positions");
        layout.insert(
            "exclude".into(),
            serde_yaml::to_value(["reader-mode", "graph", "backlinks"]).unwrap(),
        );
    }
    let theme = cfg["configuration"]["theme"]
        .as_mapping_mut()
        .expect("theme");
    let mut palette = serde_yaml::Mapping::new();
    palette.insert("name".into(), "quartz".into());
    palette.insert(
        "colors".into(),
        theme.remove("colors").expect("theme colors"),
    );
    theme.insert("name".into(), "default".into());
    let palette = serde_yaml::to_string(&palette).unwrap();
    writeln!(file, "pub const DEFAULT_PALETTE: &str = {palette:?};").unwrap();

    cfg["plugins"]
        .as_sequence_mut()
        .expect("plugin list")
        .retain_mut(|entry| {
            let source = entry["source"].as_str().expect("plugin source");
            let name = source.strip_prefix("@quartz-community/").unwrap_or(source);
            if matches!(
                name,
                "@quartz-themes/core" | "citations" | "ox-hugo" | "roam" | "stacked-pages"
            ) {
                return false;
            }
            entry["source"] = name.into();
            true
        });
    let template = serde_yaml::to_string(&cfg).unwrap();
    writeln!(file, "pub const DEFAULT_CONFIG_YAML: &str = {template:?};").unwrap();

    let pkg_json_path = repo_root.join("packages/quartz/package.json");
    println!("cargo:rerun-if-changed={}", pkg_json_path.display());
    let version = fs::read_to_string(&pkg_json_path)
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.contains("\"version\""))
                .and_then(|l| l.split('"').nth(3))
                .map(str::to_string)
        })
        .unwrap_or_else(|| "5.5.0".to_string());
    writeln!(file, "pub const QUARTZ_VERSION: &str = {:?};", version).unwrap();
}
