//! FORK: F13 - where the meetings folder is, and keeping every read inside it.
//!
//! The root comes from `--root`, or from the `root` value in the app's
//! `export_settings.json` (re-read whenever that file changes). Every path
//! taken from `meetings.jsonl` must stay inside the canonical root.

use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::time::SystemTime;

/// The app's export settings file, inside its data folder.
pub const SETTINGS_FILE: &str = "export_settings.json";

/// Size and modification time of a file, used to notice changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stamp {
    pub modified: Option<SystemTime>,
    pub len: u64,
}

/// The file's stamp, or `None` when it cannot be read.
pub fn stamp(path: &Path) -> Option<Stamp> {
    let meta = std::fs::metadata(path).ok()?;
    Some(Stamp {
        modified: meta.modified().ok(),
        len: meta.len(),
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RootError {
    /// No usable `root` in the settings file of this data folder.
    NotConfigured(PathBuf),
    /// The folder is set but missing, unreadable or not a folder.
    Unavailable(PathBuf),
}

impl RootError {
    /// The plain-English text every tool returns.
    pub fn message(&self) -> String {
        match self {
            RootError::NotConfigured(data_dir) => format!(
                "Notewright's meetings folder setting was not found in {}. Open Notewright once, then try again.",
                data_dir.display()
            ),
            RootError::Unavailable(root) => {
                format!("The meetings folder {} is not available.", root.display())
            }
        }
    }
}

/// Finds the meetings folder, following changes to the app's settings.
#[derive(Debug)]
pub struct RootResolver {
    data_dir: PathBuf,
    fixed: Option<PathBuf>,
    settings_stamp: Option<Stamp>,
    configured: Option<Result<PathBuf, RootError>>,
}

impl RootResolver {
    /// `root_override` (`--root`) wins over the settings file.
    pub fn new(data_dir: PathBuf, root_override: Option<PathBuf>) -> Self {
        Self {
            data_dir,
            fixed: root_override,
            settings_stamp: None,
            configured: None,
        }
    }

    /// The folder as configured (not checked). The settings file is read
    /// again whenever its size or modification time changes.
    pub fn configured(&mut self) -> Result<PathBuf, RootError> {
        if let Some(fixed) = &self.fixed {
            return Ok(fixed.clone());
        }
        let settings = self.data_dir.join(SETTINGS_FILE);
        let now = stamp(&settings);
        if self.configured.is_none() || now != self.settings_stamp {
            self.settings_stamp = now;
            self.configured = Some(
                read_settings_root(&settings)
                    .ok_or_else(|| RootError::NotConfigured(self.data_dir.clone())),
            );
        }
        self.configured
            .clone()
            .unwrap_or_else(|| Err(RootError::NotConfigured(self.data_dir.clone())))
    }

    /// The canonical root, which exists and is a folder.
    pub fn current(&mut self) -> Result<PathBuf, RootError> {
        let configured = self.configured()?;
        match std::fs::canonicalize(&configured) {
            Ok(canonical) if canonical.is_dir() => Ok(canonical),
            _ => Err(RootError::Unavailable(configured)),
        }
    }
}

/// `settings.root` from the app's `export_settings.json`, with a leading `~`
/// expanded. Only that value is used. `None` when missing or not absolute.
pub fn read_settings_root(settings_file: &Path) -> Option<PathBuf> {
    let text = String::from_utf8(read_limited(settings_file, SETTINGS_LIMIT).ok()?).ok()?;
    let value: serde_json::Value = serde_json::from_str(&text).ok()?;
    let root = value.get("settings")?.get("root")?.as_str()?;
    let path = expand_home(root.trim(), std::env::var_os("HOME").map(PathBuf::from))?;
    path.is_absolute().then_some(path)
}

/// Expands `~` and `~/...` the way the app does (`export/settings.rs`).
fn expand_home(path: &str, home: Option<PathBuf>) -> Option<PathBuf> {
    if path.is_empty() {
        return None;
    }
    if path == "~" {
        return home;
    }
    if let Some(rest) = path.strip_prefix("~/") {
        return home.map(|h| h.join(rest));
    }
    Some(PathBuf::from(path))
}

/// The most the settings file may hold; the real one is a few hundred bytes.
pub const SETTINGS_LIMIT: u64 = 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadError {
    /// Larger than the limit given: not read, so memory stays bounded.
    TooLarge,
    /// Missing, unreadable, or not a regular file.
    Unreadable,
}

/// The bytes of a regular file of at most `max` bytes. The type is checked
/// before opening, because opening a FIFO waits for a writer and a device
/// can be endless (review finding N3), and again on the open file, which is
/// opened non-blocking (see [`open_regular`]); the size
/// is checked first and enforced while reading, in case the file grows
/// (review finding N4).
pub fn read_limited(path: &Path, max: u64) -> Result<Vec<u8>, ReadError> {
    let meta = std::fs::metadata(path).map_err(|_| ReadError::Unreadable)?;
    if !meta.is_file() {
        return Err(ReadError::Unreadable);
    }
    if meta.len() > max {
        return Err(ReadError::TooLarge);
    }
    let file = open_regular(path)?;
    let mut bytes = Vec::new();
    file.take(max.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|_| ReadError::Unreadable)?;
    if bytes.len() as u64 > max {
        return Err(ReadError::TooLarge);
    }
    Ok(bytes)
}

/// `O_NONBLOCK` (not in std, and no `libc` dependency for one constant).
#[cfg(any(target_os = "macos", target_os = "ios", target_os = "freebsd"))]
const O_NONBLOCK: i32 = 0x0004;
#[cfg(target_os = "linux")]
const O_NONBLOCK: i32 = 0o4000;
// Review 3, N21: deliberate. Notewright ships for macOS only; another Unix
// needs its own value above.
#[cfg(all(
    unix,
    not(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "freebsd",
        target_os = "linux"
    ))
))]
compile_error!(
    "paths.rs knows O_NONBLOCK only for macOS, iOS, FreeBSD and Linux; add this platform's value."
);

