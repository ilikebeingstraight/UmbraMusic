use std::{
    collections::{BTreeMap, HashMap},
    sync::{Arc, atomic::{AtomicBool, Ordering}, mpsc},
    io::Write as _,
    path::{Path, PathBuf},
};

/// The folder where `eframe` will store its state.
///
/// The given `app_id` is either the
/// [`egui::ViewportBuilder::app_id`] of [`crate::NativeOptions::viewport`]
/// or the title argument to [`crate::run_native`].
///
/// On native, the path is:
/// * Linux:   `/home/UserName/.local/share/APP_ID`
/// * macOS:   `/Users/UserName/Library/Application Support/APP_ID`
/// * Windows: `C:\Users\UserName\AppData\Roaming\APP_ID\data`
pub fn storage_dir(app_id: &str) -> Option<PathBuf> {
    use egui::os::OperatingSystem as OS;
    use std::env::var_os;
    match OS::from_target_os() {
        OS::Nix => var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| std::env::home_dir().map(|p| p.join(".local").join("share")))
            .map(|p| {
                p.join(
                    app_id
                        .to_lowercase()
                        .replace(|c: char| c.is_ascii_whitespace(), ""),
                )
            }),
        OS::Mac => std::env::home_dir().map(|p| {
            p.join("Library")
                .join("Application Support")
                .join(app_id.replace(|c: char| c.is_ascii_whitespace(), "-"))
        }),
        OS::Windows => roaming_appdata().map(|p| p.join(app_id).join("data")),
        OS::Unknown | OS::Android | OS::IOS => None,
    }
}

// Adapted from
// https://github.com/rust-lang/cargo/blob/6e11c77384989726bb4f412a0e23b59c27222c34/crates/home/src/windows.rs#L19-L37
#[cfg(all(windows, not(target_vendor = "uwp")))]
#[expect(unsafe_code)]
fn roaming_appdata() -> Option<PathBuf> {
    use core::ptr;
    use core::slice;
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt as _;

    use windows_sys::Win32::Foundation::S_OK;
    use windows_sys::Win32::System::Com::CoTaskMemFree;
    use windows_sys::Win32::UI::Shell::{
        FOLDERID_RoamingAppData, KF_FLAG_DONT_VERIFY, SHGetKnownFolderPath,
    };

    unsafe extern "C" {
        fn wcslen(buf: *const u16) -> usize;
    }
    let mut path_raw = ptr::null_mut();

    // SAFETY: SHGetKnownFolderPath allocates for us, we don't pass any pointers to it.
    // See https://learn.microsoft.com/en-us/windows/win32/api/shlobj_core/nf-shlobj_core-shgetknownfolderpath
    let result = unsafe {
        SHGetKnownFolderPath(
            &FOLDERID_RoamingAppData,
            KF_FLAG_DONT_VERIFY as u32,
            core::ptr::null_mut(),
            &raw mut path_raw,
        )
    };

    let path = if result == S_OK {
        // SAFETY: SHGetKnownFolderPath indicated success and is supposed to allocate a null-terminated string for us.
        let path_slice = unsafe { slice::from_raw_parts(path_raw, wcslen(path_raw)) };
        Some(PathBuf::from(OsString::from_wide(path_slice)))
    } else {
        None
    };

    // SAFETY:
    // This memory got allocated by SHGetKnownFolderPath, we didn't touch anything in the process.
    // A null ptr is a no-op for `CoTaskMemFree`, so in case this failed we're still good.
    // https://learn.microsoft.com/en-us/windows/win32/api/combaseapi/nf-combaseapi-cotaskmemfree
    unsafe { CoTaskMemFree(path_raw.cast()) };

    path
}

#[cfg(any(not(windows), target_vendor = "uwp"))]
fn roaming_appdata() -> Option<PathBuf> {
    None
}

// ----------------------------------------------------------------------------

/// A key-value store backed by a [RON](https://github.com/ron-rs/ron) file on disk.
/// Used to restore egui state, glow window position/size and app state.
pub struct FileStorage {
    ron_filepath: PathBuf,
    kv: HashMap<String, String>,
    dirty: bool,
    retry: Arc<AtomicBool>,
    writer: Option<mpsc::Sender<Save>>,
    worker: Option<std::thread::JoinHandle<()>>,
}

