//! Change the phone's music volume. The old index and files stay usable until the
//! new copies are complete. Lyrics under data/lyrics are keyed by id and stay put.

use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::RwLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::SystemTime;

use anyhow::{Result, ensure};

use super::{INDEX_WRITE, MOVING, STATE, State, WRITING, default_folder, replace_index};

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub moved: usize,
    pub left: usize,
}

pub fn outside(to: &Path) -> usize {
    STATE.read().unwrap().index.values().filter(|e| !e.path.starts_with(to)).count()
}

/// Disk work. Ask the platform again here: a card shown earlier may have left.
pub fn change(to: &Path, existing: bool, cancel: &AtomicBool) -> Result<Report> {
    let _alone = MOVING.write().unwrap_or_else(|e| e.into_inner());
    let mut roots = vec![default_folder()];
    roots.extend(crate::platform::get().download_volumes().into_iter().map(|(dir, _, _)| dir));
    let result = relocate(&STATE, &roots, to, existing, cancel);
    refresh();
    result
}

pub fn refresh() {
    super::look_for_files();
}

fn check(cancel: &AtomicBool) -> Result<()> {
    if cancel.load(Ordering::Relaxed) {
        return Err(io::Error::from(io::ErrorKind::Interrupted).into());
    }
    Ok(())
}

fn relocate(state: &RwLock<State>, roots: &[PathBuf], to: &Path, existing: bool, cancel: &AtomicBool) -> Result<Report> {
    check(cancel)?;
    ensure!(to.is_absolute() && roots.iter().any(|r| r == to), "storage unavailable");
    fs::create_dir_all(to)?;
    ensure!(to.symlink_metadata()?.is_dir(), "not a music directory");
    // A read-only or full card shouldn't become the destination even for future files.
    let probe = to.join(format!(".umbra-{}.part", uuid::Uuid::new_v4()));
    let mut test = File::create_new(&probe)?;
    let ready = test.write_all(b"Umbra").and_then(|_| test.sync_all());
    drop(test);
    fs::remove_file(probe)?;
    ready?;
    let (index_file, current, paths) = {
        let st = state.read().unwrap();
        (st.file.clone(), st.folder.clone(), st.index.values().map(|e| e.path.clone()).collect::<HashSet<_>>())
    };
    let mut record = Record::read(&index_file)?.unwrap_or_else(|| Record { chosen: current, moves: vec![] });
    {
        let _writing = WRITING.lock().unwrap_or_else(|e| e.into_inner());
        record.finish(&paths, roots);
    }
    if !existing {
        check(cancel)?;
        record.chosen = to.to_owned();
        record.write(&index_file)?;
        state.write().unwrap().folder = to.to_owned();
        return Ok(Report::default());
    }

    let mut reserved: HashSet<_> = paths.iter().filter(|p| p.starts_with(to)).map(|p| key(p)).collect();
    let mut copies = Copies::default();
    for path in paths.iter().filter(|p| !p.starts_with(to)) {
        check(cancel)?;
        let Some(rel) = relative(roots, path) else { continue };
        let target = directory(to, rel.parent().unwrap_or(Path::new("")))?;
        let new = reserve(&target, rel, &reserved)?;
        reserved.insert(key(&new));
        let part = target.join(format!(".umbra-move-{}.part", uuid::Uuid::new_v4()));
        copies.files.insert(path.clone(), Copied { new, part, before: stamp(path)?, after: None });
    }
    // The operation has a durable list of private staging names before the
    // first byte of a song is copied. A crash here cannot strand a partial song.
    record.moves.push(Batch { to: to.to_owned(), files: copies.files.clone(), committed: None });
    record.write(&index_file)?;
    let mut buffer = vec![0; 256 * 1024];
    for (old, copy) in &mut copies.files {
        check(cancel)?;
        let mut input = File::open(old)?;
        let mut out = File::create_new(&copy.part)?;
        copies.made.push(copy.part.clone());
        let mut bytes = 0;
        loop {
            check(cancel)?;
            let n = input.read(&mut buffer)?;
            if n == 0 { break; }
            out.write_all(&buffer[..n])?;
            bytes += n as u64;
        }
        ensure!(bytes == copy.before.len, "incomplete song");
        let _ = out.set_modified(copy.before.time);
        out.sync_all()?;
        drop(out);
        copy.after = Some(stamp(&copy.part)?);
    }
    // Publish only recorded, complete files. MOVING prevents the downloader
    // from claiming their final names while the transaction is in progress.
    record.moves.last_mut().unwrap().files.clone_from(&copies.files);
    record.write(&index_file)?;
    for copy in copies.files.values() {
        check(cancel)?;
        ensure!(!copy.new.try_exists()?, "name taken during move");
        fs::rename(&copy.part, &copy.new)?;
        copies.made.push(copy.new.clone());
        #[cfg(unix)]
        File::open(copy.new.parent().unwrap())?.sync_all()?;
    }
    commit(state, &mut copies, to, cancel, record)
}

