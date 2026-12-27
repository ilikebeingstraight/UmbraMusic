//! The file dialog: rfd's on a PC. On a phone the same calls open Android's own pickers
//! (`Platform::pick`). They block, so call them off the UI thread.

#[cfg(not(target_os = "android"))]
pub use rfd::FileDialog;

#[cfg(target_os = "android")]
pub use phone::FileDialog;

/// Keep a staging error distinct from closing a file dialog.
pub fn save(dialog: FileDialog) -> anyhow::Result<Option<std::path::PathBuf>> {
    #[cfg(target_os = "android")]
    return crate::platform::android::documents::save(&dialog.name.unwrap_or_default()).map(Some);
    #[cfg(not(target_os = "android"))]
    Ok(dialog.save_file())
}

/// Commit a completed export. Like the picker, this runs off the UI thread.
pub fn finish(path: &std::path::Path) -> anyhow::Result<()> {
    #[cfg(target_os = "android")]
    return crate::platform::android::documents::finish(path);
    #[cfg(not(target_os = "android"))]
    {
        let _ = path;
        Ok(())
    }
}

#[cfg(all(test, not(target_os = "android")))]
#[path = "platform/android/documents.rs"]
mod documents;

#[cfg(target_os = "android")]
mod phone {
    use std::path::{Path, PathBuf};

    use crate::platform::{self, Pick};

    #[derive(Default)]
    pub struct FileDialog {
        endings: Vec<String>,
        pub(super) name: Option<String>,
    }

    impl FileDialog {
        pub fn new() -> Self {
            Self::default()
        }

        /// Android's pickers have titles of their own.
        pub fn set_title(self, _: impl Into<String>) -> Self {
            self
        }

        pub fn set_directory(self, _: impl AsRef<Path>) -> Self {
            self
        }

        pub fn add_filter(mut self, _: impl Into<String>, endings: &[impl ToString]) -> Self {
            self.endings.extend(endings.iter().map(ToString::to_string));
            self
        }

        pub fn set_file_name(mut self, name: impl Into<String>) -> Self {
            self.name = Some(name.into());
            self
        }

        fn kind(&self) -> Pick {
            match self.endings.first().map(String::as_str) {
                Some("lrc" | "ttml" | "txt") => Pick::Lyrics,
                Some("jpg" | "jpeg" | "png" | "webp") => Pick::Picture,
                Some("json" | "jsonl") => Pick::Json,
                Some("ttf" | "otf") => Pick::Font,
                _ => Pick::Audio,
            }
        }

        pub fn pick_file(self) -> Option<PathBuf> {
            platform::get().pick(self.kind(), false).into_iter().next()
        }

        pub fn pick_files(self) -> Option<Vec<PathBuf>> {
            Some(platform::get().pick(self.kind(), true)).filter(|files| !files.is_empty())
        }

        /// A private staging path. Call `finish` after writing the file.
        pub fn save_file(self) -> Option<PathBuf> {
            platform::get().pick(Pick::Save { name: self.name.unwrap_or_default() }, false).into_iter().next()
        }

        /// The download folder is one of three the phone's settings offer, never picked.
        pub fn pick_folder(self) -> Option<PathBuf> {
            None
        }
    }
}
