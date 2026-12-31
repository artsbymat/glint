use super::*;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

type Hash = [u8; 32];
type Inventory = BTreeMap<PathBuf, Hash>;

#[derive(Debug)]
pub(super) struct CleanBuildRequired(pub(super) &'static str);

impl std::fmt::Display for CleanBuildRequired {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}

impl std::error::Error for CleanBuildRequired {}

fn clean_build_required(err: &io::Error) -> bool {
    err.get_ref()
        .is_some_and(|err| err.is::<CleanBuildRequired>())
}

#[derive(Deserialize, Serialize)]
struct Snapshot {
    build: Hash,
    now_ms: i64,
    inputs: BTreeMap<String, Hash>,
    outputs: Inventory,
    preview: Preview,
}

#[derive(Deserialize, Serialize)]
struct Current {
    slot: bool,
    state: Hash,
}

fn hash_file(path: &Path) -> io::Result<Hash> {
    let mut digest = Sha256::new();
    io::copy(&mut fs::File::open(path)?, &mut digest)?;
    Ok(digest.finalize().into())
}

fn collect_files(root: &Path, rel: &Path, files: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in fs::read_dir(root.join(rel))? {
        let entry = entry?;
        let path = rel.join(entry.file_name());
        let kind = entry.file_type()?;
        if kind.is_dir() {
            collect_files(root, &path, files)?;
        } else if kind.is_file() {
            files.push(path);
        } else {
            return Err(io::Error::other(
                "Cache inventory contains a non-regular file",
            ));
        }
    }
    Ok(())
}

fn hash_files<P: AsRef<Path> + Send>(
    root: &Path,
    paths: Vec<P>,
    jobs: usize,
) -> io::Result<Vec<(P, Hash)>> {
    parallel::map(
        paths,
        jobs,
        || (),
        |_, _, path| {
            let hash = hash_file(&root.join(path.as_ref()))?;
            Ok((path, hash))
        },
    )
}

// Keep traversal and duplicate checks serial. Hash independent regular files
// with the same bounded workers as the renderer, then preserve sorted keys.
fn inventory(root: &Path, mut known: Inventory, jobs: usize) -> io::Result<Inventory> {
    let mut paths = Vec::new();
    collect_files(root, Path::new(""), &mut paths)?;
    paths.retain(|path| !known.contains_key(path));
    let entries = hash_files(root, paths, jobs)?;
    known.extend(entries);
    Ok(known)
}

fn asset_inputs(path: Option<&Path>, manifests: &Inventory) -> io::Result<Option<Inventory>> {
    let Some(path) = path else { return Ok(None) };
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() => {
            // Fingerprint the exact bytes used to resolve enabled plugins.
            let files = manifests
                .iter()
                .filter_map(|(manifest, hash)| {
                    manifest
                        .strip_prefix(path)
                        .ok()
                        .map(|rel| (rel.to_owned(), *hash))
                })
                .collect();
            inventory(path, files, 1).map(Some)
        }
        Ok(meta) if meta.is_file() => {
            Ok(Some(BTreeMap::from([(PathBuf::new(), hash_file(path)?)])))
        }
        Ok(_) => Err(io::Error::other(
            "Cannot fingerprint a non-regular asset input",
        )),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(err),
    }
}

fn build_key(spec: &ProjectSpec, cfg: &PipelineConfig) -> io::Result<Hash> {
    let manifests = cfg
        .asset_inputs
        .plugins
        .iter()
        .map(|plugin| (plugin.dir.join("plugin.yaml"), plugin.manifest_hash))
        .collect();
    let project = spec
        .config_path
        .parent()
        .ok_or(io::ErrorKind::InvalidInput)?;
    let local: Vec<_> = super::super::assets::local::DIRS
        .iter()
        .map(|name| project.join(name))
        .collect();
    let assets = [
        spec.overrides_dir.as_deref(),
        spec.static_dir.as_deref(),
        spec.pack_dir.as_deref(),
        spec.icon_path.as_deref(),
        spec.pele_dir.as_deref(),
    ]
    .into_iter()
    .chain(local.iter().map(|p| Some(p.as_path())))
    .map(|path| asset_inputs(path, &manifests))
    .collect::<io::Result<Vec<_>>>()?;
    let timezone = std::env::var("TZ").ok();
    let footer_year = footer_year();
    let mut digest = Sha256::new();
    serde_json::to_writer(
        &mut digest,
        &(
            hash_file(&std::env::current_exe()?)?,
            std::env::consts::OS,
            cfg.asset_inputs.config_hash,
            &spec.base_url_override,
            &spec.preview_base_path,
            spec.no_og,
            footer_year,
            timezone,
            hash_file(Path::new("/etc/localtime")).ok(),
            assets,
        ),
    )?;
    Ok(digest.finalize().into())
}