/// No traversal through a link in a list or artist folder.
fn relative<'a>(roots: &[PathBuf], path: &'a Path) -> Option<&'a Path> {
    let root = roots.iter().find(|r| path.starts_with(r))?;
    let rel = path.strip_prefix(root).ok()?;
    let mut at = root.clone();
    if !at.symlink_metadata().ok()?.is_dir() {
        return None;
    }
    for part in rel.components() {
        let Component::Normal(name) = part else { return None };
        at.push(name);
        if at.symlink_metadata().ok()?.is_symlink() {
            return None;
        }
    }
    at.is_file().then_some(rel)
}

fn directory(root: &Path, relative: &Path) -> Result<PathBuf> {
    let mut dir = root.to_owned();
    for part in relative.components() {
        let Component::Normal(name) = part else { anyhow::bail!("invalid folder") };
        dir.push(name);
        if let Err(e) = fs::create_dir(&dir)
            && e.kind() != io::ErrorKind::AlreadyExists
        {
            return Err(e.into());
        }
        ensure!(dir.symlink_metadata()?.is_dir(), "folder unavailable");
    }
    Ok(dir)
}

/// A card may ignore case, and the index may name a song that's missing today.
fn key(path: &Path) -> String {
    path.to_string_lossy().to_lowercase()
}

fn reserve(dir: &Path, name: &Path, reserved: &HashSet<String>) -> Result<PathBuf> {
    let stem = name.file_stem().and_then(|s| s.to_str()).unwrap_or("Umbra");
    let ext = name.extension().and_then(|s| s.to_str()).map_or(String::new(), |s| format!(".{s}"));
    for n in 1..=100_000 {
        let path = dir.join(if n == 1 { format!("{stem}{ext}") } else { format!("{stem} ({n}){ext}") });
        if !reserved.contains(&key(&path)) && !path.try_exists()? {
            return Ok(path);
        }
    }
    anyhow::bail!("no free file name")
}

#[derive(Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct Stamp {
    len: u64,
    time: SystemTime,
    #[cfg(unix)]
    inode: u64,
}

