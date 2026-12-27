//! Android has no eframe accessibility adapter. egui still builds an AccessKit tree:
//! use its actual click targets, with the text painted inside them by Pen.

use super::bridge::{self, Arg};
use egui::accesskit::{Action, ActionRequest, Node, NodeId, Role, Toggled, TreeId};
use egui::{Context, Event, FullOutput, Id, Modifiers, PointerButton, RawInput, Rect, Shape, vec2};
use std::collections::HashMap;
use std::sync::{
    Mutex,
    atomic::{AtomicBool, Ordering},
};

static ACTIVE: AtomicBool = AtomicBool::new(false);
static REQUEST: Mutex<Option<(i32, i32, f32)>> = Mutex::new(None);

/// From Android's UI thread. Only the egui thread touches the app.
pub fn action(what: i32, id: i32, value: f32) {
    if what == 0 {
        ACTIVE.store(id != 0, Ordering::Relaxed);
    }
    *REQUEST.lock().unwrap() = Some((what, id, value));
    if ACTIVE.load(Ordering::Relaxed) {
        super::wake();
    }
}

#[derive(Default)]
pub(crate) struct State {
    pub toggles: [bool; 3],
    pub generation: u64,
    pub line: f32,
    pub progress: (f32, f32),
}

/// The seek line belongs to Touch and has no egui button. Check the song again at commit.
pub(crate) fn state(make: impl FnOnce(Rect) -> State) -> Option<f32> {
    if !ACTIVE.load(Ordering::Relaxed) {
        return None;
    }
    let ctx = super::CTX.get()?;
    ctx.with_plugin::<Access, _>(|a| {
        a.state = make(ctx.viewport_rect());
        let (song, to) = a.seek.take()?;
        (a.state.generation == song && a.state.progress.1 > 0.0).then(|| to.clamp(0.0, a.state.progress.1))
    })?
}

#[derive(Default)]
pub struct Access {
    on: bool,
    state: State,
    ids: HashMap<i32, Id>,
    scroll: Option<Rect>,
    seek: Option<(u64, f32)>,
    last: String,
}

// Flags shared with Access.java.
const HOLD: u8 = 1;
const SELECTED: u8 = 2;
const FIELD: u8 = 4;
const TOGGLE: u8 = 8;
const CHECKED: u8 = 16;
const SEEK: u8 = 32;
const TEXT: u8 = 64;
const CHECKBOX: u8 = 128;

