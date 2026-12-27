//! The phone's keyboard. Any `egui::TextEdit` with the focus opens it; what it types reaches
//! that field through a view of our own (`TextInput.java`), as NativeActivity's gets bare key
//! presses only, without suggestions, accents or most languages. What a field copies goes to
//! Android's clipboard here too: egui's own is only the app's.

use std::sync::Mutex;

use egui::{Context, Event, FullOutput, Id, ImeEvent, Key, Modifiers, OutputCommand, RawInput};

use super::bridge::{self, Arg};

static TYPED: Mutex<Vec<Event>> = Mutex::new(Vec::new());

/// What `TextInput.java` heard from the keyboard. `before` and `after`: characters.
pub fn typed(what: i32, text: String, before: usize, after: usize) {
    let mut events = TYPED.lock().unwrap();
    let mut press = |key| {
        for pressed in [true, false] {
            events.push(Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE });
        }
    };
    match what {
        0 => events.push(Event::Ime(ImeEvent::Commit(text))),
        1 => events.push(Event::Ime(ImeEvent::Preedit { text, active_range_chars: None })),
        2 => events.push(Event::Ime(ImeEvent::DeleteSurrounding { before_chars: before, after_chars: after })),
        // A key, not the above: it takes a selection with it.
        3 => press(Key::Backspace),
        4 => press(Key::Enter),
        _ => {}
    }
    drop(events);
    super::wake();
}

/// The field typed into, while there is one.
#[derive(Default)]
pub struct Typing {
    field: Option<(Id, i32)>,
}

impl egui::Plugin for Typing {
    fn debug_name(&self) -> &'static str {
        "umbra-typing"
    }

    fn input_hook(&mut self, _: &Context, input: &mut RawInput) {
        input.events.append(&mut TYPED.lock().unwrap());
    }

    fn output_hook(&mut self, ctx: &Context, output: &mut FullOutput) {
        output.platform_output.commands.retain(|command| match command {
            OutputCommand::CopyText(text) => {
                crate::platform::get().copy(text);
                false
            }
            _ => true,
        });
        let ime = output.platform_output.ime;
        let focused = ime.and_then(|_| ctx.memory(|m| m.focused()));
        let mode = match focused.and_then(|id| ctx.data(|d| d.get_temp::<bool>(id.with("phone-editor")))) {
            _ if ime.is_some_and(|ime| ime.purpose == egui::IMEPurpose::Password) => PASSWORD,
            Some(true) => MULTILINE,
            Some(false) => TITLE,
            None => 0,
        };
        let field = focused.map(|id| (id, mode));
        if field != self.field {
            self.field = field;
            bridge::run("typing", &[Arg::Int(if field.is_some() { OPEN | mode } else { CLOSE })]);
            return;
        }
        let Some(ime) = ime else { return };
        // The cursor was put elsewhere: what the keyboard was composing is no longer there.
        if ime.should_interrupt_composition {
            bridge::run("typing", &[Arg::Int(AFRESH | mode)]);
        }
        // Tapped again after the keyboard was sent away: a tap elsewhere takes the focus.
        if ctx.input(|i| i.pointer.any_click()) {
            bridge::run("typing", &[Arg::Int(SHOW | mode)]);
        }
    }
}

// As `Bridge.typing` reads them.
const CLOSE: i32 = 0;
const OPEN: i32 = 1;
const SHOW: i32 = 2;
const AFRESH: i32 = 3;
const MULTILINE: i32 = 4;
const TITLE: i32 = 8;
const PASSWORD: i32 = 16;