fn stamp(path: &Path) -> Result<Stamp> {
    let meta = path.symlink_metadata()?;
    ensure!(meta.is_file(), "not a song");
    Ok(Stamp {
        len: meta.len(),
        time: meta.modified()?,
        #[cfg(unix)]
        inode: std::os::unix::fs::MetadataExt::ino(&meta),
    })
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct Copied {
    new: PathBuf,
    part: PathBuf,
    before: Stamp,
    after: Option<Stamp>,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Batch {
    to: PathBuf,
    files: HashMap<PathBuf, Copied>,
    // Unknown until the atomic index swap. On restart the index decides.
    committed: Option<bool>,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Record {
    chosen: PathBuf,
    // More than one only if a card was away during recovery.
    moves: Vec<Batch>,
}

impl Record {
    fn read(index: &Path) -> Result<Option<Self>> {
        match fs::read(index.with_file_name("download-volume.json")) {
            Ok(bytes) => Ok(Some(serde_json::from_slice(&bytes)?)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    fn write(&self, index: &Path) -> Result<()> {
        let file = index.with_file_name("download-volume.json");
        ensure!(replace_index(file, serde_json::to_vec(self)?, true), "cannot save download volume");
        #[cfg(unix)]
        File::open(index.parent().unwrap())?.sync_all()?;
        Ok(())
    }

    fn resolve(&mut self, indexed: &HashSet<PathBuf>) {
        for batch in &mut self.moves {
            if batch.committed.is_some() {
                continue;
            }
            let committed = batch.files.values().any(|copy| indexed.contains(&copy.new));
            if committed {
                self.chosen.clone_from(&batch.to);
            }
            batch.committed = Some(committed);
        }
    }

    /// Keep a detached card's work until the card returns. Never delete an
    /// indexed file or a replacement written by somebody else.
    fn finish(&mut self, indexed: &HashSet<PathBuf>, roots: &[PathBuf]) {
        self.resolve(indexed);
        for batch in &mut self.moves {
            let committed = batch.committed == Some(true);
            batch.files.retain(|old, copy| {
                if !roots.contains(&batch.to) {
                    return true;
                }
                if copy.part.parent() == copy.new.parent()
                    && copy.part.file_name().and_then(|s| s.to_str()).is_some_and(|s| s.starts_with(".umbra-move-") && s.ends_with(".part"))
                    && !indexed.contains(&copy.part) && relative(roots, &copy.part).is_some()
                    && fs::remove_file(&copy.part).is_err()
                {
                    return true;
                }
                let Some(after) = &copy.after else { return false };
                if !copy.new.starts_with(&batch.to) || relative(roots, &copy.new).is_none() {
                    return false;
                }
                if !stamp(&copy.new).is_ok_and(|s| s == *after) {
                    return false;
                }
                if !committed {
                    return !indexed.contains(&copy.new) && fs::remove_file(&copy.new).is_err();
                }
                if indexed.contains(old) || !indexed.contains(&copy.new) {
                    return false;
                }
                if !roots.iter().any(|r| old.starts_with(r)) {
                    return true;
                }
                relative(roots, old).is_some() && stamp(old).is_ok_and(|s| s == copy.before) && fs::remove_file(old).is_err()
            });
        }
        self.moves.retain(|m| !m.files.is_empty());
    }
}

pub(super) fn chosen(file: &Path, index: &HashMap<String, super::Entry>) -> Option<PathBuf> {
    let mut record = Record::read(file).ok()??;
    if !record.moves.is_empty() {
        record.resolve(&index.values().map(|e| e.path.clone()).collect());
    }
    record.chosen.is_absolute().then_some(record.chosen)
}

/// Called while MOVING is exclusive, at startup and when storage is checked.
pub(super) fn recover() {
    let file = STATE.read().unwrap().file.clone();
    if file.as_os_str().is_empty() {
        return;
    }
    let Ok(Some(mut record)) = Record::read(&file) else { return };
    if record.moves.is_empty() {
        return;
    }
    let mut roots = vec![default_folder()];
    roots.extend(crate::platform::get().download_volumes().into_iter().map(|(dir, _, _)| dir));
    let _writing = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    let indexed = STATE.read().unwrap().index.values().map(|e| e.path.clone()).collect();
    record.finish(&indexed, &roots);
    let _ = record.write(&file);
}

pub fn recheck() {
    let _alone = MOVING.write().unwrap_or_else(|e| e.into_inner());
    recover();
}

#[derive(Default)]
struct Copies {
    made: Vec<PathBuf>,
    files: HashMap<PathBuf, Copied>,
}

impl Drop for Copies {
    fn drop(&mut self) {
        for path in &self.made {
            let _ = fs::remove_file(path);
        }
    }
}

/// Only the final check and index switch exclude retagging and deletion. The state
/// lock that every song row needs is never held across a disk operation.
fn commit(state: &RwLock<State>, copies: &mut Copies, to: &Path, cancel: &AtomicBool, mut record: Record) -> Result<Report> {
    let _writing = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    let _one = INDEX_WRITE.lock().unwrap_or_else(|e| e.into_inner());
    let (mut index, file) = {
        let st = state.read().unwrap();
        (st.index.clone(), st.file.clone())
    };
    let mut report = Report::default();
    let mut moved = HashMap::new();
    for entry in index.values_mut() {
        check(cancel)?;
        if let Some(copy) = copies.files.get(&entry.path) {
            ensure!(stamp(&entry.path)? == copy.before && Some(stamp(&copy.new)?) == copy.after, "song changed during copy");
            moved.insert(entry.path.clone(), copy.new.clone());
            entry.path.clone_from(&copy.new);
            report.moved += 1;
        } else if !entry.path.starts_with(to) {
            report.left += 1;
        }
    }
    ensure!(moved.len() == copies.files.len() && to.is_dir(), "download changed during move");
    check(cancel)?;
    if !moved.is_empty() {
        let bytes = serde_json::to_vec(&index)?;
        check(cancel)?;
        ensure!(replace_index(file.clone(), bytes, true), "download index unavailable");
        copies.made.clear();
    }
    // The persisted journal now either points at the new indexed files or
    // contains no work. Save the choice before reporting success in both cases.
    record.chosen = to.to_owned();
    record.moves.last_mut().unwrap().committed = Some(true);
    let persisted = record.write(&file);
    if moved.is_empty() && persisted.is_err() {
        return persisted.map(|_| report);
    }
    {
        let mut st = state.write().unwrap();
        for entry in st.index.values_mut() {
            if let Some(new) = moved.get(&entry.path) {
                entry.path.clone_from(new);
            }
        }
        if !moved.is_empty() {
            st.moved = moved;
        }
        st.folder = to.to_owned();
    }
    persisted?;
    let batch = record.moves.last_mut().unwrap();
    batch.files.retain(|old, copy| {
        if stamp(&copy.new).ok() != copy.after || !stamp(old).is_ok_and(|s| s == copy.before) || fs::remove_file(old).is_err() {
            report.left += 1;
            return true;
        }
        false
    });
    if batch.files.is_empty() {
        record.moves.pop();
    }
    // If removing the completed entries fails, replay is harmless.
    let _ = record.write(&file);
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::downloads::{Entry, FileFormat, FileLyrics};

    struct Folders {
        base: PathBuf,
        roots: [PathBuf; 2],
        state: RwLock<State>,
    }

    impl Folders {
        fn new() -> Self {
            let base = std::env::temp_dir().join(format!("umbra-relocate-{}", uuid::Uuid::new_v4()));
            let roots = [base.join("internal"), base.join("card")];
            for dir in &roots {
                fs::create_dir_all(dir.join("Artist/Mix")).unwrap();
            }
            let file = base.join("downloads.json");
            let path = roots[0].join("Artist/Mix/Song.opus");
            fs::write(&path, "audio and tags").unwrap();
            let entry = Entry {
                path, duration_ms: 83_000, loudness_db: None, stands_for: None, videos: vec![], song: None, track: None,
                list: Some("mix".into()), kept_for: vec!["mix".into()],
            };
            let index = HashMap::from([("one".into(), entry.clone()), ("also".into(), entry)]);
            fs::write(&file, serde_json::to_vec(&index).unwrap()).unwrap();
            let state = RwLock::new(State {
                index, file, folder: roots[0].clone(), default_name: "Umbra", per_list: true, per_artist: true,
                file_lyrics: FileLyrics::Synced, format: FileFormat::Opus, opus_only: false, gone: HashSet::new(),
                saved: Vec::new(), by_video: HashMap::new(), moved: HashMap::new(),
            });
            Self { base, roots, state }
        }

        fn change(&self, existing: bool) -> Result<Report> {
            relocate(&self.state, &self.roots, &self.roots[1], existing, &AtomicBool::new(false))
        }

        fn saved(&self) -> HashMap<String, Entry> {
            serde_json::from_slice(&fs::read(self.base.join("downloads.json")).unwrap()).unwrap()
        }
    }

    impl Drop for Folders {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.base);
        }
    }

    #[test]
    fn new_only_then_gather_preserves_tags_aliases_and_other_files() {
        let p = Folders::new();
        let old = p.saved()["one"].path.clone();
        fs::write(old.with_extension("txt"), "local note").unwrap();
        let other = p.roots[1].join("Artist/Mix/Song.opus");
        fs::write(&other, "different song").unwrap();
        assert_eq!(p.change(false).unwrap(), Report::default());
        assert_eq!(p.state.read().unwrap().folder, p.roots[1]);
        assert_eq!(p.saved()["one"].path, old);
        assert_eq!(p.change(true).unwrap(), Report { moved: 2, left: 0 });
        let saved = p.saved();
        assert_eq!(saved["one"].path, saved["also"].path);
        assert_eq!(saved["one"].kept_for, ["mix"]);
        assert_eq!(saved["one"].path, other.with_file_name("Song (2).opus"));
        assert_eq!(fs::read_to_string(&saved["one"].path).unwrap(), "audio and tags");
        assert_eq!(fs::read_to_string(&other).unwrap(), "different song");
        assert!(!old.exists() && old.with_extension("txt").exists());
        assert_eq!(p.change(true).unwrap(), Report::default());
    }

    #[test]
    fn cleanup_preserves_old_files_even_after_reenable_or_a_failed_index_write() {
        let p = Folders::new();
        let old = p.saved()["one"].path.clone();
        let tmp = p.base.join("downloads.json.tmp");
        fs::create_dir(&tmp).unwrap();
        assert!(!super::super::release_kept(&p.state));
        assert_eq!(p.state.read().unwrap().index["one"].kept_for, ["mix"]);
        assert_eq!(p.saved()["one"].kept_for, ["mix"]);
        fs::remove_dir(&tmp).unwrap();
        assert!(super::super::release_kept(&p.state));
        let mut saved = p.saved();
        assert!(saved["one"].kept_for.is_empty());
        let mut new = saved["one"].clone();
        new.kept_for.push("mix".into());
        saved.insert("new".into(), new);
        let (gone, _) = super::super::relist_index(&mut saved, &["mix".into()], Some(&[("mix", HashSet::new())]));
        assert_eq!(gone, ["new"]);
        assert!(old.is_file());
    }

    #[test]
    fn chosen_volume_survives_without_waiting_for_a_preferences_save() {
        for existing in [false, true] {
            let p = Folders::new();
            p.change(existing).unwrap();
            let index = p.base.join("downloads.json");
            assert_eq!(chosen(&index, &p.saved()), Some(p.roots[1].clone()));
        }
        let p = Folders::new();
        fs::create_dir(p.base.join("download-volume.json.tmp")).unwrap();
        assert!(p.change(false).is_err());
        assert_eq!(p.state.read().unwrap().folder, p.roots[0]);
    }

    #[test]
    fn interrupted_move_recovers_against_the_durable_index() {
        for committed in [false, true] {
            let p = Folders::new();
            let file = p.base.join("downloads.json");
            let mut index = p.saved();
            let old = index["one"].path.clone();
            let new = p.roots[1].join("Song (2).opus");
            let other = p.roots[1].join("Song.opus");
            fs::write(&other, "someone else").unwrap();
            fs::copy(&old, &new).unwrap();
            let part = p.roots[1].join(".umbra-move-123.part");
            fs::write(&part, "unfinished").unwrap();
            let copy = Copied { new: new.clone(), part: part.clone(), before: stamp(&old).unwrap(), after: Some(stamp(&new).unwrap()) };
            let batch = Batch { to: p.roots[1].clone(), files: HashMap::from([(old.clone(), copy)]), committed: None };
            Record { chosen: p.roots[0].clone(), moves: vec![batch] }.write(&file).unwrap();
            if committed {
                for e in index.values_mut() {
                    e.path.clone_from(&new);
                }
                fs::write(&file, serde_json::to_vec(&index).unwrap()).unwrap();
            }
            assert_eq!(chosen(&file, &p.saved()), Some(p.roots[usize::from(committed)].clone()));
            let indexed = p.saved().into_values().map(|e| e.path).collect();
            let mut record = Record::read(&file).unwrap().unwrap();
            record.finish(&indexed, &p.roots[..1]);
            assert!(part.is_file() && !record.moves.is_empty());
            record.finish(&indexed, &p.roots);
            assert!(record.moves.is_empty() && !part.exists());
            assert_eq!((old.exists(), new.exists()), (!committed, committed));
            assert_eq!(fs::read_to_string(other).unwrap(), "someone else");
            assert_eq!(fs::read_to_string(&p.saved()["one"].path).unwrap(), "audio and tags");
        }
    }

    #[test]
    fn failed_index_swap_keeps_the_only_copy_and_rolls_back() {
        let p = Folders::new();
        let old = p.saved()["one"].path.clone();
        fs::create_dir(p.base.join("downloads.json.tmp")).unwrap();
        assert!(p.change(true).is_err());
        assert_eq!(p.state.read().unwrap().folder, p.roots[0]);
        assert_eq!(p.saved()["one"].path, old);
        assert_eq!(fs::read_to_string(&old).unwrap(), "audio and tags");
        assert!(!p.roots[1].join("Artist/Mix/Song.opus").exists());
    }

    #[test]
    fn cancel_detach_and_reinsert() {
        let p = Folders::new();
        let old = p.saved()["one"].path.clone();
        let to = &p.roots[1];
        assert!(relocate(&p.state, &p.roots, to, true, &AtomicBool::new(true)).is_err());
        assert!(relocate(&p.state, &p.roots[..1], to, true, &AtomicBool::new(false)).is_err());
        assert_eq!(p.state.read().unwrap().folder, p.roots[0]);
        let away = relocate(&p.state, &p.roots[1..], to, true, &AtomicBool::new(false)).unwrap();
        assert_eq!(away, Report { moved: 0, left: 2 });
        assert_eq!(p.saved()["one"].path, old);
        assert!(old.is_file());
        assert_eq!(p.change(true).unwrap().moved, 2);
    }
}
