//! Translation can target a region. An exception covers the whole source language.

use std::sync::OnceLock;

use egui::{Align, Id, Margin, Rect, RichText, pos2, vec2};

use super::super::{App, find, lyric_prefs};
use super::listening::{self, Page};
use super::look::{self, Role};
use super::parts::{Icon, M, Pen};
use super::{haptic, settings};
use crate::i18n;
use crate::platform::Haptic;
use crate::theme::icon;

/// The language lyrics are translated into, by its name.
pub(super) fn target(app: &App) -> String {
    let code = &app.lyric_prefs.target;
    languages(false).iter().find(|l| l.code == code).map_or_else(|| code.clone(), |l| l.name.clone())
}

pub fn draw(app: &mut App, pen: &mut Pen, y: f32) -> f32 {
    let id = Id::unique("m-lyrics-languages");
    let (mut y, tapped) = settings::toggle(pen, y, id.with("roman"), tr!("settings-romanization"), tr!("settings-romanization-desc"), app.show_roman);
    if tapped {
        app.show_roman = !app.show_roman;
    }
    if app.show_roman {
        let (end, tapped) = settings::toggle(pen, y, id.with("only"), tr!("settings-roman-only"), tr!("settings-roman-only-desc"), app.roman_only);
        if tapped {
            app.roman_only = !app.roman_only;
        }
        y = end;
    }
    let (y, tapped) = settings::toggle(pen, y + 20.0, id.with("translation"), tr!("settings-translation"), tr!("settings-translation-desc"), app.show_trans);
    if tapped {
        app.show_trans = !app.show_trans;
    }
    if settings::row(pen, y, id.with("target"), tr!("settings-translate-into"), &target(app)) {
        open(app, pen, Page::TranslateInto);
    }
    let ids = &app.lyric_prefs.skip_translation;
    let names = languages(true).iter().filter(|l| ids.contains(l.code)).map(|l| l.name.as_str()).collect::<Vec<_>>().join(", ");
    let y = y + 56.0;
    if settings::row(pen, y, id.with("exceptions"), tr!("phone-play-sources-except"), if names.is_empty() { tr!("ui-none") } else { &names }) {
        open(app, pen, Page::SkipLanguages);
    }
    let y = y + 58.0;
    y + pen.lines(pos2(pen.left + M, y), Align::Min, Role::Body, tr!("settings-skip-translation-desc"), pen.look.ink3, pen.wide() - 2.0 * M, usize::MAX)
}

fn field_id(page: Page) -> Id {
    Id::unique(("m-filter-lyrics", page))
}

fn open(app: &mut App, pen: &Pen, page: Page) {
    pen.ui.data_mut(|d| d.remove::<String>(field_id(page)));
    listening::open(app, page);
}

struct Language {
    code: &'static str,
    name: String,
    folded: String,
}

impl Language {
    fn new(code: &'static str, name: String, alias: &str) -> Self {
        Self { code, folded: find::fold(&format!("{name} {alias}")), name }
    }

    fn matches(&self, query: &str) -> bool {
        self.folded.contains(query) || self.code.to_ascii_lowercase().starts_with(query)
    }
}

/// Names in the language of this run, searched by native name as well as code.
fn languages(exceptions: bool) -> &'static [Language] {
    static SOURCE: OnceLock<Vec<Language>> = OnceLock::new();
    static TARGET: OnceLock<Vec<Language>> = OnceLock::new();
    if exceptions {
        SOURCE.get_or_init(|| {
            let mut list: Vec<_> = lyric_prefs::source_languages().map(|(code, key)| {
                let name = i18n::content_language_name(key);
                let base = name.split(['(', '（']).next().unwrap_or(&name).trim();
                let native = crate::locale::language(key).map_or("", |l| l.2);
                Language::new(code, base.to_owned(), native)
            }).collect();
            list.sort_by(|a, b| a.folded.cmp(&b.folded));
            list
        })
    } else {
        TARGET.get_or_init(|| {
            i18n::LANGUAGES.iter().map(|l| {
                let key = if l.lyrics == "he" { "iw" } else { l.lyrics };
                let alias = crate::locale::language(key).map_or_else(String::new, |_| i18n::content_language_name(key));
                Language::new(l.lyrics, i18n::name(l.locale), &alias)
            }).collect()
        })
    }
}

fn filter(pen: &mut Pen, page: Page, top: f32) -> String {
    let id = field_id(page);
    let mut query = pen.ui.data(|d| d.get_temp::<String>(id)).unwrap_or_default();
    let rect = Rect::from_min_size(pos2(pen.left + M, top), vec2(pen.wide() - 2.0 * M, 52.0));
    let l = pen.look.clone();
    let focus = pen.ui.memory(|m| m.has_focus(id));
    pen.raised(rect, 24.0, if focus { 1.0 } else { 0.2 });
    pen.draw_icon(pos2(rect.left() + 24.0, rect.center().y), Icon::Glyph(icon::SEARCH), 19.0, l.ink3);
    if pen.tap(id.with("box"), rect).tapped {
        pen.ui.memory_mut(|m| m.request_focus(id));
    }
    let inner = rect.shrink2(vec2(48.0, 0.0));
    let font = look::typed(Role::Artist, l.text).font;
    let mut input = pen.ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::left_to_right(Align::Center)));
    input.set_clip_rect(inner.intersect(pen.ui.clip_rect()));
    let response = input.add(egui::TextEdit::singleline(&mut query)
        .id(id).frame(egui::Frame::NONE).margin(Margin::ZERO).font(font.clone()).text_color(l.ink)
        .hint_text(RichText::new(tr!("settings-search")).font(font).color(l.ink3)).desired_width(inner.width()));
    let clear = !query.is_empty() && pen.icon(id.with("clear"), pos2(rect.right() - 24.0, rect.center().y), Icon::Glyph(icon::X), 18.0, l.ink2);
    if clear {
        query.clear();
        response.request_focus();
    }
    if clear || response.changed() {
        pen.ui.data_mut(|d| d.insert_temp(id, query.clone()));
        pen.touch.nudge(Id::unique("m-listening").with(page), f32::MIN, 0.0);
    }
    find::fold(query.trim())
}

