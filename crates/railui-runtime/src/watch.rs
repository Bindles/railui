use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

/// 64-bit FNV-1a content hash. It gives a stable fingerprint without a new
/// dependency. A collision could hide an edit until the next content change;
/// the chance is negligible for small screen files.
type Fingerprint = u64;

fn fingerprint(bytes: &[u8]) -> Fingerprint {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn scan(dir: &Path) -> BTreeMap<PathBuf, Fingerprint> {
    let mut out = BTreeMap::new();
    let Ok(entries) = fs::read_dir(dir) else {
        return out;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let Ok(contents) = fs::read(&path) else {
            continue;
        };
        out.insert(path, fingerprint(&contents));
    }
    out
}

/// Fingerprints `screens/*.json` by content hash.
///
/// Reading the content on each poll detects same-size rewrites even when the
/// modification time does not change. Files that cannot be read are skipped.
pub struct ScreenWatcher {
    dir: PathBuf,
    fingerprints: BTreeMap<PathBuf, Fingerprint>,
}

impl ScreenWatcher {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        let dir = dir.into();
        let fingerprints = scan(&dir);
        Self { dir, fingerprints }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Returns changed, added, or removed paths; `None` when nothing changed.
    pub fn poll(&mut self) -> Option<Vec<PathBuf>> {
        let current = scan(&self.dir);
        if current == self.fingerprints {
            return None;
        }
        let mut changed = Vec::new();
        for (path, fingerprint) in &current {
            if self.fingerprints.get(path) != Some(fingerprint) {
                changed.push(path.clone());
            }
        }
        for path in self.fingerprints.keys() {
            if !current.contains_key(path) {
                changed.push(path.clone());
            }
        }
        changed.sort();
        changed.dedup();
        self.fingerprints = current;
        Some(changed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_screens_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("railui-watch-{tag}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn unchanged_dir_returns_none() {
        let dir = temp_screens_dir("unchanged");
        fs::write(dir.join("posts.list.json"), "{}").unwrap();
        let mut watcher = ScreenWatcher::new(&dir);
        assert_eq!(watcher.poll(), None);
        assert_eq!(watcher.poll(), None);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn detects_same_size_rewrite_with_unchanged_mtime() {
        use std::io::Write;
        use std::time::Duration;

        let dir = temp_screens_dir("same-size");
        let a = dir.join("posts.list.json");
        let fixed_time = UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        fs::write(&a, "one").unwrap();
        fs::File::options()
            .write(true)
            .open(&a)
            .unwrap()
            .set_modified(fixed_time)
            .unwrap();
        let mut watcher = ScreenWatcher::new(&dir);
        assert_eq!(watcher.poll(), None);

        let mut file = fs::File::options().write(true).open(&a).unwrap();
        file.write_all(b"two").unwrap();
        file.set_modified(fixed_time).unwrap();
        drop(file);

        let metadata = fs::metadata(&a).unwrap();
        assert_eq!(metadata.len(), 3);
        assert_eq!(metadata.modified().unwrap(), fixed_time);
        let changed = watcher.poll().expect("same-size rewrite is detected");
        assert_eq!(changed, vec![a.clone()]);
        assert_eq!(watcher.poll(), None);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn reports_added_changed_and_removed_paths() {
        let dir = temp_screens_dir("changes");
        let a = dir.join("posts.list.json");
        let b = dir.join("posts.new.json");
        fs::write(&a, "one").unwrap();
        let mut watcher = ScreenWatcher::new(&dir);

        fs::write(&b, "two").unwrap();
        let changed = watcher.poll().expect("added file");
        assert_eq!(changed, vec![b.clone()]);
        assert_eq!(watcher.poll(), None);

        fs::write(&a, "changed length").unwrap();
        let changed = watcher.poll().expect("changed file");
        assert_eq!(changed, vec![a.clone()]);
        assert_eq!(watcher.poll(), None);

        fs::remove_file(&b).unwrap();
        let changed = watcher.poll().expect("removed file");
        assert_eq!(changed, vec![b.clone()]);
        assert_eq!(watcher.poll(), None);

        // Non-json files are ignored.
        fs::write(dir.join("notes.txt"), "x").unwrap();
        assert_eq!(watcher.poll(), None);
        fs::remove_dir_all(&dir).unwrap();
    }
}
