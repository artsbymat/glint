use dates_rs::port::dates;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::UNIX_EPOCH;

pub fn run(command: &str, matches: &clap::ArgMatches) -> ExitCode {
    super::og::run(command, matches)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DateSource {
    Frontmatter,
    Git,
    Filesystem,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FileDates {
    pub created_ms: i64,
    pub modified_ms: i64,
    pub published_ms: i64,
    #[serde(deserialize_with = "deserialize_fallback_dates")]
    pub fallback_dates: Vec<&'static str>,
    pub default_date_type: String,
}

pub(super) fn deserialize_fallback_dates<'de, D>(
    deserializer: D,
) -> Result<Vec<&'static str>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    use serde::{Deserialize, de::Error};
    Vec::<String>::deserialize(deserializer)?
        .iter()
        .map(|date| match date.as_str() {
            "created" => Ok("created"),
            "modified" => Ok("modified"),
            "published" => Ok("published"),
            _ => Err(D::Error::custom("unknown fallback date")),
        })
        .collect()
}

pub fn parse_date_value(value: &Value) -> Option<i64> {
    let out = dates(json!(["parseDate", {"value": value}]).to_string()).ok()?;
    let parsed: Value = serde_json::from_str(&out).ok()?;
    parsed.get("ms").and_then(Value::as_i64)
}

pub fn real_path_or_resolved(path: &Path) -> PathBuf {
    std::fs::canonicalize(path)
        .unwrap_or_else(|_| std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf()))
}

fn discover_workdir(dir: &Path) -> Option<PathBuf> {
    for ancestor in dir.ancestors() {
        let dot_git = ancestor.join(".git");
        if dot_git.exists() {
            return Some(real_path_or_resolved(ancestor));
        }
    }
    None
}

fn index_git_modified_ms(workdir: &Path) -> HashMap<String, i64> {
    let Ok(output) = Command::new("git")
        .arg("-C")
        .arg(workdir)
        .args([
            "log",
            "--no-merges",
            "--name-only",
            "-z",
            "--format=__TS__%ct",
        ])
        .output()
    else {
        return HashMap::new();
    };
    if !output.status.success() {
        return HashMap::new();
    }

    let mut latest: HashMap<String, i64> = HashMap::new();
    let mut current_ms: Option<i64> = None;
    for raw in output.stdout.split(|b| *b == 0) {
        let token = String::from_utf8_lossy(raw);
        let token = token.trim_matches(|c| c == '\n' || c == '\r');
        if token.is_empty() {
            continue;
        }
        // Git separates the `--format` header of a commit from its NUL-delimited path list with '\n'.
        for part in token.split('\n') {
            if part.is_empty() {
                continue;
            }
            if let Some(ts) = part.strip_prefix("__TS__") {
                current_ms = ts.parse::<i64>().ok().map(|sec| sec * 1000);
            } else if let Some(ms) = current_ms {
                latest.entry(part.to_string()).or_insert(ms);
            }
        }
    }
    latest
}

#[derive(Default)]
pub struct GitRepoCache {
    workdirs: HashMap<PathBuf, Option<PathBuf>>,
    modified_by_workdir: HashMap<PathBuf, HashMap<String, i64>>,
}

impl GitRepoCache {
    pub fn workdir_for(&mut self, dir: &Path) -> Option<&PathBuf> {
        if !self.workdirs.contains_key(dir) {
            self.workdirs
                .insert(dir.to_path_buf(), discover_workdir(dir));
        }
        self.workdirs.get(dir).and_then(|v| v.as_ref())
    }

    pub fn latest_modified_ms(&mut self, file_path: &Path) -> Option<i64> {
        let real_fp = real_path_or_resolved(file_path);
        let dir = real_fp.parent()?;
        let workdir = self.workdir_for(dir)?.clone();
        if !self.modified_by_workdir.contains_key(&workdir) {
            let indexed = index_git_modified_ms(&workdir);
            self.modified_by_workdir.insert(workdir.clone(), indexed);
        }
        let rel_out = dates(
            json!(["gitRel", {
                "workdir": workdir.to_string_lossy(),
                "filePath": real_fp.to_string_lossy()
            }])
            .to_string(),
        )
        .ok()?;
        let rel: String = serde_json::from_str(&rel_out).ok()?;
        if rel.is_empty() || rel.starts_with("../") || rel == ".." {
            return None;
        }
        self.modified_by_workdir
            .get(&workdir)
            .and_then(|map| map.get(&rel).copied())
    }
}

fn system_time_ms(res: std::io::Result<std::time::SystemTime>) -> Option<i64> {
    let t = res.ok()?;
    let dur = t.duration_since(UNIX_EPOCH).ok()?;
    let ms = i64::try_from(dur.as_millis()).ok()?;
    (ms > 0).then_some(ms)
}

