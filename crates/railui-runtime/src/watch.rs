use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// How often the runtime polls the screen watcher.
pub(crate) const WATCH_POLL_INTERVAL: Duration = Duration::from_millis(100);
/// Minimum quiet time after a failed load before an error banner is shown.
pub(crate) const ERROR_SETTLE_DELAY: Duration = Duration::from_millis(80);
/// Delay between retry attempts while a broken screen file keeps the error visible.
pub(crate) const BROKEN_RETRY_DELAY: Duration = Duration::from_millis(500);

/// What the runtime should do with the error banner after a failed load.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FailureAction {
    /// Keep the error hidden during the settling window.
    Defer,
    /// Settling finished with the files still invalid; show the error banner.
    Show,
    /// The error banner is already visible; keep it and update its text if needed.
    Keep,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ReloadPhase {
    Idle,
    Settling { retry_at: Instant },
    Broken { retry_at: Instant },
}

/// Small state machine for error settling and broken-file retries.
///
/// Valid changes are loaded immediately. A failed load waits through a short
/// settling window and is retried; only a file that is still broken after that
/// window shows an error banner. Once broken, the runtime keeps retrying on a
/// timer until a load succeeds.
#[derive(Debug)]
pub(crate) struct ReloadFlow {
    phase: ReloadPhase,
}

/// One reload attempt, carrying the trigger details needed to record its outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ReloadAttempt {
    changed: bool,
    now: Instant,
}

impl ReloadFlow {
    pub(crate) fn new() -> Self {
        Self {
            phase: ReloadPhase::Idle,
        }
    }

    /// Returns an attempt token when a poll found content changes or a
    /// settle/retry timer is due.
    pub(crate) fn should_attempt(&self, changed: bool, now: Instant) -> Option<ReloadAttempt> {
        let due = changed
            || match self.phase {
                ReloadPhase::Idle => false,
                ReloadPhase::Settling { retry_at } | ReloadPhase::Broken { retry_at } => {
                    now >= retry_at
                }
            };
        due.then_some(ReloadAttempt { changed, now })
    }

    pub(crate) fn on_success(&mut self) {
        self.phase = ReloadPhase::Idle;
    }

    pub(crate) fn on_failure(&mut self, attempt: ReloadAttempt) -> FailureAction {
        let ReloadAttempt { changed, now } = attempt;
        match self.phase {
            ReloadPhase::Idle => {
                self.phase = ReloadPhase::Settling {
                    retry_at: now + ERROR_SETTLE_DELAY,
                };
                FailureAction::Defer
            }
            ReloadPhase::Settling { retry_at } => {
                if changed {
                    self.phase = ReloadPhase::Settling {
                        retry_at: now + ERROR_SETTLE_DELAY,
                    };
                    FailureAction::Defer
                } else if now >= retry_at {
                    self.phase = ReloadPhase::Broken {
                        retry_at: now + BROKEN_RETRY_DELAY,
                    };
                    FailureAction::Show
                } else {
                    FailureAction::Defer
                }
            }
            ReloadPhase::Broken { .. } => {
                self.phase = ReloadPhase::Broken {
                    retry_at: now + BROKEN_RETRY_DELAY,
                };
                FailureAction::Keep
            }
        }
    }
}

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

/// Fingerprints `schema.json` by content hash.
///
/// The runtime watches the schema only to warn that a restart is needed. It
/// never reloads the schema or applies migrations from the watcher.
pub struct SchemaWatcher {
    path: PathBuf,
    fingerprint: Option<Fingerprint>,
}

impl SchemaWatcher {
    pub fn new(project_dir: impl AsRef<Path>) -> Self {
        let path = project_dir.as_ref().join("schema.json");
        let fingerprint = fs::read(&path).ok().map(|bytes| fingerprint(&bytes));
        Self { path, fingerprint }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Returns `true` once when the stored schema fingerprint changes,
    /// including a deletion or recreation of `schema.json`.
    pub fn poll(&mut self) -> bool {
        let current = fs::read(&self.path).ok().map(|bytes| fingerprint(&bytes));
        if current == self.fingerprint {
            return false;
        }
        self.fingerprint = current;
        true
    }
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
    use railui_core::{load_all_screens, load_schema};
    use std::time::{SystemTime, UNIX_EPOCH};

    fn copy_dir(src: &Path, dst: &Path) {
        fs::create_dir_all(dst).unwrap();
        for entry in fs::read_dir(src).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            let target = dst.join(entry.file_name());
            if path.is_dir() {
                copy_dir(&path, &target);
            } else {
                fs::copy(&path, &target).unwrap();
            }
        }
    }

    fn temp_project(tag: &str) -> PathBuf {
        let dir = temp_screens_dir(tag);
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/posts");
        copy_dir(&fixture, &dir);
        dir
    }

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