fn slot(root: &Path, second: bool) -> PathBuf {
    root.join(if second { "snapshot-b" } else { "snapshot-a" })
}

fn read_snapshot(root: &Path, current: &Current, build: Hash, jobs: usize) -> io::Result<Snapshot> {
    let slot = slot(root, current.slot);
    let data = fs::read(slot.join("state.json"))?;
    if Hash::from(Sha256::digest(&data)) != current.state {
        return Err(io::Error::other("Cache state checksum differs"));
    }
    let snapshot: Snapshot = serde_json::from_slice(&data)?;
    if snapshot.build != build || snapshot.preview.resources.is_none() {
        return Err(io::Error::other("Cache build inputs differ"));
    }
    let actual = inventory(&slot.join("site"), Inventory::new(), jobs)?;
    if snapshot.outputs != actual {
        return Err(io::Error::other("Cached output inventory differs"));
    }
    Ok(snapshot)
}

fn copy_file(from: &Path, to: &Path, rel: &Path) -> io::Result<()> {
    if rel
        .components()
        .any(|part| !matches!(part, std::path::Component::Normal(_)))
    {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let dest = to.join(rel);
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::copy(from.join(rel), dest)?;
    Ok(())
}

fn overlap(a: &Path, b: &Path) -> bool {
    a.starts_with(b) || b.starts_with(a)
}

fn resolved(path: &Path) -> io::Result<PathBuf> {
    match path.canonicalize() {
        Ok(path) => Ok(path),
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            let parent = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
            let name = path.file_name().ok_or(io::ErrorKind::InvalidInput)?;
            Ok(resolved(parent)?.join(name))
        }
        Err(err) => Err(err),
    }
}

fn validate_paths(spec: &ProjectSpec, root: &Path, output: &Path) -> io::Result<()> {
    let root = resolved(root)?;
    let output = resolved(output)?;
    let project = spec
        .config_path
        .parent()
        .ok_or(io::ErrorKind::InvalidInput)?;
    let local = super::super::assets::local::DIRS.map(|dir| project.join(dir));
    for source in [
        Some(&spec.content_dir),
        Some(&spec.config_path),
        spec.overrides_dir.as_ref(),
        spec.static_dir.as_ref(),
        spec.pack_dir.as_ref(),
        spec.icon_path.as_ref(),
        spec.pele_dir.as_ref(),
    ]
    .into_iter()
    .flatten()
    .chain(local.iter())
    {
        let source = resolved(source)?;
        if overlap(&root, &source) || overlap(&output, &source) {
            return Err(io::Error::other("Cache or output overlaps a project input"));
        }
    }
    if overlap(&root, &output) {
        return Err(io::Error::other("Cache and output directories overlap"));
    }
    Ok(())
}

fn clean_build(
    spec: &ProjectSpec,
    cfg: &mut PipelineConfig,
    output: &Path,
    report: impl Fn(&Path, &BuildStats, usize) -> io::Result<()>,
    reason: impl std::fmt::Display,
) -> io::Result<()> {
    println!("Build cache fallback: {reason}");
    let mut og = (!spec.no_og).then(|| OgCache::new(output));
    let stats = crate::progress::phases(|phase| {
        build_resolved(spec, cfg, output, None, phase, og.as_mut(), None)
    })?;
    let mut files = HashSet::new();
    super::super::serve::collect(output, Path::new(""), &mut files)?;
    report(output, &stats, files.len())
}