impl Drop for FileStorage {
    fn drop(&mut self) {
        // A save that failed gets one more try before the app is gone.
        if self.retry.swap(false, Ordering::AcqRel) || self.dirty {
            self.enqueue(None);
        }
        drop(self.writer.take());
        if let Some(join_handle) = self.worker.take() {
            profiling::scope!("wait_for_save");
            join_handle.join().ok();
        }
    }
}

impl FileStorage {
    /// Store the state in this .ron file.
    pub(crate) fn from_ron_filepath(ron_filepath: impl Into<PathBuf>) -> Self {
        profiling::function_scope!();
        let ron_filepath: PathBuf = ron_filepath.into();
        log::debug!("Loading app state from {}…", ron_filepath.display());
        Self {
            kv: read_ron(&ron_filepath).unwrap_or_default(),
            ron_filepath,
            dirty: false,
            retry: Arc::default(),
            writer: None,
            worker: None,
        }
    }

    /// Find a good place to put the files that the OS likes.
    pub fn from_app_id(app_id: &str) -> Option<Self> {
        profiling::function_scope!();
        if let Some(data_dir) = storage_dir(app_id) {
            if let Err(err) = std::fs::create_dir_all(&data_dir) {
                log::warn!(
                    "Saving disabled: Failed to create app path at {}: {err}",
                    data_dir.display()
                );
                None
            } else {
                Some(Self::from_ron_filepath(data_dir.join("app.ron")))
            }
        } else {
            log::warn!("Saving disabled: Failed to find path to data_dir.");
            None
        }
    }
}

type Import = (BTreeMap<String, String>, Box<dyn FnOnce(bool) + Send>);

struct Save {
    values: HashMap<String, String>,
    import: Option<Import>,
}

/// The one writer owns the order of ordinary saves and imports. A queued
/// autosave can still hold old values when the import ahead of it succeeds.
fn persist(
    jobs: mpsc::Receiver<Save>,
    retry: Arc<AtomicBool>,
    write: impl Fn(&HashMap<String, String>) -> std::io::Result<()>,
) {
    let mut overrides = BTreeMap::<String, String>::new();
    for Save { mut values, import } in jobs {
        values.extend(overrides.clone());
        if let Some((patch, _)) = &import {
            values.extend(patch.clone());
        }
        let result = write(&values);
        if let Err(err) = &result {
            retry.store(true, Ordering::Release);
            log::warn!("Failed to save app state: {err}");
        }
        if let Some((patch, done)) = import {
            if result.is_ok() {
                overrides.extend(patch);
            }
            done(result.is_ok());
        }
    }
}

impl FileStorage {
    fn enqueue(&mut self, import: Option<Import>) {
        if self.writer.is_none() {
            let (send, jobs) = mpsc::channel();
            let retry = self.retry.clone();
            let file = self.ron_filepath.clone();
            match std::thread::Builder::new()
                .name("eframe_persist".to_owned())
                .spawn(move || persist(jobs, retry, |values| save_to_disk(&file, values)))
            {
                Ok(worker) => {
                    self.writer = Some(send);
                    self.worker = Some(worker);
                }
                Err(err) => log::warn!("Failed to start app state writer: {err}"),
            }
        }
        let job = Save { values: self.kv.clone(), import };
        let unsent = match &self.writer {
            Some(writer) => writer.send(job).err().map(|e| e.0),
            None => Some(job),
        };
        self.dirty = unsent.is_some();
        if let Some(job) = unsent {
            self.writer = None;
            if let Some((_, done)) = job.import {
                done(false);
            }
        }
    }
}

impl crate::Storage for FileStorage {
    fn get_string(&self, key: &str) -> Option<String> {
        self.kv.get(key).cloned()
    }

    fn set_string(&mut self, key: &str, value: String) {
        if self.kv.get(key) != Some(&value) {
            self.kv.insert(key.to_owned(), value);
            self.dirty = true;
        }
    }

    fn remove_string(&mut self, key: &str) {
        self.kv.remove(key);
        self.dirty = true;
    }

    fn flush(&mut self) {
        if self.retry.swap(false, Ordering::AcqRel) || self.dirty {
            self.enqueue(None);
        }
    }

    fn commit_on_restart(
        &mut self,
        values: BTreeMap<String, String>,
        done: Box<dyn FnOnce(bool) + Send>,
    ) {
        self.enqueue(Some((values, done)));
    }
}

