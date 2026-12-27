//! Format and grouping apply to new files. Lyrics can also change existing tags.

use egui::{Align, Id, Rect, Shape, Stroke, pos2, vec2};

use super::super::{App, widgets};
use super::look::{self, Role};
use super::motion::Feel;
use super::parts::{Icon, M, Pen};
use super::settings::{self, Sub};
use crate::downloads::{self, FileFormat, FileLyrics};
use crate::theme::{self, icon};

pub(super) fn format(f: FileFormat) -> &'static str {
    match f {
        FileFormat::Aac => tr!("phone-set-format-aac"),
        FileFormat::Opus => tr!("phone-set-format-opus"),
        FileFormat::Mp3 => tr!("phone-set-format-mp3"),
    }
}

fn lyrics(l: FileLyrics) -> &'static str {
    match l {
        FileLyrics::Synced => tr!("settings-file-lyrics-synced"),
        FileLyrics::Plain => tr!("settings-file-lyrics-plain"),
        FileLyrics::Off => tr!("settings-file-lyrics-off"),
    }
}

pub fn links(app: &mut App, pen: &mut Pen, mut y: f32) -> f32 {
    let id = Id::unique("m-download-options");
    if settings::row(pen, y, id.with("files"), tr!("phone-set-files"), format(downloads::format())) {
        app.mobile.sub = Sub::DownloadOptions;
    }
    y += 56.0;
    if settings::row(pen, y, id.with("folder"), tr!("settings-download-folder"), "") {
        app.mobile.sub = Sub::DownloadFolder;
    }
    y += 56.0;
    if !crate::sources::current().is_empty() {
        if settings::row(pen, y, id.with("sources"), tr!("settings-sources-downloads"), "") {
            app.mobile.sub = Sub::Sources;
        }
        y += 56.0;
    }
    y
}

/// Give every option the full tray height. When an option would be cut short,
/// use full-width rows with the same IDs and a reserved check column.
pub(super) fn tray(pen: &mut Pen, id: Id, mut y: f32, labels: &[&str], selected: Option<usize>) -> (f32, Option<usize>) {
    let look = pen.look.clone();
    let (left, w) = (pen.left + M, pen.wide() - 2.0 * M);
    let cell = (w - 8.0) / labels.len() as f32;
    let rtl = crate::i18n::rtl();
    let slot = |i: usize| if rtl { labels.len() - 1 - i } else { i };
    let compact = cell >= 48.0 && look.text <= 1.15 && w >= 280.0
        && labels.iter().all(|s| pen.text(Role::Body, s, look.ink, f32::INFINITY).size().x + 16.0 <= cell);
    let mut at = -1.0;
    if compact {
        let rect = Rect::from_min_size(pos2(left, y), vec2(w, 48.0));
        if !pen.sees(rect) {
            return (rect.bottom(), None);
        }
        pen.raised(rect, 22.0, 0.0);
        if let Some(i) = selected {
            at = pen.touch.glide(pen.ui.ctx(), id.with("choice"), slot(i) as f32, Feel::LINE);
            let fill = Rect::from_min_size(pos2(left + 4.0 + at * cell, y + 4.0), vec2(cell, 40.0));
            pen.ui.painter().add(Shape::convex_polygon(widgets::squircle(fill, 18.0), look.ink, Stroke::NONE));
        }
    }
    let mut picked = None;
    for (i, &label) in labels.iter().enumerate() {
        let on = selected == Some(i);
        let rect = if compact {
            let col = slot(i) as f32;
            let rect = Rect::from_min_size(pos2(left + 4.0 + cell * col, y), vec2(cell, 48.0));
            let k = 1.0 - (at - col).abs().min(1.0);
            pen.write(rect.center(), Align::Center, Role::Body, label, theme::lerp_color(look.ink2, look.canvas, k), cell - 8.0);
            rect
        } else {
            let text = widgets::galley_wrapped(pen.ui, label, look::typed(Role::Row, look.text).font, look.ink, w - 38.0, usize::MAX);
            let height = (text.size().y + 20.0).max(52.0);
            let rect = Rect::from_min_size(pos2(pen.left, y), vec2(pen.wide(), height));
            y = rect.bottom();
            if !pen.sees(rect) {
                continue;
            }
            let x = if rtl { pen.right - M - text.size().x } else { left };
            pen.ui.painter().galley(pos2(x, rect.center().y - text.size().y / 2.0), text, look.ink);
            if on {
                let end = if rtl { left + 10.0 } else { pen.right - M - 10.0 };
                pen.draw_icon(pos2(end, rect.center().y), Icon::Glyph(icon::CHECK), 20.0, look::ON);
            }
            rect
        };
        let tap = pen.tap(id.with(i), rect);
        if let Some(response) = pen.ui.ctx().read_response(id.with(i)) {
            response.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, label));
        }
        pen.lit(rect, tap.press);
        if tap.tapped && !on {
            picked = Some(i);
            super::haptic::play(crate::platform::Haptic::Step);
        }
    }
    (if compact { y + 48.0 } else { y }, picked)
}