pub(crate) fn run(
    verbose: bool,
    spec: &ProjectSpec,
    mut cfg: PipelineConfig,
    output: &Path,
    root: &Path,
    report: impl Fn(&Path, &BuildStats, usize) -> io::Result<()>,
) -> io::Result<()> {
    validate_paths(spec, root, output)?;
    let now_ms = spec.fixed_now_ms.unwrap_or_else(resolve_now_ms);
    let spec = &ProjectSpec {
        fixed_now_ms: Some(now_ms),
        ..spec.clone()
    };
    if !cfg.build_hooks.is_empty() {
        return clean_build(
            spec,
            &mut cfg,
            output,
            report,
            "enabled Markdown hooks require a clean build",
        );
    }
    if cfg.multilingual.is_some() || spec.check_links {
        return clean_build(
            spec,
            &mut cfg,
            output,
            report,
            "configuration requires a clean build",
        );
    }
    let build = match build_key(spec, &cfg) {
        Ok(key) => key,
        Err(err) => return clean_build(spec, &mut cfg, output, report, err),
    };
    fs::create_dir_all(root)?;
    let root = root.canonicalize()?;
    let lock = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(root.join("lock"))?;
    lock.lock()?;
    let current = match fs::read(root.join("current.json"))
        .and_then(|data| serde_json::from_slice::<Current>(&data).map_err(io::Error::from))
    {
        Ok(current) => Some(current),
        Err(err) if err.kind() == io::ErrorKind::NotFound => None,
        Err(err) => {
            println!("Build cache fallback: cannot read snapshot pointer: {err}");
            None
        }
    };
    let previous = current.as_ref().and_then(|current| {
        match read_snapshot(&root, current, build, spec.worker_count()) {
            Ok(snapshot) => Some(snapshot),
            Err(err) => {
                println!("Build cache fallback: {err}");
                None
            }
        }
    });
    if verbose || !crate::terminal::out() {
        println!(
            "Build cache {}",
            if previous.is_some() { "hit" } else { "miss" }
        );
    }

    let next_slot = current.as_ref().is_none_or(|current| !current.slot);
    let next = slot(&root, next_slot);
    prepare_clean_output_dir(spec, &next)?;
    let stage = next.join("site");
    let files: Vec<String> =
        serde_json::from_value(discover(&spec.content_dir, &cfg.raw_config)?["all"].take())?;
    let inputs: BTreeMap<_, _> = hash_files(&spec.content_dir, files.clone(), spec.worker_count())?
        .into_iter()
        .collect();
    let mut changes = super::super::serve::ChangedPaths::default();
    let restored = previous.is_some();
    let previous_site = slot(&root, !next_slot).join("site");
    let mut state = if let Some(previous) = previous {
        changes.content.extend(
            inputs
                .keys()
                .chain(previous.inputs.keys())
                .filter(|rel| inputs.get(*rel) != previous.inputs.get(*rel))
                .cloned(),
        );
        let mut preview = previous.preview;
        preview.refresh_bases = previous.now_ms != now_ms;
        for (rel, metadata) in &mut preview.metadata {
            metadata.file_path = spec.content_dir.join(rel);
        }
        preview
    } else {
        Preview::new(&previous_site)
    };
    state.root = previous_site.clone();
    state.persistent = true;
    changes.files = Some(files.clone());
    state.begin(changes);

    let mut og = (!spec.no_og).then(|| OgCache::new(output));
    let result = crate::progress::phases(|phase| {
        let result = build_resolved(
            spec,
            &mut cfg,
            &stage,
            None,
            phase,
            og.as_mut(),
            Some(&mut state),
        )
        .and_then(|stats| {
            for rel in &state.keep {
                if !stage.join(rel).is_file() {
                    copy_file(&previous_site, &stage, rel)?;
                }
            }
            Ok(stats)
        });
        if let Err(err) = &result
            && restored
            && !clean_build_required(err)
        {
            println!("Build cache fallback: {err}");
            state = Preview::new(&previous_site);
            state.persistent = true;
            state.changes.files = Some(files);
            build_resolved(
                spec,
                &mut cfg,
                &stage,
                None,
                phase,
                og.as_mut(),
                Some(&mut state),
            )
        } else {
            result
        }
    });
    if let Err(err) = &result
        && clean_build_required(err)
    {
        return clean_build(spec, &mut cfg, output, report, err);
    }
    let stats = result?;
    if verbose || !crate::terminal::out() {
        println!(
            "Build cache work: parsed {}, transformed {}, rendered {}",
            state.parsed, state.transformed, state.rendered
        );
    }
    let outputs = inventory(&stage, Inventory::new(), spec.worker_count())?;
    prepare_clean_output_dir(spec, output)?;
    // The inventory contains unique relative paths. Wait for every copy
    // before reporting success or committing the next snapshot.
    parallel::map(
        outputs.keys().collect(),
        spec.worker_count(),
        || (),
        |_, _, rel| copy_file(&stage, output, rel),
    )?;

    report(output, &stats, outputs.len())?;

    // Metadata predates publication filtering and password removal. Drop it even
    // for excluded notes. Missing summaries force fresh encryption on restore.
    if let Some(opts) = cfg.plugin_options("encrypted-pages") {
        let field = opts["passwordField"].as_str().unwrap_or("password");
        state.metadata.retain(|_, meta| {
            [&meta.frontmatter, &meta.raw_frontmatter]
                .into_iter()
                .all(|props| {
                    props
                        .get(field)
                        .is_none_or(|v| v.is_null() || v.as_str() == Some(""))
                })
        });
        state.summaries.retain(|_, doc| !doc.encrypted);
    }
    let snapshot = Snapshot {
        build,
        now_ms,
        inputs,
        outputs,
        preview: state,
    };
    let data = serde_json::to_vec(&snapshot)?;
    let state = Sha256::digest(&data).into();
    fs::write(next.join("state.json"), data)?;
    let pending = root.join("pending.json");
    fs::write(
        &pending,
        serde_json::to_vec(&Current {
            slot: next_slot,
            state,
        })?,
    )?;
    fs::rename(pending, root.join("current.json"))?;
    // Readers take the same lock, so the previous slot is now safe to discard.
    let _ = fs::remove_dir_all(slot(&root, !next_slot));
    Ok(())
}