    #[test]
    fn reload_flow_settles_resets_and_retries() {
        let base = Instant::now();
        let mut flow = ReloadFlow::new();
        assert!(flow.should_attempt(false, base).is_none());
        let attempt = flow.should_attempt(true, base).expect("change attempts");
        assert_eq!(flow.on_failure(attempt), FailureAction::Defer);

        let settle = base + ERROR_SETTLE_DELAY;
        assert!(
            flow.should_attempt(false, settle - Duration::from_millis(1))
                .is_none()
        );
        assert!(flow.should_attempt(false, settle).is_some());

        // A new content change during settling extends the quiet window.
        let later = settle + Duration::from_millis(10);
        let attempt = flow.should_attempt(true, later).expect("change retries");
        assert_eq!(flow.on_failure(attempt), FailureAction::Defer);
        assert!(
            flow.should_attempt(false, later + ERROR_SETTLE_DELAY - Duration::from_millis(1))
                .is_none()
        );
        let show_at = later + ERROR_SETTLE_DELAY;
        let attempt = flow.should_attempt(false, show_at).expect("settle due");
        assert_eq!(flow.on_failure(attempt), FailureAction::Show);

        // Once visible, the error stays until a timed retry or a new change.
        let retry_at = show_at + BROKEN_RETRY_DELAY;
        assert!(
            flow.should_attempt(false, retry_at - Duration::from_millis(1))
                .is_none()
        );
        let attempt = flow.should_attempt(false, retry_at).expect("retry due");
        assert_eq!(flow.on_failure(attempt), FailureAction::Keep);
        assert!(
            flow.should_attempt(true, retry_at + Duration::from_millis(5))
                .is_some()
        );
        flow.on_success();
        assert!(
            flow.should_attempt(false, retry_at + BROKEN_RETRY_DELAY * 2)
                .is_none()
        );
    }

    #[test]
    fn two_step_editor_write_settles_without_showing_error() {
        let project = temp_project("two-step");
        let schema = load_schema(&project).unwrap();
        let previous = load_all_screens(&project, &schema).unwrap();
        let screens_dir = project.join("screens");
        let list_path = screens_dir.join("posts.list.json");
        let original = fs::read_to_string(&list_path).unwrap();
        let mut watcher = ScreenWatcher::new(&screens_dir);
        let mut flow = ReloadFlow::new();
        let base = Instant::now();

        // Step 1: a truncated write is invalid and must not show a banner yet.
        fs::write(&list_path, "{\n  \"version\": 1,").unwrap();
        let changed = watcher.poll().expect("partial write detected");
        assert!(changed.iter().any(|path| path.ends_with("posts.list.json")));
        let attempt = flow
            .should_attempt(!changed.is_empty(), base)
            .expect("partial write attempts");
        assert!(load_all_screens(&project, &schema).is_err());
        assert_eq!(flow.on_failure(attempt), FailureAction::Defer);
        assert!(
            previous
                .iter()
                .any(|screen| screen.id == "posts.list" && screen.title == "Posts")
        );

        // Step 2: the final valid content arrives within the settle window.
        let final_text = original.replace(
            "\"title\": \"Posts\",",
            "\"title\": \"Posts after settle\",",
        );
        fs::write(&list_path, final_text).unwrap();
        let changed = watcher.poll().expect("final write detected");
        let later = base + Duration::from_millis(50);
        assert!(flow.should_attempt(!changed.is_empty(), later).is_some());
        let reloaded = load_all_screens(&project, &schema).expect("final screens load");
        assert!(
            reloaded
                .iter()
                .any(|screen| screen.id == "posts.list" && screen.title == "Posts after settle")
        );
        flow.on_success();
        assert!(
            flow.should_attempt(false, later + BROKEN_RETRY_DELAY * 3)
                .is_none()
        );
        fs::remove_dir_all(&project).unwrap();
    }

    #[test]
    fn broken_screen_shows_error_after_settle_and_recovers_on_retry() {
        let project = temp_project("retry");
        let schema = load_schema(&project).unwrap();
        let previous = load_all_screens(&project, &schema).unwrap();
        let screens_dir = project.join("screens");
        let list_path = screens_dir.join("posts.list.json");
        let original = fs::read_to_string(&list_path).unwrap();
        let mut watcher = ScreenWatcher::new(&screens_dir);
        let mut flow = ReloadFlow::new();
        let base = Instant::now();

        fs::write(&list_path, "{ broken").unwrap();
        let changed = watcher.poll().expect("broken edit detected");
        let attempt = flow
            .should_attempt(!changed.is_empty(), base)
            .expect("broken edit attempts");
        assert!(load_all_screens(&project, &schema).is_err());
        assert_eq!(flow.on_failure(attempt), FailureAction::Defer);

        // The banner appears only after the settling window with no new change.
        let before_settle = base + ERROR_SETTLE_DELAY - Duration::from_millis(1);
        assert!(flow.should_attempt(false, before_settle).is_none());
        let show_at = base + ERROR_SETTLE_DELAY;
        let attempt = flow.should_attempt(false, show_at).expect("settle due");
        assert_eq!(flow.on_failure(attempt), FailureAction::Show);
        assert!(previous.iter().any(|screen| screen.id == "posts.list"));

        // Fix the file without a new watcher poll; the timed retry recovers.
        let fixed = original.replace("\"title\": \"Posts\",", "\"title\": \"Posts recovered\",");
        fs::write(&list_path, fixed).unwrap();
        let retry_at = show_at + BROKEN_RETRY_DELAY;
        assert!(
            flow.should_attempt(false, retry_at - Duration::from_millis(1))
                .is_none()
        );
        assert!(flow.should_attempt(false, retry_at).is_some());
        let reloaded = load_all_screens(&project, &schema).expect("fixed screens load");
        assert!(
            reloaded
                .iter()
                .any(|screen| screen.id == "posts.list" && screen.title == "Posts recovered")
        );
        flow.on_success();
        assert!(
            flow.should_attempt(false, retry_at + BROKEN_RETRY_DELAY)
                .is_none()
        );
        fs::remove_dir_all(&project).unwrap();
    }
}