pub fn resolve_file_dates(
    full_path: &Path,
    frontmatter: Option<&Value>,
    priority: &[DateSource],
    default_date_type: &str,
    now_ms: i64,
    git_cache: &mut GitRepoCache,
) -> FileDates {
    let mut created: Option<i64> = None;
    let mut modified: Option<i64> = None;
    let mut published: Option<i64> = None;

    for source in priority {
        match source {
            DateSource::Filesystem => {
                if let Ok(meta) = std::fs::metadata(full_path) {
                    if created.is_none() {
                        created = system_time_ms(meta.created());
                    }
                    if modified.is_none() {
                        modified = system_time_ms(meta.modified());
                    }
                }
            }
            DateSource::Frontmatter => {
                if let Some(fm) = frontmatter.and_then(Value::as_object) {
                    if created.is_none() {
                        created = fm.get("created").and_then(parse_date_value);
                    }
                    if modified.is_none() {
                        modified = fm.get("modified").and_then(parse_date_value);
                    }
                    if published.is_none() {
                        published = fm.get("published").and_then(parse_date_value);
                    }
                }
            }
            DateSource::Git => {
                if modified.is_none() {
                    modified = git_cache.latest_modified_ms(full_path);
                }
            }
        }
    }

    let mut fallback_dates = Vec::new();
    let created_ms = created.unwrap_or_else(|| {
        fallback_dates.push("created");
        now_ms
    });
    let modified_ms = modified.unwrap_or_else(|| {
        fallback_dates.push("modified");
        now_ms
    });
    let published_ms = published.unwrap_or_else(|| {
        fallback_dates.push("published");
        now_ms
    });

    FileDates {
        created_ms,
        modified_ms,
        published_ms,
        fallback_dates,
        default_date_type: default_date_type.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::{DateSource, GitRepoCache, resolve_file_dates};
    use dates_rs::port::dates;
    use serde_json::{Value, json};
    use std::path::Path;

    fn call(op: &str, payload: Value) -> Value {
        let out = dates(json!([op, payload]).to_string()).unwrap();
        serde_json::from_str(&out).unwrap()
    }

    #[test]
    fn parses_dates_with_v8_rollover_and_epoch_rules() {
        assert_eq!(call("parseDate", json!({"value": ""})), Value::Null);
        assert_eq!(
            call("parseDate", json!({"value": Value::Null})),
            Value::Null
        );
        assert_eq!(
            call("parseDate", json!({"value": 0})),
            json!({"invalid": true})
        );
        assert_eq!(
            call("parseDate", json!({"value": "1970-01-01T00:00:00Z"})),
            json!({"invalid": true})
        );
        assert_eq!(
            call("parseDate", json!({"value": "2024-02-30T00:00:00Z"})),
            json!({"ms": 1709251200000_i64})
        );
        assert_eq!(
            call("parseDate", json!({"value": "+002026-11-25T10:00:00Z"})),
            json!({"ms": 1795600800000_i64})
        );
        assert_eq!(
            call(
                "gitRel",
                json!({"workdir": "/repo", "filePath": "/repo/content/a.md"})
            ),
            json!("content/a.md")
        );
    }

    #[test]
    fn reads_docs_filesystem_mtime_natively() {
        let doc = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../packages/quartz/docs/features/Latex.md");
        let meta = std::fs::metadata(&doc).expect("Latex.md must exist");
        let modified_ms = meta
            .modified()
            .unwrap()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as i64;
        assert!(modified_ms > 0);
        assert_eq!(
            call("parseDate", json!({"value": modified_ms})),
            json!({"ms": modified_ms})
        );
    }

    #[test]
    fn resolves_priority_frontmatter_git_and_filesystem_natively() {
        use std::process::Command;

        let dir = std::env::temp_dir().join(format!("quartz-dates-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let git_ok = Command::new("git")
            .arg("init")
            .arg("-q")
            .arg(&dir)
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        assert!(git_ok);

        let tracked = dir.join("note.md");
        std::fs::write(&tracked, "# Tracked").unwrap();
        assert!(
            Command::new("git")
                .args(["-C", dir.to_str().unwrap(), "add", "note.md"])
                .status()
                .unwrap()
                .success()
        );
        let commit_epoch = "1750000000";
        assert!(
            Command::new("git")
                .args([
                    "-C",
                    dir.to_str().unwrap(),
                    "-c",
                    "user.name=Test",
                    "-c",
                    "user.email=test@example.com",
                    "commit",
                    "-q",
                    "-m",
                    "init",
                ])
                .env("GIT_AUTHOR_DATE", format!("{commit_epoch} +0000"))
                .env("GIT_COMMITTER_DATE", format!("{commit_epoch} +0000"))
                .status()
                .unwrap()
                .success()
        );

        let untracked = dir.join("untracked.md");
        std::fs::write(&untracked, "# Untracked").unwrap();

        let mut cache = GitRepoCache::default();
        let priority = [
            DateSource::Frontmatter,
            DateSource::Git,
            DateSource::Filesystem,
        ];
        let now_ms = 1_800_000_000_000_i64;

        // Tracked file without frontmatter gets modified from git commit timestamp.
        let tracked_dates =
            resolve_file_dates(&tracked, None, &priority, "modified", now_ms, &mut cache);
        assert_eq!(tracked_dates.modified_ms, 1_750_000_000_000_i64);
        assert_eq!(tracked_dates.published_ms, now_ms);
        assert!(tracked_dates.fallback_dates.contains(&"published"));

        // Frontmatter takes priority over git and filesystem.
        let fm = json!({
            "created": "2024-01-15T12:00:00Z",
            "modified": "2024-06-01T00:00:00Z",
            "published": "2024-06-02T00:00:00Z"
        });
        let fm_dates = resolve_file_dates(
            &tracked,
            Some(&fm),
            &priority,
            "modified",
            now_ms,
            &mut cache,
        );
        assert_eq!(fm_dates.fallback_dates, Vec::<&str>::new());
        assert_ne!(fm_dates.modified_ms, 1_750_000_000_000_i64);

        // Untracked file falls back to filesystem modified time.
        let fs_mtime =
            super::system_time_ms(std::fs::metadata(&untracked).unwrap().modified()).unwrap();
        let untracked_dates =
            resolve_file_dates(&untracked, None, &priority, "modified", now_ms, &mut cache);
        assert_eq!(untracked_dates.modified_ms, fs_mtime);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