/// Opens `path` for reading, only if the opened file is a regular file.
/// Non-blocking, so a FIFO swapped in after the caller's type check opens at
/// once (instead of waiting for a writer) and is then refused by the type
/// check on the open handle (review 2, N18). Reads of a regular file are
/// unaffected by the flag.
fn open_regular(path: &Path) -> Result<std::fs::File, ReadError> {
    use std::os::unix::fs::OpenOptionsExt;
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(O_NONBLOCK)
        .open(path)
        .map_err(|_| ReadError::Unreadable)?;
    if !file.metadata().is_ok_and(|m| m.is_file()) {
        return Err(ReadError::Unreadable);
    }
    Ok(file)
}

/// A size for messages: "32 MB", "4 KB" or "100 bytes".
pub fn size_text(bytes: u64) -> String {
    const KB: u64 = 1024;
    const MB: u64 = 1024 * 1024;
    if bytes >= MB {
        format!("{} MB", bytes / MB)
    } else if bytes >= KB {
        format!("{} KB", bytes / KB)
    } else {
        format!("{} bytes", bytes)
    }
}

/// Where a path from the index leads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resolved {
    /// An existing regular file inside the root (canonical path).
    Inside(PathBuf),
    /// Nothing there, unreadable, or not a regular file (a folder, FIFO,
    /// socket or device): treat the file as absent.
    Missing,
    /// The path is absolute, climbs with `..`, or leads outside the root.
    Rejected,
}

