//! Umbra's own language on next start, and YouTube Music's on the next request.

use std::sync::LazyLock;

use egui::{Align, Id, Margin, Rect, RichText, pos2, vec2};

use super::super::{App, find};
use super::look::{self, Role};
use super::parts::{Icon, M, Pen};
use super::settings::{self, Sub};
use crate::theme::icon;
use crate::{i18n, locale};

pub fn draw(app: &mut App, pen: &mut Pen, at: f32) -> f32 {
    let page = app.mobile.sub;
    let id = Id::unique(("m-language", page));
    let mut y = settings::head(app, pen, id, at, title(page));
    if page != Sub::Language {
        return picker(app, pen, page, id, y);
    }

    for (part, section, why) in [
        (Sub::Interface, "Umbra", tr!("phone-set-lang-restart")),
        (Sub::MusicLanguage, "YouTube Music", tr!("phone-set-lang-titles")),
        (Sub::Country, "", tr!("phone-set-lang-country")),
    ] {
        if !section.is_empty() {
            y = pen.heading(y, id.with(section), section, None, None).0 - 8.0;
        }
        let current = code(app, part);
        let system = system_choice(part);
        let value = system.iter().chain(choices(part)).find(|c| c.code == current).map_or(current, |c| c.label.as_str());
        if settings::row(pen, y, id.with(part), title(part), value) {
            app.mobile.sub = part;
        }
        y += 56.0;
        y += pen.lines(pos2(pen.left + M, y), Align::Min, Role::Body, why, pen.look.ink3, pen.wide() - 2.0 * M, 6);
        y += if part == Sub::Interface { 26.0 } else { 18.0 };
    }
    y
}

fn title(page: Sub) -> &'static str {
    match page {
        Sub::MusicLanguage => tr!("settings-song-info-language"),
        Sub::Country => tr!("settings-song-info-country"),
        _ => tr!("settings-language"),
    }
}

fn code(app: &App, page: Sub) -> &str {
    match page {
        Sub::Interface => app.language.as_deref().unwrap_or_default(),
        Sub::MusicLanguage => app.locale.hl,
        Sub::Country => app.locale.gl,
        _ => "",
    }
}

struct Choice {
    code: &'static str,
    label: String,
    words: String,
}

impl Choice {
    fn new(code: &'static str, label: String, extra: &str) -> Self {
        Self { code, words: find::fold(&format!("{label} {code} {extra}")), label }
    }

    fn matches(&self, query: &str) -> bool {
        query.split_whitespace().all(|word| self.words.contains(word))
    }
}

fn system_choice(page: Sub) -> Option<Choice> {
    (page == Sub::Interface).then(|| {
        let system = tr!("settings-language-system", language = i18n::name(i18n::resolve(None)));
        Choice::new("", system, "")
    })
}

/// The other labels stay in the same language for this run.
fn choices(page: Sub) -> &'static [Choice] {
    static INTERFACE: LazyLock<Vec<Choice>> = LazyLock::new(|| {
        let mut list = Vec::new();
        for language in i18n::LANGUAGES {
            let key = if language.lyrics == "he" { "iw" } else { language.lyrics };
            let localized = i18n::content_language_name(key);
            list.push(Choice::new(language.locale, i18n::name(language.locale), &localized));
        }
        list
    });
    static MUSIC: LazyLock<Vec<Choice>> = LazyLock::new(|| {
        let mut list: Vec<_> = locale::LANGUAGES.iter().map(|l| Choice::new(l.0, locale::language_label(l), l.1)).collect();
        list.sort_by(|a, b| a.words.cmp(&b.words));
        list
    });
    static COUNTRIES: LazyLock<Vec<Choice>> = LazyLock::new(|| {
        let mut list: Vec<_> = locale::COUNTRIES.iter().map(|&(c, name)| Choice::new(c, i18n::country_name(c), name)).collect();
        list.sort_by(|a, b| a.words.cmp(&b.words));
        list
    });
    match page {
        Sub::Interface => &INTERFACE,
        Sub::MusicLanguage => &MUSIC,
        Sub::Country => &COUNTRIES,
        _ => &[],
    }
}

