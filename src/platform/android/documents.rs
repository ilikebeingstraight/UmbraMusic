//! The system holds the URI grant. Only ordinary files in our private cache cross JNI.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};

use anyhow::{Result, ensure};
use uuid::Uuid;

#[cfg(target_os = "android")]
use super::bridge::{self, Arg};

/// One visible picker. A late activity result mustn't answer a later request.
#[derive(Default)]
struct Pending {
    next: AtomicI64,
    waiting: Mutex<Option<(i64, Sender<(i32, String)>)>>,
}

impl Pending {
    fn begin(&self) -> Result<(i64, Receiver<(i32, String)>)> {
        let mut waiting = self.waiting.lock().unwrap();
        ensure!(waiting.is_none(), crate::tr!("phone-set-doc-busy"));
        let turn = self.next.fetch_add(1, Ordering::Relaxed) + 1;
        let (send, receive) = channel();
        *waiting = Some((turn, send));
        Ok((turn, receive))
    }

    fn answer(&self, turn: i64, status: i32, text: String) {
        let mut waiting = self.waiting.lock().unwrap();
        if waiting.as_ref().is_some_and(|(id, _)| *id == turn)
            && let Some((_, send)) = waiting.take()
        {
            let _ = send.send((status, text));
        }
    }
}

fn result((status, text): (i32, String)) -> Result<String> {
    match status {
        0 => Ok(text),
        1 => Err(std::io::Error::new(std::io::ErrorKind::Interrupted, crate::tr!("phone-set-doc-cancelled")).into()),
        _ => anyhow::bail!(crate::tr!("phone-set-doc-failed")),
    }
}

#[cfg(target_os = "android")]
static PENDING: std::sync::LazyLock<Pending> = std::sync::LazyLock::new(Pending::default);

/// Whether the phone has a files app at all, as the screen says each time it starts.
#[cfg(target_os = "android")]
static AVAILABLE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[cfg(target_os = "android")]
pub fn available() -> bool {
    AVAILABLE.load(Ordering::Relaxed)
}

/// Turn 0 is no answer: it says whether there is a picker.
#[cfg(target_os = "android")]
pub fn answered(turn: i64, status: i32, text: String) {
    if turn == 0 {
        AVAILABLE.store(status == 0, Ordering::Relaxed);
    } else {
        PENDING.answer(turn, status, text);
    }
}

/// Called only on a worker. Activity cancellation usually answers at once, with a
/// last resort for an activity lost without its callback.
#[cfg(target_os = "android")]
fn ask(kind: &str, many: bool, source: &Path, name: &str) -> Result<(i32, String)> {
    let path = source.to_str().ok_or_else(|| anyhow::anyhow!(crate::tr!("phone-set-doc-failed")))?;
    let (turn, waiting) = PENDING.begin()?;
    let args = [
        Arg::Long(turn), Arg::Text(kind), Arg::Flag(many), Arg::Text(path), Arg::Text(name),
        Arg::Text(crate::tr!("phone-set-doc-partial")), Arg::Text(crate::tr!("phone-set-doc-retry")),
    ];
    if !bridge::run("documents", &args) {
        answered(turn, 2, String::new());
    }
    match waiting.recv_timeout(std::time::Duration::from_secs(20 * 60)) {
        Ok(answer) => Ok(answer),
        Err(_) => {
            answered(turn, 1, String::new());
            bridge::run("cancelDocuments", &[Arg::Long(turn)]);
            anyhow::bail!(crate::tr!("phone-set-doc-timeout"))
        }
    }
}

fn stage(root: &Path, kind: &str) -> Result<PathBuf> {
    let dir = root.join(format!("{kind}-{}", Uuid::new_v4()));
    fs::create_dir(&dir)?;
    Ok(dir)
}

fn owned(root: &Path, dir: &Path, kind: &str) -> bool {
    dir.parent() == Some(root)
        && dir.file_name().and_then(|n| n.to_str()).and_then(|n| n.strip_prefix(kind))
            .and_then(|n| n.strip_prefix('-')).is_some_and(|n| Uuid::parse_str(n).is_ok())
        && dir.symlink_metadata().is_ok_and(|m| m.is_dir())
}

/// Covers and uploads can outlive the picker. Clear only the previous process's
/// copies, before the first request can put a file here.
fn sweep(root: &Path) {
    let Ok(items) = fs::read_dir(root) else { return };
    for item in items.flatten() {
        let dir = item.path();
        if owned(root, &dir, "open") || owned(root, &dir, "save") {
            let _ = fs::remove_dir_all(dir);
        }
    }
}

#[cfg(target_os = "android")]
fn root() -> Result<PathBuf> {
    static START: std::sync::Once = std::sync::Once::new();
    let root = std::env::temp_dir().join("umbra-documents");
    fs::create_dir_all(&root)?;
    let root = fs::canonicalize(root)?;
    START.call_once(|| sweep(&root));
    Ok(root)
}

#[cfg(target_os = "android")]
pub fn start() {
    let _ = root();
}

/// Keep the extension even if the UTF-8 stem already reached the byte limit.
fn filename(name: &str) -> String {
    let (base, ext) = name.rsplit_once('.').unwrap_or((name, ""));
    let mut name = crate::downloads::safe_name(base, 100);
    if name.is_empty() {
        name.push_str("Umbra");
    }
    let ext = crate::downloads::safe_name(ext, 10);
    if !ext.is_empty() {
        name.push('.');
        name.push_str(&ext);
    }
    name
}