impl egui::Plugin for Access {
    fn debug_name(&self) -> &'static str {
        "umbra-access"
    }

    fn input_hook(&mut self, ctx: &Context, input: &mut RawInput) {
        let active = ACTIVE.load(Ordering::Relaxed);
        if !active && !self.on {
            return;
        }
        let request = REQUEST.lock().unwrap().take();
        if active != self.on || matches!(request, Some((0, _, _))) {
            self.on = active;
            self.last.clear();
            self.ids.clear();
            self.seek = None;
            if active {
                ctx.enable_accesskit();
            } else {
                ctx.disable_accesskit();
            }
        }
        if !active {
            return;
        }
        let Some((what, key, value)) = request else { return };
        if what == 3
            && let Some(view) = self.scroll
        {
            // A single drag with no fling, through Touch::begin and its layer arbitration.
            // Start at the margin, outside any equalizer handles.
            let from = view.left_center() + vec2(1.0, 0.0);
            let to = from - vec2(0.0, view.height() * 0.66 * value.signum());
            for (pos, pressed) in [(from, true), (to, false)] {
                input.events.push(Event::PointerMoved(pos));
                input.events.push(Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE });
            }
            input.events.push(Event::PointerGone);
            return;
        }
        let Some(&id) = self.ids.get(&key) else { return };
        if what == 4 && id == Id::unique(("m-seek", self.state.generation)) && value.is_finite() {
            self.seek = Some((self.state.generation, value));
        } else if matches!(what, 1 | 2) {
            // Pen::song opens the very same menu on hold and on its dots' click.
            let target = if what == 2 { id.with("dots") } else { id };
            input.events.push(Event::AccessKitActionRequest(ActionRequest {
                action: Action::Click,
                target_tree: TreeId::ROOT,
                target_node: target.accesskit_id(),
                data: None,
            }));
        }
    }

    fn output_hook(&mut self, ctx: &Context, output: &mut FullOutput) {
        if !self.on {
            return;
        }
        let Some(tree) = &output.platform_output.accesskit_update else { return };
        let nodes: HashMap<NodeId, &Node> = tree.nodes.iter().map(|(id, n)| (*id, n)).collect();
        let mut stack = vec![egui::accesskit_root_id().accesskit_id()];
        let mut buttons = Vec::new();
        while let Some(node) = stack.pop() {
            let Some(n) = nodes.get(&node) else { continue };
            if n.is_hidden() || n.is_disabled() {
                continue;
            }
            stack.extend(n.children().iter().rev().copied());
            if !n.supports_action(Action::Click) || node.0 == 0 {
                continue;
            }
            // SAFETY: this is egui's own Id::accesskit_id, unchanged.
            let id = unsafe { Id::from_high_entropy_bits(node.0) };
            if let Some(r) = ctx.read_response(id).filter(|r| r.enabled() && r.interact_rect.is_positive()) {
                buttons.push((id, r.interact_rect));
            }
        }
        let dock = Id::unique("m-dock");
        let menu = Id::unique("m-menu");
        let field = Id::unique("m-search-field");
        let sheet = menu.with("sheet");
        let screen = ctx.viewport_rect();
        let bars = crate::platform::get().insets();
        let visible = screen.with_min_y(screen.top() + bars.top).with_max_y(screen.bottom() - bars.bottom.max(bars.keyboard));
        // The dock covers the lower part of a page or the whole of it. A sheet and a
        // confirmation each block everything underneath, even through their dimmed area.
        let index = |id| buttons.iter().position(|(i, _)| *i == id);
        let dock_index = index(dock).unwrap_or(buttons.len());
        // Questions and full sheets take every touch of the screen: only what comes after shows.
        let whole = buttons.iter().rposition(|(id, r)| *id != dock && r.expand(1.0).contains_rect(screen));
        let barrier = whole.max(index(menu.with("out")));
        let mut page = visible;
        if let Some((_, r)) = buttons.get(dock_index) {
            page.max.y = page.max.y.min(r.top());
        }
        let search = index(field.with("box")).unwrap_or(0);
        let scroll = if let Some(i) = index(sheet).filter(|i| whole.is_none_or(|w| w < *i)) {
            buttons[i].1.intersect(visible)
        } else if whole.is_some() {
            visible
        } else if page.is_positive() {
            page
        } else if index(Id::unique("m-upnext").with("play")).is_some() {
            visible
        } else {
            Rect::NOTHING
        };
        self.scroll = scroll.is_positive().then_some(scroll);
        let mut labels = Vec::new();
        for shape in &output.shapes {
            match &shape.shape {
                Shape::Rect(r) if barrier.is_some_and(|i| buttons[i].1 == r.rect) => labels.clear(),
                Shape::Text(t) if t.opacity_factor > 0.0 => {
                    let text = t.galley.text().trim();
                    let rect = Rect::from_min_size(t.pos, t.galley.size()).intersect(shape.clip_rect);
                    if rect.is_positive() && text.chars().any(|c| !('\u{e000}'..='\u{f8ff}').contains(&c)) {
                        labels.push((rect, text));
                    }
                }
                _ => {}
            }
        }
        let s = &self.state;
        let icons = s.icons();
        let mut list = Vec::new();
        self.ids.clear();
        let mut add = |id: Id, r: Rect, flags: u8, name: String| {
            let key = (id.value() & 0x7fff_ffff) as i32;
            if !r.is_positive() || name.is_empty() || self.ids.contains_key(&key) {
                return;
            }
            self.ids.insert(key, id);
            let pixels = [r.left(), r.top(), r.right(), r.bottom()].map(|v| (v * output.pixels_per_point).round() as i32);
            let (now, total) = if flags == SEEK { s.progress } else { (0.0, 0.0) };
            list.push((key, pixels, flags, now as i32, total.ceil() as i32, name.chars().take(512).collect::<String>()));
        };
        for (i, &(id, rect)) in buttons.iter().enumerate() {
            if barrier.is_some_and(|b| i <= b) || id == sheet || id == field || id == menu.with("name") {
                continue;
            }
            if id == dock {
                if s.progress.1 > 0.0 {
                    let band = rect.with_min_y(s.line - 18.0).with_max_y(s.line + 18.0);
                    add(Id::unique(("m-seek", s.generation)), band.intersect(visible), SEEK, tr!("ui-seek").into());
                }
                continue;
            }
            let mut r = rect.intersect(if i < dock_index { page } else { visible });
            if i < search {
                r.min.y = r.min.y.max(buttons[search].1.bottom());
            }
            if !r.is_positive() {
                continue;
            }
            let n = nodes[&id.accesskit_id()];
            let (mut flags, fallback) = icons.get(&id).copied().unwrap_or_default();
            let checked = n.toggled() == Some(Toggled::True);
            match n.role() {
                Role::Tab if checked => flags |= SELECTED,
                Role::Switch | Role::CheckBox => {
                    flags |= TOGGLE;
                    if checked {
                        flags |= CHECKED;
                    }
                    if n.role() == Role::CheckBox {
                        flags |= CHECKBOX;
                    }
                }
                _ => {}
            }
            let mut text = n.label().unwrap_or(fallback).to_owned();
            // A plain Pen::tap has no widget_info. Keep its painted caption, if present.
            if text.is_empty() || flags == FIELD {
                for &(area, label) in &labels {
                    if r.contains(area.center()) && text != label {
                        if !text.is_empty() {
                            text.push_str(", ");
                        }
                        text.push_str(label);
                    }
                }
            }
            if index(id.with("dots")).is_some() {
                flags |= HOLD;
            }
            add(id, r, flags, text);
        }
        if let Some(first) = barrier {
            // Keep the title and explanation of a modal, including the question being answered.
            for (r, text) in labels {
                if !buttons.iter().skip(first + 1).any(|(id, b)| *id != sheet && b.contains(r.center())) {
                    add(Id::unique(("m-prompt", text)), r.intersect(visible), TEXT, text.into());
                }
            }
        }
        list.sort_by_key(|(_, r, ..)| (r[1], r[0]));
        let Ok(next) = serde_json::to_string(&(barrier.is_some(), self.scroll.is_some(), list)) else { return };
        if self.last != next && bridge::run("controls", &[Arg::Text(&next)]) {
            self.last = next;
        }
    }
}