fn save_to_disk(path: &Path, kv: &HashMap<String, String>) -> std::io::Result<()> {
    replace_file(path, |writer| {
        ron::Options::default()
            .to_io_writer_pretty(writer, kv, Default::default())
            .map_err(std::io::Error::other)
    })
}

fn replace_file(
    path: &Path,
    write: impl FnOnce(&mut std::io::BufWriter<std::fs::File>) -> std::io::Result<()>,
) -> std::io::Result<()> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    // Never open the live state for writing. A temp left by a killed process
    // is skipped, including if this process got the same PID.
    let (temp, file) = loop {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let temp = path.with_file_name(format!(".eframe-{}-{id}.tmp", std::process::id()));
        match std::fs::File::create_new(&temp) {
            Ok(file) => break (temp, file),
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(err),
        }
    };
    let mut writer = std::io::BufWriter::new(file);
    let result = write(&mut writer)
        .and_then(|()| writer.flush())
        .and_then(|()| writer.get_ref().sync_all());
    drop(writer);
    let result = result.and_then(|()| std::fs::rename(&temp, path));
    if result.is_err() {
        let _ = std::fs::remove_file(temp);
    }
    result
}

// ----------------------------------------------------------------------------

fn read_ron<T>(ron_path: impl AsRef<Path>) -> Option<T>
where
    T: serde::de::DeserializeOwned,
{
    profiling::function_scope!();
    match std::fs::File::open(ron_path) {
        Ok(file) => {
            let reader = std::io::BufReader::new(file);
            match ron::de::from_reader(reader) {
                Ok(value) => Some(value),
                Err(err) => {
                    log::warn!("Failed to parse RON: {err}");
                    None
                }
            }
        }
        Err(_err) => {
            // File probably doesn't exist. That's fine.
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interrupted_replacement_leaves_the_settings_and_queue_intact() {
        let dir = std::env::temp_dir().join(format!("eframe-store-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("app.ron");
        let old = HashMap::from([
            ("queue".to_owned(), "first,second".to_owned()),
            ("autoplay".to_owned(), "1".to_owned()),
        ]);
        save_to_disk(&path, &old).unwrap();
        let failed = replace_file(&path, |out| {
            std::io::Write::write_all(out, b"partial settings")?;
            assert_eq!(read_ron(&path), Some(old.clone()));
            Err(std::io::Error::other("no space left"))
        });
        assert!(failed.is_err());
        assert_eq!(read_ron(&path), Some(old));
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn a_slow_prior_save_cannot_overtake_a_checked_import() {
        use crate::Storage as _;

        let (send, jobs) = mpsc::channel();
        let mut store = FileStorage::from_ron_filepath(PathBuf::new());
        store.writer = Some(send);
        let retry = store.retry.clone();
        let (step, gate) = mpsc::channel();
        let (written, results) = mpsc::channel();
        store.worker = Some(std::thread::spawn(move || {
            persist(jobs, retry, |values| {
                if values["queue"] == "first" {
                    gate.recv().unwrap();
                }
                written.send(values.clone()).unwrap();
                Ok(())
            });
        }));
        store.set_string("queue", "first".to_owned());
        store.set_string("autoplay", "1".to_owned());
        store.flush();
        store.set_string("queue", "second".to_owned());
        let (done, completion) = mpsc::channel();
        store.commit_on_restart(
            BTreeMap::from([("autoplay".to_owned(), "0".to_owned())]),
            Box::new(move |saved| done.send(saved).unwrap()),
        );
        store.set_string("queue", "third".to_owned());
        store.flush();
        assert!(completion.try_recv().is_err());
        step.send(()).unwrap();
        assert_eq!(results.recv().unwrap()["autoplay"], "1");
        assert_eq!(results.recv().unwrap()["autoplay"], "0");
        assert!(completion.recv().unwrap());
        let later = results.recv().unwrap();
        assert_eq!(later["autoplay"], "0");
        assert_eq!(later["queue"], "third");
    }

    fn directories_storage_dir(app_id: &str) -> Option<PathBuf> {
        directories::ProjectDirs::from("", "", app_id)
            .map(|proj_dirs| proj_dirs.data_dir().to_path_buf())
    }

    #[test]
    fn storage_path_matches_directories() {
        use super::storage_dir;
        for app_id in [
            "MyApp", "My App", "my_app", "my-app", "My.App", "my/app", "my:app", r"my\app",
        ] {
            assert_eq!(directories_storage_dir(app_id), storage_dir(app_id));
        }
    }
}