pub fn choice<T: Copy + PartialEq>(pen: &mut Pen, id: Id, mut y: f32, title: &str, why: &str, options: &[T], chosen: T, label: impl Fn(T) -> &'static str, set: impl Fn(T)) -> f32 {
    let (left, w) = (pen.left + M, pen.wide() - M * 2.0);
    let (x, align) = if crate::i18n::rtl() { (pen.right - M, Align::Max) } else { (left, Align::Min) };
    y += pen.lines(pos2(x, y), align, Role::Heading, title, pen.look.ink, w, 3) + 14.0;
    let selected = options.iter().position(|v| *v == chosen);
    let labels: Vec<_> = options.iter().copied().map(label).collect();
    let (end, picked) = tray(pen, id, y, &labels, selected);
    if let Some(i) = picked {
        set(options[i]);
    }
    let y = end + 10.0;
    y + pen.lines(pos2(x, y), align, Role::Body, why, pen.look.ink3, w, 8) + 26.0
}

pub fn draw(app: &mut App, pen: &mut Pen, at: f32) -> f32 {
    let id = Id::unique("m-files");
    let y = settings::head(app, pen, id, at, tr!("phone-set-files"));
    let current = downloads::format();
    let why = if current == FileFormat::Mp3 { tr!("phone-set-files-mp3") } else { tr!("phone-set-files-format") };
    let mut y = choice(pen, id.with("format"), y, tr!("settings-file-format"), why, &FileFormat::ALL, current, format, downloads::set_format);
    if current == FileFormat::Opus {
        y = choice(pen, id.with("only"), y, tr!("settings-no-opus"), tr!("settings-no-opus-desc"), &[false, true], downloads::opus_only(),
            |only| if only { tr!("settings-no-opus-skip") } else { tr!("settings-no-opus-aac") }, downloads::set_opus_only);
    }
    y = choice(pen, id.with("lyrics"), y, tr!("settings-file-lyrics"), tr!("phone-set-file-lyrics"),
        &FileLyrics::ALL, downloads::file_lyrics(), lyrics, downloads::set_file_lyrics);
    let per_list = downloads::per_list();
    let (y, change) = settings::toggle(pen, y, id.with("lists"), tr!("phone-set-file-list"), tr!("settings-folder-per-list-desc"), per_list);
    if change {
        downloads::set_per_list(!per_list);
    }
    if !per_list {
        return y;
    }
    let per_artist = downloads::per_artist();
    let (y, change) = settings::toggle(pen, y, id.with("artists"), tr!("phone-set-file-artist"), tr!("settings-folder-per-artist-desc"), per_artist);
    if change {
        downloads::set_per_artist(!per_artist);
    }
    y
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn download_choices_match_saved_values() {
        for f in FileFormat::ALL {
            assert_eq!(FileFormat::from_key(f.key()), f);
            assert!(!format(f).is_empty());
        }
        for l in FileLyrics::ALL {
            assert_eq!(FileLyrics::from_key(l.key()), l);
            assert!(!lyrics(l).is_empty());
        }
    }
}