impl State {
    // Buttons painted solely as icons and the tappable areas surrounding TextEdits.
    fn icons(&self) -> HashMap<Id, (u8, &'static str)> {
        let (p, search, menu) = (Id::unique("m-player"), Id::unique("m-search-field"), Id::unique("m-menu"));
        let [liked, shuffled, repeat] = self.toggles;
        let toggle = |on| if on { TOGGLE | CHECKED } else { TOGGLE };
        HashMap::from([
            (Id::unique("m-gear"), (0, tr!("settings-title"))),
            (Id::unique("m-settings").with("back"), (0, tr!("nav-back"))),
            (menu.with("up"), (0, tr!("nav-back"))),
            (menu.with("name").with("box"), (FIELD, tr!("dialog-my-playlist"))),
            (search.with("box"), (FIELD, tr!("nav-search-music"))),
            (search.with("clear"), (0, tr!("settings-clear"))),
            (p.with("share"), (0, tr!("ui-share"))),
            (p.with("close"), (0, tr!("ui-close-now-playing"))),
            (p.with("like"), (toggle(liked), tr!("ui-like-song"))),
            (p.with("shuffle"), (toggle(shuffled), tr!("ui-shuffle"))),
            (p.with("repeat"), (toggle(repeat), tr!("ui-repeat"))),
            (Id::unique("m-lyrics").with("queue"), (0, tr!("ui-queue"))),
            (Id::unique("m-lyrics").with("close"), (0, tr!("ui-close"))),
            (Id::unique("m-upnext").with("close"), (0, tr!("ui-close-queue"))),
        ])
    }
}
