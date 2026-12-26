//! Umbra puts itself on the computer, and takes itself off again: there's no separate
//! installer program. The same exe, named `Umbra-Setup….exe` (as a release has it) or
//! started with `--setup`, shows the setup window (`ui::setup`); Windows' list of apps
//! starts the installed one with `--uninstall`.
//!
//! It installs for the user alone, so Windows asks for no admin rights: the exe, its other
//! icons and the licence in one folder, shortcuts, and an entry in the list of apps. A
//! marker beside the exe (`MARKER`) says setup put it there, so updates may replace it.
//!
//! Dev hooks: `UMBRA_SETUP_TEST=<folder>` keeps shortcuts in that folder and the list's entry
//! under a key of its own, so a try leaves the real ones alone. `--silent` shows no window,
//! `--dir=<folder>` picks the place, `--forget` also removes settings and sign-ins.

use std::path::{Path, PathBuf};

pub const EXE: &str = "umbra-music.exe";
/// The app as Windows lists it: in the Start menu, its search, and the list of apps.
pub const NAME: &str = "Umbra Music";
/// Beside an exe that setup installed.
pub const MARKER: &str = "installed.txt";

/// What a start asks for.
#[derive(Clone, Debug, PartialEq)]
pub enum Mode {
    Install,
    /// Take the copy in this folder off.
    Remove(PathBuf),
}

/// What this start asks for, by the exe's own name and its arguments.
#[cfg_attr(not(windows), allow(dead_code))]
fn mode(exe: &Path, args: &[String]) -> Option<Mode> {
    let has = |flag: &str| args.iter().any(|a| a == flag);
    if has("--uninstall") {
        let from = args.iter().find_map(|a| a.strip_prefix("--from=")).map(PathBuf::from);
        return Some(Mode::Remove(from.or_else(|| Some(exe.parent()?.to_owned()))?));
    }
    // Browsers name a second download "Umbra-Setup-0.6.0 (1).exe".
    let named = exe.file_stem().is_some_and(|n| n.to_string_lossy().to_lowercase().starts_with("umbra-setup"));
    (named || has("--setup")).then_some(Mode::Install)
}

/// Runs setup when this start asks for it: true once it's over, and the app isn't to open.
pub fn run_if_asked() -> bool {
    #[cfg(windows)]
    {
        imp::run()
    }
    #[cfg(not(windows))]
    false
}

#[cfg(windows)]
pub use imp::*;

#[cfg(windows)]
mod imp {
    use std::io::{Read, Write};
    use std::os::windows::process::CommandExt;
    use std::path::{Path, PathBuf};
    use std::process::Command;