fn imported(dir: &Path, many: bool, text: &str) -> Result<Vec<PathBuf>> {
    let files: Vec<_> = text.lines().map(PathBuf::from).collect();
    ensure!(!files.is_empty() && (many || files.len() == 1), "unexpected number of documents");
    let mut seen = std::collections::HashSet::new();
    for file in &files {
        ensure!(file.parent() == Some(dir) && file.symlink_metadata()?.is_file() && seen.insert(file), "invalid private copy");
    }
    Ok(files)
}

#[cfg(target_os = "android")]
pub fn save(name: &str) -> Result<PathBuf> {
    Ok(stage(&root()?, "save")?.join(filename(name)))
}

#[cfg(target_os = "android")]
pub fn pick(what: crate::platform::Pick, many: bool) -> Vec<PathBuf> {
    use crate::platform::Pick;
    let pick = || -> Result<Vec<PathBuf>> {
        let root = root()?;
        let kind = match what {
            Pick::Audio => "audio",
            Pick::Picture => "picture",
            Pick::Lyrics => "lyrics",
            Pick::Json => "json",
            Pick::Font => "font",
            Pick::Save { name } => return Ok(vec![save(&name)?]),
        };
        let dir = stage(&root, "open")?;
        let files = ask(kind, many, &dir, "").and_then(result).and_then(|text| imported(&dir, many, &text));
        if files.is_err() {
            let _ = fs::remove_dir_all(dir);
        }
        files
    };
    pick().inspect_err(|e| log::debug!("document picker: {e}")).unwrap_or_default()
}

/// Only the user choosing a new destination in the failure dialog can retry.
/// Each attempt has a fresh picker turn, reading the same private snapshot.
const RETRY: i32 = 3;

fn export(root: &Path, path: &Path, mut copy: impl FnMut(&str) -> Result<(i32, String)>) -> Result<()> {
    let Some(dir) = path.parent().filter(|d| owned(root, d, "save")) else {
        anyhow::bail!(crate::tr!("phone-set-doc-failed"));
    };
    ensure!(path.symlink_metadata().is_ok_and(|m| m.is_file()), crate::tr!("phone-set-doc-failed"));
    let name = path.file_name().and_then(|n| n.to_str()).ok_or_else(|| anyhow::anyhow!(crate::tr!("phone-set-doc-failed")))?;
    let outcome = loop {
        match copy(name) {
            Ok((RETRY, _)) => continue,
            answer => break answer.and_then(result),
        }
    };
    let _ = fs::remove_file(path);
    let _ = fs::remove_dir(dir);
    ensure!(outcome?.is_empty(), crate::tr!("phone-set-doc-failed"));
    Ok(())
}

#[cfg(target_os = "android")]
pub fn finish(path: &Path) -> Result<()> {
    export(&root()?, path, |name| ask("save", false, path, name))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder() -> PathBuf {
        let root = std::env::temp_dir().join(format!("umbra-document-test-{}", Uuid::new_v4()));
        fs::create_dir(&root).unwrap();
        root
    }

    #[test]
    fn cancellation_and_late_results_do_not_steal_the_next_turn() {
        let pending = Pending::default();
        let (first, original) = pending.begin().unwrap();
        assert!(pending.begin().is_err());
        pending.answer(first, 1, String::new());
        let error = result(original.try_recv().unwrap()).unwrap_err();
        assert_eq!(error.downcast_ref::<std::io::Error>().unwrap().kind(), std::io::ErrorKind::Interrupted);
        let (next, answer) = pending.begin().unwrap();
        pending.answer(first, 0, "old".into());
        assert!(answer.try_recv().is_err());
        pending.answer(next, 0, "current".into());
        assert_eq!(result(answer.try_recv().unwrap()).unwrap(), "current");
        assert!(result((2, String::new())).is_err());
    }

    #[test]
    fn import_accepts_only_the_requested_files_inside_its_staging_directory() {
        let root = folder();
        let dir = stage(&root, "open").unwrap();
        let first = dir.join("夜.mp3");
        let second = dir.join("夜 (2).mp3");
        let other = root.join("other.mp3");
        for path in [&first, &second, &other] {
            fs::write(path, b"example").unwrap();
        }
        let text = format!("{}\n{}", first.display(), second.display());
        assert_eq!(imported(&dir, true, &text).unwrap(), [first, second]);
        assert!(imported(&dir, false, &text).is_err());
        assert!(imported(&dir, true, "").is_err());
        assert!(imported(&dir, true, &format!("{text}\n{text}")).is_err());
        assert!(imported(&dir, true, other.to_str().unwrap()).is_err());
        sweep(&root);
        assert!(!dir.exists() && other.exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn export_cleans_its_private_copy_after_the_last_attempt() {
        let root = folder();
        let name = filename(&format!("../{}.jsonl", "音".repeat(180)));
        assert!(!name.contains('/') && name.ends_with(".jsonl") && name.len() < 255);
        for status in 0..=2 {
            let dir = stage(&root, "save").unwrap();
            let path = dir.join(&name);
            fs::write(&path, "ready").unwrap();
            let mut attempts = 0;
            let outcome = export(&root, &path, |title| {
                assert_eq!(title, name);
                assert_eq!(fs::read_to_string(&path).unwrap(), "ready");
                attempts += 1;
                Ok((if attempts == 1 { RETRY } else { status }, String::new()))
            });
            assert_eq!(attempts, 2);
            assert_eq!(outcome.is_ok(), status == 0);
            assert!(!dir.exists());
        }
        let other = root.join("outside.csv");
        fs::write(&other, "keep").unwrap();
        assert!(export(&root, &other, |_| panic!()).is_err());
        assert!(other.exists());
        fs::remove_dir_all(root).unwrap();
    }
}
