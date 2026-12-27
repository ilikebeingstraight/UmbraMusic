//! In place of `tray.rs`: a phone has no tray. Its media notification is `Platform::media`.

#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cmd {
    Click,
    Toggle,
    PlayPause,
    Next,
    Prev,
    Recognize,
    Quit,
}

pub fn double_click_time() -> std::time::Duration {
    std::time::Duration::from_millis(400)
}

#[derive(Debug)]
pub struct Unsupported(pub String);

impl std::fmt::Display for Unsupported {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Unsupported {}

pub struct Tray;

impl Tray {
    pub fn new(_: &crate::appicon::Variant, _wait: bool, _wake: impl Fn() + Send + Sync + Clone + 'static) -> anyhow::Result<Self> {
        Err(Unsupported("not on a phone".into()).into())
    }

    pub fn visible(&self) -> bool {
        false
    }

    pub fn set_shown(&mut self, _: bool) {}

    pub fn set_now(&mut self, _: Option<(&str, &str)>, _playing: bool) {}
}

pub fn take() -> Vec<Cmd> {
    Vec::new()
}

pub fn interacting() -> bool {
    false
}

pub fn finish_interaction() {}