    use anyhow::{Context, Result, ensure};
    use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, REG_DWORD, REG_SZ, RRF_RT_REG_SZ, RegDeleteTreeW, RegGetValueW, RegSetKeyValueW};
    use windows::core::{HSTRING, Interface, PCWSTR};

    use super::{EXE, MARKER, Mode, NAME, mode};

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const APPS: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Umbra";
    const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const SITE: &str = "https://github.com/ilikebeingstraight/UmbraMusic";

    /// The shortcut's file, whose name is what Windows shows and searches.
    fn lnk(folder: &Path) -> PathBuf {
        folder.join(format!("{NAME}.lnk"))
    }

    /// What to install where, as picked in the window.
    #[derive(Clone, Debug, PartialEq)]
    pub struct Choices {
        pub dir: PathBuf,
        pub desktop: bool,
        pub autostart: bool,
    }

    /// A copy that's installed already.
    #[derive(Clone, Debug)]
    pub struct Installed {
        pub dir: PathBuf,
        pub version: String,
    }

    pub(super) fn run() -> bool {
        let Ok(exe) = std::env::current_exe() else { return false };
        let args: Vec<String> = std::env::args().skip(1).collect();
        let Some(asked) = mode(&exe, &args) else { return false };
        let silent = args.iter().any(|a| a == "--silent");
        if let Mode::Remove(dir) = &asked
            && exe.parent() == Some(dir)
        {
            // A program can't delete itself: a copy of it elsewhere does.
            if let Err(e) = remove_from_outside(&exe, dir, &args) {
                eprintln!("{e:#}");
            }
            return true;
        }
        if !silent {
            crate::ui::setup::run(asked.clone());
        } else {
            let done = match &asked {
                Mode::Install => {
                    let mut choices = suggested();
                    if let Some(dir) = args.iter().find_map(|a| a.strip_prefix("--dir=")) {
                        choices.dir = PathBuf::from(dir.replace('/', "\\"));
                    }
                    install(&choices, &|_| {}).map(drop)
                }
                Mode::Remove(dir) => remove(dir, args.iter().any(|a| a == "--forget")),
            };
            if let Err(e) = done {
                eprintln!("{e:#}");
                std::process::exit(1);
            }
        }
        if matches!(asked, Mode::Remove(_)) {
            delete_after_exit(&exe);
        }
        true
    }

    /// Where shortcuts and the entry in the list of apps go.
    struct Places {
        programs: PathBuf,
        desktop: PathBuf,
        key: String,
        /// A try-out: what belongs to the user's real copy stays as it is.
        test: bool,
    }

    fn places() -> Result<Places> {
        use windows::Win32::UI::Shell::{FOLDERID_Desktop, FOLDERID_Programs};
        if let Some(dir) = std::env::var_os("UMBRA_SETUP_TEST").map(PathBuf::from) {
            return Ok(Places { programs: dir.join("Programs"), desktop: dir.join("Desktop"), key: r"Software\Umbra setup test".into(), test: true });
        }
        let folder = |id| crate::appicon::known_folder(id).context("Windows didn't say where shortcuts go");
        Ok(Places { programs: folder(&FOLDERID_Programs)?, desktop: folder(&FOLDERID_Desktop)?, key: APPS.into(), test: false })
    }

    fn set_text(key: &str, name: &str, value: &str) -> Result<()> {
        let data: Vec<u16> = value.encode_utf16().chain(Some(0)).collect();
        // SAFETY: the data and its length in bytes; Windows copies both.
        unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name), REG_SZ.0, Some(data.as_ptr().cast()), (data.len() * 2) as u32) }.ok()?;
        Ok(())
    }

    fn set_number(key: &str, name: &str, value: u32) -> Result<()> {
        // SAFETY: as above, four bytes.
        unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name), REG_DWORD.0, Some((&raw const value).cast()), 4) }.ok()?;
        Ok(())
    }

    fn text(key: &str, name: &str) -> Option<String> {
        let mut buf = [0u16; 2048];
        let mut size = std::mem::size_of_val(&buf) as u32;
        let name = HSTRING::from(name);
        let name = if name.is_empty() { PCWSTR::null() } else { PCWSTR(name.as_ptr()) };
        // SAFETY: an out-buffer of the size passed.
        let read = unsafe { RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(key), name, RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut size)) };
        read.is_ok().then(|| String::from_utf16_lossy(&buf[..buf.iter().position(|&c| c == 0).unwrap_or(buf.len())]))
    }

    /// The copy that's there already, if its exe still is.
    pub fn installed() -> Option<Installed> {
        let key = places().ok()?.key;
        let dir = PathBuf::from(text(&key, "InstallLocation")?);
        dir.join(EXE).exists().then(|| Installed { version: text(&key, "DisplayVersion").unwrap_or_default(), dir })
    }

    /// Where it goes unless something else is picked: over the copy that's there, else the
    /// user's own folder for programs.
    pub fn suggested() -> Choices {
        let there = installed();
        let places = places().ok();
        let desktop = there.is_none() || places.as_ref().is_some_and(|p| lnk(&p.desktop).exists());
        let autostart = there.is_some() && text(RUN, "umbra-music").is_some();
        let dir = there.map(|i| i.dir).unwrap_or_else(|| {
            let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
            local.join("Programs").join("Umbra")
        });
        Choices { dir, desktop, autostart }
    }

    /// A folder picked by hand gets one of Umbra's own inside, unless it is one or is empty.
    pub fn own_folder(picked: PathBuf) -> PathBuf {
        let named = picked.file_name().is_some_and(|n| n.eq_ignore_ascii_case("umbra"));
        if named || picked.join(MARKER).exists() { picked } else { picked.join("Umbra") }
    }

    /// Copies this exe into place and signs it up with Windows. `step` hears how far it is,
    /// 0 to 1. True when a copy that's open goes on as the old one until it's restarted.
    pub fn install(c: &Choices, step: &dyn Fn(f32)) -> Result<bool> {
        let places = places()?;
        let me = std::env::current_exe()?;
        std::fs::create_dir_all(&c.dir).with_context(|| format!("Couldn't make the folder {}", c.dir.display()))?;
        let exe = c.dir.join(EXE);
        let running = if me == exe { false } else { put(&me, &exe, &|p| step(p * 0.88))? };
        step(0.9);
        let icons = c.dir.join("icons");
        std::fs::create_dir_all(&icons)?;
        for v in crate::appicon::ALL.iter().filter(|v| v.id != crate::appicon::CLASSIC) {
            std::fs::write(icons.join(format!("{}.ico", v.id)), v.ico)?;
        }
        std::fs::write(c.dir.join("LICENSE.txt"), include_str!("../LICENSE"))?;
        std::fs::write(c.dir.join(MARKER), "Umbra's setup put this copy here, so it may update itself. Remove it in Windows' list of apps.\r\n")?;
        step(0.94);
        shortcut(&lnk(&places.programs), &exe)?;
        let desktop = lnk(&places.desktop);
        if c.desktop {
            shortcut(&desktop, &exe)?;
        } else if opens(&desktop, &exe) {
            let _ = std::fs::remove_file(&desktop);
        }
        step(0.97);
        sign_up(&places.key, &c.dir)?;
        if !places.test {
            crate::autostart::set_for(c.autostart, &exe)?;
        }
        step(1.0);
        Ok(running)
    }

    /// The entry in Windows' list of apps.
    fn sign_up(key: &str, dir: &Path) -> Result<()> {
        let exe = dir.join(EXE);
        let exe_text = exe.to_string_lossy();
        set_text(key, "DisplayName", NAME)?;
        set_text(key, "DisplayVersion", &crate::update::build_version())?;
        set_text(key, "Publisher", "ilikebeingstraight")?;
        set_text(key, "DisplayIcon", &exe_text)?;
        set_text(key, "InstallLocation", &dir.to_string_lossy())?;
        set_text(key, "UninstallString", &format!("\"{exe_text}\" --uninstall"))?;
        set_text(key, "QuietUninstallString", &format!("\"{exe_text}\" --uninstall --silent"))?;
        set_text(key, "URLInfoAbout", SITE)?;
        set_number(key, "NoModify", 1)?;
        set_number(key, "NoRepair", 1)?;
        let size = std::fs::metadata(&exe).map_or(0, |m| (m.len() / 1024) as u32);
        set_number(key, "EstimatedSize", size)
    }

    /// After an update the list of apps still has the old version: put right at launch.
    pub fn note_version() {
        let (Some(there), Ok(exe)) = (installed(), std::env::current_exe()) else { return };
        if there.dir.join(EXE) == exe
            && there.version != crate::update::build_version()
            && let Ok(places) = places()
            && let Err(e) = sign_up(&places.key, &there.dir)
        {
            log::warn!("list of apps: {e:#}");
        }
    }

    /// Writes `from` beside `to` and then takes its place, so `to` is never half written. The
    /// copy that's open keeps its file under another name: true when there is one.
    fn put(from: &Path, to: &Path, step: &dyn Fn(f32)) -> Result<bool> {
        let (old, new) = (to.with_extension("exe.old"), to.with_extension("exe.new"));
        let written = || -> std::io::Result<()> {
            let mut src = std::fs::File::open(from)?;
            let all = src.metadata()?.len().max(1);
            let mut dst = std::fs::File::create(&new)?;
            let (mut buf, mut done) = (vec![0u8; 1 << 20], 0u64);
            loop {
                let n = src.read(&mut buf)?;
                if n == 0 {
                    return dst.sync_all();
                }
                dst.write_all(&buf[..n])?;
                done += n as u64;
                step(done as f32 / all as f32);
            }
        };
        if let Err(e) = written() {
            let _ = std::fs::remove_file(&new);
            return Err(e).with_context(|| format!("Couldn't write to {}", to.parent().unwrap_or(to).display()));
        }
        let _ = std::fs::remove_file(&old);
        let mut aside = old;
        if to.exists() {
            // One from an update before, still open.
            if aside.exists() {
                aside = to.with_extension(format!("exe.old{}", std::process::id()));
            }
            std::fs::rename(to, &aside).context("Couldn't replace the version that's there")?;
        }
        if let Err(e) = std::fs::rename(&new, to) {
            let _ = std::fs::rename(&aside, to);
            return Err(e).context("Couldn't put the new version in place");
        }
        Ok(aside.exists() && std::fs::remove_file(&aside).is_err())
    }

    fn com() {
        use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
        // SAFETY: once more on a thread that has it already is harmless.
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    }

    fn shortcut(lnk: &Path, exe: &Path) -> Result<()> {
        use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile};
        use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
        com();
        if let Some(dir) = lnk.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let made = || -> windows::core::Result<()> {
            // SAFETY: a shell link of our own, on a thread with COM.
            unsafe {
                let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
                link.SetPath(&HSTRING::from(exe))?;
                if let Some(dir) = exe.parent() {
                    link.SetWorkingDirectory(&HSTRING::from(dir))?;
                }
                link.SetIconLocation(&HSTRING::from(exe), 0)?;
                link.SetDescription(&HSTRING::from("YouTube Music and Spotify playlists in one player"))?;
                link.cast::<IPersistFile>()?.Save(&HSTRING::from(lnk), true)
            }
        };
        made().with_context(|| format!("Couldn't make the shortcut {}", lnk.display()))
    }

    /// Whether a shortcut opens this exe.
    fn opens(lnk: &Path, exe: &Path) -> bool {
        use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile, STGM_READ};
        use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
        if !lnk.exists() {
            return false;
        }
        com();
        let target = || -> windows::core::Result<PathBuf> {
            let mut buf = [0u16; 1024];
            // SAFETY: as in `shortcut`; the buffer's length goes with it.
            unsafe {
                let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
                link.cast::<IPersistFile>()?.Load(&HSTRING::from(lnk), STGM_READ)?;
                link.GetPath(&mut buf, std::ptr::null_mut(), 0)?;
            }
            Ok(String::from_utf16_lossy(&buf[..buf.iter().position(|&c| c == 0).unwrap_or(0)]).into())
        };
        target().is_ok_and(|t| t.as_os_str().eq_ignore_ascii_case(exe))
    }

    /// Whether the copy in `dir` is open: its file can't be written to then.
    pub fn is_open(dir: &Path) -> bool {
        let exe = dir.join(EXE);
        exe.exists() && std::fs::OpenOptions::new().write(true).open(exe).is_err()
    }

    /// Takes the copy in `dir` off: what setup put there and nothing else, so a folder with
    /// other files in it stays. `forget`: settings, history and sign-ins too.
    pub fn remove(dir: &Path, forget: bool) -> Result<()> {
        let places = places()?;
        ensure!(dir.join(MARKER).exists(), "{} isn't a copy that Umbra's setup installed", dir.display());
        ensure!(!is_open(dir), "Umbra is still open. Close it and try again.");
        let exe = dir.join(EXE);
        std::fs::remove_file(&exe).with_context(|| format!("Couldn't delete {}", exe.display()))?;
        for lnk in [lnk(&places.programs), lnk(&places.desktop)] {
            if opens(&lnk, &exe) {
                let _ = std::fs::remove_file(&lnk);
            }
        }
        if !places.test {
            // Only what still points here: another copy may have taken it over.
            let here = |command: Option<String>| command.is_some_and(|c| c.to_lowercase().contains(&exe.to_string_lossy().to_lowercase()));
            if here(text(RUN, "umbra-music")) {
                crate::autostart::set_for(false, &exe)?;
            }
            for scheme in crate::deeplink::SCHEMES {
                let key = format!(r"Software\Classes\{scheme}");
                if here(text(&format!(r"{key}\shell\open\command"), "")) {
                    drop_key(&key);
                }
            }
        }
        for v in crate::appicon::ALL {
            let _ = std::fs::remove_file(dir.join("icons").join(format!("{}.ico", v.id)));
        }
        let _ = std::fs::remove_dir(dir.join("icons"));
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            if e.file_name().to_string_lossy().starts_with("umbra-music.exe.") {
                let _ = std::fs::remove_file(e.path());
            }
        }
        for name in ["LICENSE.txt", MARKER] {
            let _ = std::fs::remove_file(dir.join(name));
        }
        // Gone only if that was all there was in it.
        let _ = std::fs::remove_dir(dir);
        drop_key(&places.key);
        if forget {
            forget_everything()?;
        }
        Ok(())
    }

    fn drop_key(key: &str) {
        // SAFETY: the key's name alone.
        let res = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(key)) };
        if res.is_err() && res != ERROR_FILE_NOT_FOUND {
            eprintln!("{key}: {res:?}");
        }
    }

    /// Settings, history, caches and every saved sign-in. Songs downloaded to the Music
    /// folder stay: they're the listener's.
    fn forget_everything() -> Result<()> {
        let data = crate::data_dir();
        for name in crate::vault::NAMES {
            crate::vault::delete(name, &data);
        }
        // `…\umbra-music\data`: the folder above it is the app's own too.
        let own = data.parent().filter(|p| p.file_name().is_some_and(|n| n == "umbra-music")).unwrap_or(&data);
        if own.exists() {
            std::fs::remove_dir_all(own).with_context(|| format!("Couldn't delete all of {}", own.display()))?;
        }
        Ok(())
    }

    fn remove_from_outside(exe: &Path, dir: &Path, args: &[String]) -> Result<()> {
        let copy = std::env::temp_dir().join(format!("umbra-uninstall-{}.exe", std::process::id()));
        std::fs::copy(exe, &copy)?;
        let mut cmd = Command::new(&copy);
        cmd.args(args.iter().filter(|a| !a.starts_with("--from="))).arg(format!("--from={}", dir.display()));
        // It waits for this one to be gone, which has the file open until then.
        cmd.arg(format!("--after={}", std::process::id())).current_dir(std::env::temp_dir()).spawn()?;
        Ok(())
    }

    /// The uninstaller's own copy goes a moment after it has closed.
    fn delete_after_exit(exe: &Path) {
        let named = exe.file_name().is_some_and(|n| n.to_string_lossy().starts_with("umbra-uninstall-"));
        if !named || exe.parent() != Some(std::env::temp_dir().as_path()) && exe.parent().is_none_or(|p| !std::env::temp_dir().starts_with(p)) {
            return;
        }
        let line = format!("/D /C ping -n 3 127.0.0.1 >nul & del /F /Q \"{}\"", exe.display());
        let _ = Command::new("cmd.exe").raw_arg(line).creation_flags(CREATE_NO_WINDOW).current_dir(std::env::temp_dir()).spawn();
    }

    /// Opens the copy in `dir`, as Windows would: not as a part of setup.
    pub fn open(dir: &Path) {
        let _ = Command::new("explorer.exe").arg(dir.join(EXE)).spawn();
    }

    #[cfg(test)]
    pub(super) fn clear_test_key() {
        drop_key(r"Software\Umbra setup test");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setup_is_asked_for_by_name_or_flag() {
        let ask = |exe: &str, args: &[&str]| mode(Path::new(exe), &args.iter().map(|a| (*a).to_owned()).collect::<Vec<_>>());
        for exe in ["C:/Downloads/Umbra-Setup-0.6.0.exe", "C:/Downloads/umbra-setup-0.6.0 (1).exe", "Umbra-Setup.exe"] {
            assert_eq!(ask(exe, &[]), Some(Mode::Install), "{exe}");
        }
        assert_eq!(ask("C:/Umbra/umbra-music.exe", &["--setup"]), Some(Mode::Install));
        // The app itself, opened as ever or with a link.
        assert_eq!(ask("C:/Umbra/umbra-music.exe", &[]), None);
        assert_eq!(ask("C:/Umbra/umbra-music.exe", &["umbramusic://jam/x"]), None);
        assert_eq!(ask("C:/Umbra/umbra-music.exe", &["--uninstall"]), Some(Mode::Remove("C:/Umbra".into())));
        assert_eq!(ask("C:/Temp/umbra-uninstall-1.exe", &["--uninstall", "--from=C:/My apps/Umbra"]), Some(Mode::Remove("C:/My apps/Umbra".into())));
    }

    #[cfg(windows)]
    #[test]
    fn a_picked_folder_gets_one_of_its_own() {
        assert_eq!(own_folder("D:/Apps".into()), Path::new("D:/Apps").join("Umbra"));
        assert_eq!(own_folder("D:/Apps/Umbra".into()), Path::new("D:/Apps/Umbra"));
    }

    /// Installs over itself and off again, in a folder of its own that has another file in it.
    #[cfg(windows)]
    #[test]
    fn on_and_off_again() {
        let root = std::env::temp_dir().join(format!("umbra-music-setup-test-{}", std::process::id()));
        let dir = root.join("Umbra");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("mine.txt"), "not Umbra's").unwrap();
        // SAFETY: no other test reads this variable.
        unsafe { std::env::set_var("UMBRA_SETUP_TEST", &root) };
        assert!(installed().is_none());
        assert!(remove(&dir, false).is_err(), "nothing of setup's there yet");
        let choices = Choices { dir: dir.clone(), desktop: true, autostart: false };
        for _ in 0..2 {
            let seen = std::cell::Cell::new(0.0f32);
            install(&choices, &|p| {
                assert!(p >= seen.get(), "never back");
                seen.set(p);
            })
            .unwrap();
            assert_eq!(seen.get(), 1.0);
        }
        let there = installed().unwrap();
        assert_eq!((there.dir.as_path(), there.version), (dir.as_path(), crate::update::build_version()));
        let (start, desktop) = (root.join("Programs/Umbra Music.lnk"), root.join("Desktop/Umbra Music.lnk"));
        assert!(start.exists() && desktop.exists() && dir.join("icons/smoke.ico").exists());
        // Without the desktop's, it goes again.
        install(&Choices { desktop: false, ..choices }, &|_| {}).unwrap();
        assert!(start.exists() && !desktop.exists());
        remove(&dir, false).unwrap();
        assert!(installed().is_none());
        let left: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name()).collect();
        assert_eq!(left, ["mine.txt"], "only what isn't Umbra's stays");
        assert!(!start.exists());
        clear_test_key();
        std::fs::remove_dir_all(&root).unwrap();
    }
}