fn pick(app: &mut App, code: &'static str, exceptions: bool) {
    if exceptions {
        let set = &mut app.lyric_prefs.skip_translation;
        if !set.remove(code) {
            set.insert(code);
        }
    } else {
        app.lyric_prefs.target = code.to_owned();
        listening::back(app);
    }
}

pub fn picker(app: &mut App, pen: &mut Pen, y: f32, exceptions: bool) -> f32 {
    let page = if exceptions { Page::SkipLanguages } else { Page::TranslateInto };
    let id = field_id(page);
    let clip = pen.ui.clip_rect();
    let top = clip.top() + 8.0;
    let query = filter(pen, page, top);
    let view = clip.with_min_y(top + 64.0);
    pen.ui.set_clip_rect(view);
    let l = pen.look.clone();
    let mut y = y + 64.0;
    if exceptions {
        y += pen.lines(pos2(pen.left + M, y + 4.0), Align::Min, Role::Body, tr!("settings-skip-translation-desc"), l.ink3, pen.wide() - 2.0 * M, usize::MAX) + 18.0;
        if !app.lyric_prefs.skip_translation.is_empty() {
            if pen.pill(id.with("clear-all"), pen.left + M, y, tr!("ui-select-none"), false).0 {
                app.lyric_prefs.skip_translation.clear();
                haptic::play(Haptic::Confirm);
            }
            y += 58.0;
        }
    }
    let mut found = false;
    for lang in languages(exceptions).iter().filter(|l| l.matches(&query)) {
        found = true;
        let r = Rect::from_min_size(pos2(pen.left, y), vec2(pen.wide(), 56.0));
        y += r.height();
        if !r.intersects(view) {
            continue;
        }
        let chosen = if exceptions { app.lyric_prefs.skip_translation.contains(lang.code) } else { app.lyric_prefs.target == lang.code };
        let key = id.with(lang.code);
        let tap = pen.tap(key, r);
        pen.lit(r, tap.press);
        let x = r.left() + M;
        let mid = r.center().y;
        let code = pen.write(pos2(r.right() - M, mid), Align::Max, Role::Small, lang.code, l.ink3, 64.0);
        let mark = pos2(x + 11.0, mid);
        if chosen {
            pen.ui.painter().circle_filled(mark, 11.0, l.ink);
            pen.draw_icon(mark, Icon::Glyph(icon::CHECK), 14.0, l.canvas);
        } else {
            pen.ui.painter().circle_stroke(mark, 10.0, egui::Stroke::new(1.3, l.ink3));
        }
        pen.write(pos2(x + 36.0, mid), Align::Min, Role::Row, &lang.name, if chosen { l.ink } else { l.ink2 }, code.left() - x - 48.0);
        if tap.tapped {
            pick(app, lang.code, exceptions);
            haptic::play(Haptic::Step);
            pen.ui.memory_mut(|m| m.surrender_focus(id));
        }
    }
    if !found {
        pen.write(pos2(pen.left + M, y + 24.0), Align::Min, Role::Row, tr!("nav-no-results"), l.ink3, pen.wide() - 2.0 * M);
        y += 48.0;
    }
    pen.ui.set_clip_rect(clip);
    y
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn targets_keep_regions_but_exceptions_share_one_row() {
        assert!(languages(false).iter().any(|l| l.code == "pt-PT" && l.matches("pt-pt")));
        assert_eq!(languages(true).iter().filter(|l| l.code.starts_with("pt")).count(), 1);
        assert!(languages(true).iter().any(|l| l.code == "ro" && l.matches("romana")));
        assert!(languages(true).iter().any(|l| l.code == "he"));
    }

    #[test]
    fn exceptions_stay_open_for_more_and_a_target_returns_to_languages() {
        let mut app = App::for_tests();
        listening::open(&mut app, Page::Languages);
        listening::open(&mut app, Page::SkipLanguages);
        app.frame([360.0, 640.0], 0.1);
        pick(&mut app, "he", true);
        pick(&mut app, "zh", true);
        assert!(app.lyric_prefs.skips_translation(Some("iw-IL")));
        assert!(app.lyric_prefs.skips_translation(Some("zh-Hant")));
        pick(&mut app, "he", true);
        assert!(!app.lyric_prefs.skips_translation(Some("he")));
        assert!(listening::back(&mut app));
        listening::open(&mut app, Page::TranslateInto);
        app.frame([480.0, 1067.0], 0.2);
        pick(&mut app, "pt-PT", false);
        assert_eq!(app.lyric_prefs.target, "pt-PT");
        assert!(listening::back(&mut app) && !listening::active(&app));
    }
}