fn select(app: &mut App, page: Sub, value: &'static str) {
    if code(app, page) != value {
        if page == Sub::Interface {
            app.language = (!value.is_empty()).then(|| value.to_owned());
            if i18n::resolve(app.language.as_deref()) != i18n::current() {
                app.toast(tr!("settings-language-restart-desc"));
            }
        } else {
            if page == Sub::Country {
                app.locale.gl = value;
            } else {
                app.locale.hl = value;
            }
            app.set_locale();
        }
    }
    app.mobile.sub = Sub::Language;
}

fn picker(app: &mut App, pen: &mut Pen, page: Sub, id: Id, y: f32) -> f32 {
    let field = id.with("field");
    let mut query = match pen.ui.data(|d| d.get_temp::<(f64, String)>(id)) {
        Some((since, text)) if since == pen.since => text,
        _ => {
            pen.top_wanted = true;
            String::new()
        }
    };
    let mut y = filter(pen, y, field, &mut query, tr!("settings-search")) + 12.0;
    let words = find::fold(&query);
    pen.ui.data_mut(|d| d.insert_temp(id, (pen.since, query)));
    let system = system_choice(page);
    let list = || system.iter().chain(choices(page));
    let current = code(app, page);
    let mut picked = None;
    let start = y;
    // The current choice stays within reach even near the end of the alphabet.
    let ordered = list().filter(|c| c.code == current).chain(list().filter(|c| c.code != current));
    for choice in ordered.filter(|c| c.matches(&words)) {
        let rect = Rect::from_min_size(pos2(pen.left, y), vec2(pen.wide(), 56.0));
        y = rect.bottom();
        if !pen.sees(rect) {
            continue;
        }
        let tap = pen.tap(id.with(choice.code), rect);
        pen.lit(rect, tap.press);
        let mid = rect.center().y;
        let selected = choice.code == current;
        let ink = if selected { look::ON } else { pen.look.ink };
        pen.write(pos2(rect.left() + M, mid), Align::Min, Role::Row, &choice.label, ink, rect.width() - 2.0 * M - 38.0);
        if selected {
            pen.draw_icon(pos2(rect.right() - 32.0, mid), Icon::Glyph(icon::CHECK), 22.0, ink);
        }
        if tap.tapped {
            picked = Some(choice.code);
        }
    }
    if start == y {
        pen.write(pos2(pen.left + M, y + 28.0), Align::Min, Role::Row, tr!("nav-no-results"), pen.look.ink3, pen.wide() - 2.0 * M);
        y += 56.0;
    }
    if let Some(value) = picked {
        pen.ui.memory_mut(|m| m.surrender_focus(field));
        select(app, page, value);
    }
    y
}