/// Joins `relative` (from `meetings.jsonl`) to `root` (canonical) and checks
/// the result stays inside it, symlinks included.
pub fn resolve_inside(root: &Path, relative: &str) -> Resolved {
    if relative.is_empty() {
        return Resolved::Rejected;
    }
    let path = Path::new(relative);
    let lexically_safe = path
        .components()
        .all(|c| matches!(c, Component::Normal(_) | Component::CurDir));
    if !lexically_safe {
        return Resolved::Rejected;
    }
    match std::fs::canonicalize(root.join(path)) {
        Ok(canonical) if canonical.starts_with(root) => {
            if std::fs::metadata(&canonical).is_ok_and(|m| m.is_file()) {
                Resolved::Inside(canonical)
            } else {
                Resolved::Missing
            }
        }
        Ok(_) => Resolved::Rejected,
        Err(_) => Resolved::Missing,
    }
}

#[cfg(test)]
pub(crate) mod test_dir {
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicUsize, Ordering};

    static NEXT: AtomicUsize = AtomicUsize::new(0);

    /// A fresh folder under the system temp folder, removed when dropped.
    pub struct TestDir(PathBuf);

    impl TestDir {
        pub fn new() -> Self {
            let n = NEXT.fetch_add(1, Ordering::SeqCst);
            let dir = std::env::temp_dir().join(format!(
                "notewright-mcp-test-{}-{}",
                std::process::id(),
                n
            ));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Self(std::fs::canonicalize(&dir).unwrap())
        }

        pub fn path(&self) -> &Path {
            &self.0
        }

        pub fn write(&self, relative: &str, text: &str) -> PathBuf {
            let path = self.0.join(relative);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, text).unwrap();
            path
        }
    }

    /// A named pipe at `path`, made with the system's `mkfifo`.
    pub fn make_fifo(path: &Path) {
        let status = std::process::Command::new("mkfifo")
            .arg(path)
            .status()
            .unwrap();
        assert!(status.success());
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::test_dir::{make_fifo, TestDir};
    use super::*;

    #[test]
    fn opening_a_fifo_never_waits_for_a_writer() {
        // Review 2, N18: a regular file swapped for a FIFO between the type
        // check and the open used to block the server until a writer came.
        // `open_regular` is that open: it must refuse a FIFO without waiting.
        let dir = TestDir::new();
        let fifo = dir.path().join("swapped.json");
        make_fifo(&fifo);
        let (done, wait) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = done.send(open_regular(&fifo).err());
        });
        let result = wait
            .recv_timeout(std::time::Duration::from_secs(10))
            .expect("opening a FIFO waited for a writer");
        assert_eq!(result, Some(ReadError::Unreadable));
        // A regular file still opens and reads in full.
        let file = dir.write("ok.json", "{\"a\":1}");
        let mut text = String::new();
        open_regular(&file)
            .unwrap()
            .read_to_string(&mut text)
            .unwrap();
        assert_eq!(text, "{\"a\":1}");
    }

    #[test]
    fn a_plain_relative_path_inside_the_root_resolves() {
        let dir = TestDir::new();
        let file = dir.write("031226 1435 Weekly sync/raw/meeting.json", "{}");
        assert_eq!(
            resolve_inside(dir.path(), "031226 1435 Weekly sync/raw/meeting.json"),
            Resolved::Inside(file)
        );
        assert_eq!(
            resolve_inside(dir.path(), "./031226 1435 Weekly sync/raw/meeting.json"),
            Resolved::Inside(dir.path().join("031226 1435 Weekly sync/raw/meeting.json"))
        );
    }

    #[test]
    fn a_missing_file_is_missing_not_rejected() {
        let dir = TestDir::new();
        assert_eq!(
            resolve_inside(dir.path(), "gone/summary.md"),
            Resolved::Missing
        );
    }

    #[test]
    fn absolute_paths_are_rejected_even_inside_the_root() {
        let dir = TestDir::new();
        let file = dir.write("a/summary.md", "x");
        assert_eq!(
            resolve_inside(dir.path(), file.to_str().unwrap()),
            Resolved::Rejected
        );
        assert_eq!(resolve_inside(dir.path(), "/etc/hosts"), Resolved::Rejected);
    }

    #[test]
    fn parent_components_are_rejected() {
        let outer = TestDir::new();
        outer.write("secret.txt", "private");
        let root = outer.path().join("Meetings");
        std::fs::create_dir_all(root.join("a")).unwrap();
        assert_eq!(resolve_inside(&root, "../secret.txt"), Resolved::Rejected);
        assert_eq!(
            resolve_inside(&root, "a/../../secret.txt"),
            Resolved::Rejected
        );
        assert_eq!(resolve_inside(&root, "a/../a"), Resolved::Rejected);
        assert_eq!(resolve_inside(&root, ""), Resolved::Rejected);
    }

    #[test]
    fn a_symlink_that_leaves_the_root_is_rejected() {
        let outer = TestDir::new();
        let secret = outer.write("outside/secret.json", "{}");
        let root = outer.path().join("Meetings");
        std::fs::create_dir_all(root.join("m1/raw")).unwrap();
        std::os::unix::fs::symlink(&secret, root.join("m1/raw/meeting.json")).unwrap();
        std::os::unix::fs::symlink(outer.path().join("outside"), root.join("m2")).unwrap();
        assert_eq!(
            resolve_inside(&root, "m1/raw/meeting.json"),
            Resolved::Rejected
        );
        assert_eq!(resolve_inside(&root, "m2/secret.json"), Resolved::Rejected);
    }

    #[test]
    fn a_symlink_that_stays_inside_the_root_is_allowed() {
        let dir = TestDir::new();
        let real = dir.write("real/summary.md", "x");
        std::os::unix::fs::symlink(&real, dir.path().join("alias.md")).unwrap();
        assert_eq!(
            resolve_inside(dir.path(), "alias.md"),
            Resolved::Inside(real)
        );
    }

    #[test]
    fn a_fifo_or_folder_inside_the_root_is_never_a_file() {
        // Review finding N3: opening a FIFO for reading waits for a writer.
        let dir = TestDir::new();
        std::fs::create_dir_all(dir.path().join("m/raw")).unwrap();
        make_fifo(&dir.path().join("m/raw/meeting.json"));
        assert_eq!(
            resolve_inside(dir.path(), "m/raw/meeting.json"),
            Resolved::Missing
        );
        assert_eq!(resolve_inside(dir.path(), "m/raw"), Resolved::Missing);
        assert_eq!(
            read_limited(&dir.path().join("m/raw/meeting.json"), 1024),
            Err(ReadError::Unreadable)
        );
        assert_eq!(
            read_limited(&dir.path().join("m"), 1024),
            Err(ReadError::Unreadable)
        );
        let file = dir.write("ok.json", "{}");
        assert_eq!(read_limited(&file, 1024), Ok(b"{}".to_vec()));
    }

    #[test]
    fn files_over_the_size_limit_are_not_read() {
        // Review finding N4.
        let dir = TestDir::new();
        let file = dir.write("big.json", "0123456789");
        assert_eq!(read_limited(&file, 10), Ok(b"0123456789".to_vec()));
        assert_eq!(read_limited(&file, 9), Err(ReadError::TooLarge));
        assert_eq!(
            read_limited(&dir.path().join("gone.json"), 10),
            Err(ReadError::Unreadable)
        );
        assert_eq!(size_text(32 * 1024 * 1024), "32 MB");
        assert_eq!(size_text(4_000), "3 KB");
        assert_eq!(size_text(100), "100 bytes");
    }

    #[test]
    fn the_root_comes_from_the_settings_file() {
        let data = TestDir::new();
        let meetings = TestDir::new();
        data.write(
            SETTINGS_FILE,
            &format!(
                r#"{{"settings":{{"root":{:?},"enabled":true}}}}"#,
                meetings.path().to_str().unwrap()
            ),
        );
        let mut resolver = RootResolver::new(data.path().to_path_buf(), None);
        assert_eq!(resolver.current(), Ok(meetings.path().to_path_buf()));
    }

    #[test]
    fn the_root_follows_changes_to_the_settings_file() {
        let data = TestDir::new();
        let first = TestDir::new();
        let second = TestDir::new();
        let settings = |root: &Path| format!(r#"{{"settings":{{"root":{:?}}}}}"#, root);
        data.write(SETTINGS_FILE, &settings(first.path()));
        let mut resolver = RootResolver::new(data.path().to_path_buf(), None);
        assert_eq!(resolver.current(), Ok(first.path().to_path_buf()));

        // A longer value changes the size even within one clock tick.
        let longer = second.path().join("Moved meetings folder");
        std::fs::create_dir_all(&longer).unwrap();
        data.write(SETTINGS_FILE, &settings(&longer));
        assert_eq!(resolver.current(), Ok(longer.clone()));
    }

    #[test]
    fn the_override_wins_over_the_settings_file() {
        let data = TestDir::new();
        let meetings = TestDir::new();
        data.write(SETTINGS_FILE, r#"{"settings":{"root":"/nowhere"}}"#);
        let mut resolver = RootResolver::new(
            data.path().to_path_buf(),
            Some(meetings.path().to_path_buf()),
        );
        assert_eq!(resolver.current(), Ok(meetings.path().to_path_buf()));
    }

    #[test]
    fn missing_or_unusable_settings_are_not_configured() {
        let data = TestDir::new();
        let mut resolver = RootResolver::new(data.path().to_path_buf(), None);
        assert_eq!(
            resolver.current(),
            Err(RootError::NotConfigured(data.path().to_path_buf()))
        );
        for text in [
            "not json",
            r#"{"settings":{}}"#,
            r#"{"settings":{"root":""}}"#,
            r#"{"settings":{"root":"relative/folder"}}"#,
            r#"{"root":"/Users/x/Meetings"}"#,
        ] {
            data.write(SETTINGS_FILE, text);
            assert!(
                matches!(resolver.current(), Err(RootError::NotConfigured(_))),
                "{}",
                text
            );
        }
    }

    #[test]
    fn a_missing_root_is_unavailable_and_recovers_when_it_returns() {
        let data = TestDir::new();
        let parent = TestDir::new();
        let root = parent.path().join("Meetings on a drive");
        data.write(
            SETTINGS_FILE,
            &format!(r#"{{"settings":{{"root":{:?}}}}}"#, root),
        );
        let mut resolver = RootResolver::new(data.path().to_path_buf(), None);
        let error = resolver.current().unwrap_err();
        assert_eq!(error, RootError::Unavailable(root.clone()));
        assert_eq!(
            error.message(),
            format!("The meetings folder {} is not available.", root.display())
        );
        std::fs::create_dir_all(&root).unwrap();
        assert_eq!(resolver.current(), Ok(root));
    }

    #[test]
    fn a_file_in_place_of_the_root_is_unavailable() {
        let parent = TestDir::new();
        let file = parent.write("Meetings", "not a folder");
        let mut resolver = RootResolver::new(parent.path().to_path_buf(), Some(file.clone()));
        assert_eq!(resolver.current(), Err(RootError::Unavailable(file)));
    }

    #[test]
    fn home_is_expanded_like_the_app_does() {
        let home = Some(PathBuf::from("/Users/someone"));
        assert_eq!(
            expand_home("~/Documents/Meetings", home.clone()),
            Some(PathBuf::from("/Users/someone/Documents/Meetings"))
        );
        assert_eq!(expand_home("~", home.clone()), home.clone());
        assert_eq!(
            expand_home("/Volumes/Big/Meetings", home.clone()),
            Some(PathBuf::from("/Volumes/Big/Meetings"))
        );
        assert_eq!(expand_home("~/Meetings", None), None);
        assert_eq!(expand_home("", home), None);
    }
}
