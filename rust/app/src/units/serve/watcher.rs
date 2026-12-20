use super::*;
use std::collections::BTreeMap;

type Stamp = (SystemTime, u64);
fn stamp(path: &Path) -> io::Result<Stamp> {
    let m = fs::symlink_metadata(path)?;
    Ok((m.modified()?, m.len()))
}

#[derive(Default)]
pub(crate) struct ChangedPaths {
    pub config: bool,
    pub content: HashSet<String>,
    pub overrides: HashSet<PathBuf>,
    pub files: Option<Vec<String>>,
}
impl ChangedPaths {
    pub(super) fn any(&self) -> bool {
        self.config || !self.content.is_empty() || !self.overrides.is_empty()
    }
}

#[derive(Debug, PartialEq)]
pub(super) struct Snapshot {
    config: Stamp,
    dirs: BTreeMap<PathBuf, Option<Stamp>>,
    content: BTreeMap<String, Stamp>,
    pub(super) overrides: BTreeMap<PathBuf, Stamp>,
}

pub(super) fn snapshot(
    config: &Path,
    overrides: Option<&Path>,
    input: &Path,
) -> io::Result<Snapshot> {
    let config_stamp = stamp(config)?;
    let cfg = crate::units::pipeline::parse_config(&fs::read(config)?)?;
    let mut dirs = BTreeMap::new();
    let mut watch = |path: &Path| {
        dirs.insert(path.to_owned(), stamp(path).ok());
    };
    let manifest = discovery::discover_with_dirs(input, &cfg, |dir| {
        watch(dir);
        let ignore = dir.join(".gitignore");
        if ignore.is_file() {
            watch(&ignore);
        }
    })?;
    let mut content = BTreeMap::new();
    for rel in manifest["all"]
        .as_array()
        .ok_or(io::ErrorKind::InvalidData)?
    {
        let rel = rel.as_str().ok_or(io::ErrorKind::InvalidData)?;
        content.insert(rel.to_owned(), stamp(&input.join(rel))?);
    }
    let mut assets = BTreeMap::new();
    let base = config.parent().ok_or(io::ErrorKind::InvalidInput)?;
    for root in overrides.into_iter().map(Path::to_owned).chain(
        crate::units::assets::local::DIRS
            .iter()
            .map(|d| base.join(d)),
    ) {
        let root = root.as_path();
        watch(root);
        if root.is_dir() {
            let mut todo = vec![PathBuf::new()];
            while let Some(dir) = todo.pop() {
                for entry in fs::read_dir(root.join(&dir))? {
                    let entry = entry?;
                    let rel = dir.join(entry.file_name());
                    let ty = entry.file_type()?;
                    if ty.is_dir() {
                        watch(&entry.path());
                        todo.push(rel);
                    } else if ty.is_file() {
                        assets.insert(entry.path(), stamp(&entry.path())?);
                    }
                }
            }
        }
    }
    Ok(Snapshot {
        config: config_stamp,
        dirs,
        content,
        overrides: assets,
    })
}

impl Snapshot {
    pub(super) fn poll(
        &mut self,
        config: &Path,
        overrides: Option<&Path>,
        input: &Path,
    ) -> io::Result<ChangedPaths> {
        let mut changes = ChangedPaths {
            config: stamp(config)? != self.config,
            ..Default::default()
        };
        let mut rescan = changes.config || self.dirs.iter().any(|(p, m)| stamp(p).ok() != *m);
        if !rescan {
            for (rel, m) in &mut self.content {
                match stamp(&input.join(rel)) {
                    Ok(next) if next != *m => {
                        *m = next;
                        changes.content.insert(rel.clone());
                    }
                    Err(_) => {
                        rescan = true;
                        break;
                    }
                    _ => {}
                }
            }
            for (rel, m) in &mut self.overrides {
                match stamp(rel) {
                    Ok(next) if next != *m => {
                        *m = next;
                        changes.overrides.insert(rel.clone());
                    }
                    Err(_) => {
                        rescan = true;
                        break;
                    }
                    _ => {}
                }
            }
        }
        if rescan {
            let next = snapshot(config, overrides, input)?;
            for k in self.content.keys().chain(next.content.keys()) {
                if next.content.get(k) != self.content.get(k) {
                    changes.content.insert(k.clone());
                }
            }
            for k in self.overrides.keys().chain(next.overrides.keys()) {
                if next.overrides.get(k) != self.overrides.get(k) {
                    changes.overrides.insert(k.clone());
                }
            }
            *self = next;
        }
        if let Some(project) = config.parent() {
            changes.config |= changes.overrides.iter().any(|path| {
                let name = path.file_name().and_then(|name| name.to_str());
                let extension = path.extension().and_then(|ext| ext.to_str());
                (path.starts_with(project.join("components"))
                    && (name == Some("template.html") || extension == Some("svg")))
                    || (path.starts_with(project.join("plugins"))
                        && (name == Some("plugin.yaml") || extension == Some("html")))
            });
        }
        if changes.any() {
            changes.files = Some(self.content.keys().cloned().collect());
        }
        Ok(changes)
    }
}