/// A local settings search. The focus id belongs to the field, including its margins.
pub fn filter(pen: &mut Pen, y: f32, id: Id, query: &mut String, hint: &str) -> f32 {
    let rect = Rect::from_min_size(pos2(pen.left + M, y), vec2(pen.wide() - 2.0 * M, 52.0));
    let focused = pen.ui.memory(|m| m.has_focus(id));
    if !focused && !pen.sees(rect) {
        return rect.bottom();
    }
    let look = pen.look.clone();
    pen.raised(rect, 24.0, if focused { 1.0 } else { 0.3 });
    pen.draw_icon(pos2(rect.left() + 25.0, rect.center().y), Icon::Glyph(icon::SEARCH), 20.0, if focused { look.ink } else { look.ink3 });
    let tap = pen.tap(id.with("box"), rect);
    let inner = Rect::from_min_max(pos2(rect.left() + 50.0, y), pos2(rect.right() - 50.0, rect.bottom()));
    let font = look::typed(Role::Artist, look.text).font;
    let mut inside = pen.ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::left_to_right(Align::Center)));
    inside.shrink_clip_rect(inner);
    let response = inside.add(egui::TextEdit::singleline(query)
        .id(id)
        .frame(egui::Frame::NONE)
        .margin(Margin::ZERO)
        .font(font.clone())
        .text_color(look.ink)
        .hint_text(RichText::new(hint).font(font).color(look.ink3))
        .desired_width(inner.width()));
    // After the field: a tap beside its words counts as one elsewhere there.
    if tap.tapped {
        response.request_focus();
    }
    let clear = !query.is_empty() && pen.icon(id.with("clear"), pos2(rect.right() - 26.0, rect.center().y), Icon::Glyph(icon::X), 18.0, look.ink2);
    if clear {
        query.clear();
        pen.ui.memory_mut(|m| m.request_focus(id));
    }
    if response.changed() || clear {
        pen.top_wanted = true;
    }
    rect.bottom()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::Req;
    use crate::ui::testing::Tested;
    use egui::{Event, PointerButton};

    #[test]
    fn native_names_accents_and_region_codes_can_all_be_searched() {
        let matches = |page, term| {
            let words = find::fold(term);
            system_choice(page).iter().chain(choices(page)).filter(|c| c.matches(&words)).map(|c| c.code).collect::<Vec<_>>()
        };
        assert_eq!(matches(Sub::Interface, "francais"), ["fr-FR"]);
        assert_eq!(matches(Sub::MusicLanguage, "日本語"), ["ja"]);
        assert_eq!(matches(Sub::MusicLanguage, "en-gb"), ["en-GB"]);
        assert_eq!(matches(Sub::Country, "KING united"), ["GB"]);
        assert!(matches(Sub::Country, "zzzz").is_empty());
        assert_eq!(matches(Sub::Country, "").len(), locale::COUNTRIES.len());
        assert_eq!(matches(Sub::Interface, "").len(), i18n::LANGUAGES.len() + 1);
    }

    #[test]
    fn system_language_and_music_locale_are_independent() {
        let mut app = App::for_tests();
        app.asked();
        select(&mut app, Sub::Interface, "de-DE");
        assert_eq!(app.language.as_deref(), Some("de-DE"));
        assert_eq!(app.locale, locale::ENGLISH);
        assert!(app.asked().is_empty());
        select(&mut app, Sub::MusicLanguage, "ja");
        select(&mut app, Sub::MusicLanguage, "ja");
        select(&mut app, Sub::Country, "CA");
        select(&mut app, Sub::Interface, "");
        assert_eq!(app.locale, locale::Locale { hl: "ja", gl: "CA" });
        assert_eq!(app.language, None);
        assert_eq!(app.asked().iter().filter(|r| matches!(r, Req::Home(..))).count(), 2);
    }

    #[test]
    fn tap_search_pick_then_back() {
        for size in [[360.0, 640.0], [480.0, 1067.0]] {
            let mut app = App::for_tests();
            let mut time = 0.0;
            let mut frame = |app: &mut Tested, events| {
                time += 1.0 / 30.0;
                app.frame_with(size, time, events);
            };
            frame(&mut app, vec![]);
            (app.settings_open, app.mobile.sub) = (true, Sub::Country);
            for _ in 0..15 {
                frame(&mut app, vec![]);
            }
            for y in [100.0, 166.0] {
                let pos = pos2(110.0, crate::platform::get().insets().top + y);
                for pressed in [true, false] {
                    let button = Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() };
                    frame(&mut app, vec![Event::PointerMoved(pos), button]);
                }
                if y == 100.0 {
                    frame(&mut app, vec![Event::Text("germany".into())]);
                    frame(&mut app, vec![]);
                }
            }
            assert_eq!(app.locale.gl, "DE");
            assert_eq!(app.mobile.sub, Sub::Language);
            let ctx = app.ctx.clone();
            app.mobile.sub = Sub::MusicLanguage;
            assert!(super::super::nav::back(&mut app, &ctx));
            assert_eq!(app.mobile.sub, Sub::Language);
            assert_eq!(app.locale.hl, "en");
        }
    }
}
