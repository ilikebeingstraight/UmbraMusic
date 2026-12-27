//! In place of `node.rs`: Android doesn't let an app run programs it downloaded. Songs use
//! the QuickJS built into the app (jsc.rs).

use std::path::{Path, PathBuf};

pub fn installed(_http: &reqwest::Client, _data_dir: &Path) -> Option<PathBuf> {
    None
}

pub fn fetch_later(_http: &reqwest::Client, _data_dir: &Path) {}
