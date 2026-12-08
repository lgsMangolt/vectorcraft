//! `cargo xtask clean-cache`: remove the build cache cargo never cleans up.
//!
//! Every change of fingerprint gives a crate a new folder in `target/<profile>/incremental/`
//! (`<crate>-<hash>`) and in `target/<profile>/build/<package>/<hash>/`, and cargo keeps the old
//! ones forever: in two days of work `target/` went from about 10 GB to 47 GB and filled the disk
//! (links then fail with `errno=28`). For each crate or package this keeps the [`KEEP`] newest
//! folders and anything written in the last [`RECENT`], so a build running in parallel (another
//! agent, another `CARGO_TARGET_DIR`) keeps what it is using. Removing a folder that was still
//! useful only makes cargo rebuild that piece.
//!
//! `cargo xtask ci` runs it first. `--dry-run` only lists.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// Folders kept per crate (incremental) or per package (build), newest first. Two, because a
/// crate's library and its test target each have their own incremental folder under the same name.
pub const KEEP: usize = 2;
/// Folders written this recently are never removed.
pub const RECENT: Duration = Duration::from_secs(2 * 60 * 60);

pub fn run(root: &Path, rest: &[&str]) -> Result<(), String> {
    let dry_run = rest.contains(&"--dry-run");
    let mut targets = vec![root.join("target")];
    if let Some(dir) = std::env::var_os("CARGO_TARGET_DIR").map(PathBuf::from)
        && !targets.contains(&dir)
    {
        targets.push(dir);
    }
    let now = SystemTime::now();
    let mut removed = 0usize;
    let mut bytes = 0u64;
    for target in &targets {
        for dir in stale(target, now) {
            bytes = bytes.saturating_add(size(&dir));
            removed += 1;
            if !dry_run {
                // A folder another build removed meanwhile, or one held open, is skipped: cleaning
                // up must never fail the command that runs it.
                let _ = std::fs::remove_dir_all(&dir);
            }
        }
    }
    let gb = bytes as f64 / 1_073_741_824.0;
    let verb = if dry_run { "would free" } else { "freed" };
    eprintln!("clean-cache: {removed} old cache folder(s), {verb} {gb:.2} GB");
    Ok(())
}

/// The folders under `target` to remove: in each profile's `incremental/` and `build/<package>/`,
/// all but the [`KEEP`] newest of each name, leaving out anything newer than [`RECENT`].
pub fn stale(target: &Path, now: SystemTime) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for profile in subdirs(target) {
        // incremental/<crate>-<hash>: grouped by crate.
        let mut by_crate: BTreeMap<String, Vec<PathBuf>> = BTreeMap::new();
        for dir in subdirs(&profile.join("incremental")) {
            let name = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let krate = name.rsplit_once('-').map_or(name.as_str(), |(k, _)| k).to_owned();
            by_crate.entry(krate).or_default().push(dir);
        }
        // build/<package>/<hash>: grouped by package.
        let groups = by_crate.into_values().chain(subdirs(&profile.join("build")).into_iter().map(|p| subdirs(&p)));
        for group in groups {
            out.extend(old_in_group(group, now));
        }
    }
    out
}

fn old_in_group(group: Vec<PathBuf>, now: SystemTime) -> Vec<PathBuf> {
    let mut dated: Vec<(SystemTime, PathBuf)> = group.into_iter().map(|p| (modified(&p), p)).collect();
    dated.sort_by_key(|(t, _)| std::cmp::Reverse(*t));
    dated.into_iter().skip(KEEP).filter(|(t, _)| now.duration_since(*t).is_ok_and(|age| age > RECENT)).map(|(_, p)| p).collect()
}

fn subdirs(dir: &Path) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    rd.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).map(|e| e.path()).collect()
}

/// When the folder was last written. An unreadable time counts as now, so it is kept.
fn modified(path: &Path) -> SystemTime {
    std::fs::metadata(path).and_then(|m| m.modified()).unwrap_or_else(|_| SystemTime::now())
}

fn size(path: &Path) -> u64 {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return 0;
    };
    if !meta.is_dir() {
        return meta.len();
    }
    let Ok(rd) = std::fs::read_dir(path) else {
        return 0;
    };
    rd.flatten().fold(0u64, |acc, e| acc.saturating_add(size(&e.path())))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    struct TempDir(PathBuf);
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn temp(name: &str) -> TempDir {
        let dir = std::env::temp_dir().join(format!("xtask-clean-cache-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        TempDir(dir)
    }

    /// The folder opened so its time can be set (Windows opens a folder only with
    /// FILE_FLAG_BACKUP_SEMANTICS).
    fn open_dir(path: &Path) -> fs::File {
        let mut o = fs::OpenOptions::new();
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            o.write(true).custom_flags(0x0200_0000);
        }
        #[cfg(not(windows))]
        o.read(true);
        o.open(path).unwrap()
    }

    /// A cache folder last written `hours_ago` hours before `now`.
    fn folder(path: &Path, now: SystemTime, hours_ago: u64) {
        fs::create_dir_all(path).unwrap();
        fs::write(path.join("x"), b"1234").unwrap();
        let when = now - Duration::from_secs(hours_ago * 3600);
        open_dir(path).set_modified(when).unwrap();
    }

    #[test]
    fn keeps_the_two_newest_per_crate_and_anything_recent() {
        let tmp = temp("incremental");
        let now = SystemTime::now();
        let inc = tmp.0.join("debug").join("incremental");
        for (name, hours) in [("vectorcraft_pdf-a", 50), ("vectorcraft_pdf-b", 40), ("vectorcraft_pdf-c", 30), ("vectorcraft_pdf-d", 20)] {
            folder(&inc.join(name), now, hours);
        }
        // Old but alone: kept. Old, third newest, but written an hour ago: kept.
        folder(&inc.join("xtask-e"), now, 100);
        folder(&inc.join("egui-f"), now, 1);
        folder(&inc.join("egui-g"), now, 1);
        folder(&inc.join("egui-h"), now, 1);

        let mut gone: Vec<String> = stale(&tmp.0, now).iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
        gone.sort();
        assert_eq!(gone, ["vectorcraft_pdf-a", "vectorcraft_pdf-b"]);
    }

    #[test]
    fn build_folders_are_grouped_by_package() {
        let tmp = temp("build");
        let now = SystemTime::now();
        let build = tmp.0.join("debug").join("build");
        for (hash, hours) in [("h1", 30), ("h2", 20), ("h3", 10)] {
            folder(&build.join("vectorcraft-text").join(hash), now, hours);
        }
        folder(&build.join("ring").join("r1"), now, 30);
        folder(&build.join("ring").join("r2"), now, 20);

        let gone = stale(&tmp.0, now);
        assert_eq!(gone, [build.join("vectorcraft-text").join("h1")]);
    }

    #[test]
    fn dry_run_removes_nothing_and_a_missing_target_is_fine() {
        let tmp = temp("dry");
        let now = SystemTime::now();
        let inc = tmp.0.join("target").join("debug").join("incremental");
        for (name, hours) in [("a-1", 30), ("a-2", 20), ("a-3", 10)] {
            folder(&inc.join(name), now, hours);
        }
        run(&tmp.0, &["--dry-run"]).unwrap();
        assert!(inc.join("a-1").exists());
        assert!(stale(&tmp.0.join("no-such-target"), now).is_empty());
    }
}
