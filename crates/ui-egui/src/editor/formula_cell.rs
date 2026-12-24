//! Family Types' formula cell: a line of text with, under it while a word is being typed, what the word may go on with
//! (`bimcraft_core::family::suggest`: the family's other parameters, then the functions). Up and Down step through the list, Tab
//! or Enter takes the line lit, a click the one clicked, and Escape closes the list alone, the dialog staying open. With no
//! list open every key does what it does in any other cell.
use super::*;
use bimcraft_core::family::suggest::{Known, Suggestions, suggest};
use egui::text::{CCursor, CCursorRange};
use egui::text_edit::TextEditState;
use egui::{Area, EventFilter, Id as UiId, Key, Modifiers, Order, Pos2, ScrollArea};

/// How many lines the list shows before it scrolls.
const LINES: f32 = 8.0;

/// What the list keeps while a cell is typed in; none of it is the draft's.
#[derive(Default)]
pub(super) struct List {
    /// The cell and the text the line lit is for: once either is another, the first line is lit again.
    of: Option<(UiId, String)>,
    lit: usize,
    /// Closed, by Escape or by a line taken, until something else is typed.
    shut: bool,
}

/// The cell itself, named `label`: `text` is parameter `own`'s formula, `known` the parameters it may name.
#[allow(clippy::too_many_arguments)]
pub(super) fn formula_cell(ui: &mut Ui, list: &mut List, id: UiId, label: &str, text: &mut String, own: &str, known: &[Known], width: f32) {
    // What the keys act on is the list as last drawn, so they are taken before the text sees them.
    let open = if ui.memory(|m| m.has_focus(id)) { list.offered(ui, id, text, own, known) } else { None };
    if let Some(found) = &open {
        let last = found.list.len() - 1;
        let pressed = |k: Key| ui.input_mut(|i| i.consume_key(Modifiers::NONE, k));
        if pressed(Key::ArrowDown) {
            list.lit = if list.lit >= last { 0 } else { list.lit + 1 };
        }
        if pressed(Key::ArrowUp) {
            list.lit = if list.lit == 0 { last } else { list.lit - 1 };
        }
        if pressed(Key::Escape) {
            list.shut = true;
        } else if pressed(Key::Tab) | pressed(Key::Enter) {
            list.take(ui, id, text, found, list.lit);
        }
    }
    // While the list is open the arrows, Tab and Escape are its own: the focus doesn't leave the cell for them.
    let own_keys = open.is_some();
    let filter = EventFilter { tab: own_keys, escape: own_keys, horizontal_arrows: true, vertical_arrows: true };
    let size = [width, ui.spacing().interact_size.y];
    let r = ui.add_sized(size, TextEdit::singleline(text).id(id).event_filter(filter));
    r.widget_info(|| WidgetInfo::labeled(WidgetType::TextEdit, true, label));
    // A click on the list takes the focus from the cell as the button goes up: that click is still the list's.
    if !r.has_focus() && !(r.lost_focus() && ui.input(|i| i.pointer.any_click())) {
        return;
    }
    if let Some(found) = list.offered(ui, id, text, own, known)
        && let Some(i) = lines(ui, id, r.rect.left_bottom(), width, &found, list.lit)
    {
        list.take(ui, id, text, &found, i);
        ui.memory_mut(|m| m.request_focus(id));
    }
}

impl List {
    /// What `text` may go on with where the caret is; none while the list is closed.
    fn offered(&mut self, ui: &Ui, id: UiId, text: &str, own: &str, known: &[Known]) -> Option<Suggestions> {
        if !self.of.as_ref().is_some_and(|(cell, was)| *cell == id && was == text) {
            // A cell come to is not typed in yet: its list waits for the first letter.
            let typed = self.of.as_ref().is_some_and(|(cell, _)| *cell == id);
            *self = List { of: Some((id, text.to_string())), lit: 0, shut: !typed };
        }
        if self.shut {
            return None;
        }
        let caret = TextEditState::load(ui.ctx(), id)?.cursor.char_range()?;
        // Part of the text selected is about to be replaced, not gone on with.
        let found = caret.is_empty().then(|| suggest(text, caret.primary.index.into(), own, known)).flatten()?;
        self.lit = self.lit.min(found.list.len() - 1);
        Some(found)
    }

    /// Line `i` put in the word's place, the caret after it (between a function's parentheses), and the list closed.
    fn take(&mut self, ui: &Ui, id: UiId, text: &mut String, found: &Suggestions, i: usize) {
        let Some((new, caret)) = found.take(text, i) else { return };
        *text = new;
        *self = List { of: Some((id, text.clone())), lit: 0, shut: true };
        if let Some(mut state) = TextEditState::load(ui.ctx(), id) {
            state.cursor.set_char_range(Some(CCursorRange::one(CCursor::new(caret))));
            state.store(ui.ctx(), id);
        }
    }
}

/// The list under the cell at `at`, over the dialog, line `lit` lit. The line clicked, if one was.
fn lines(ui: &Ui, id: UiId, at: Pos2, width: f32, found: &Suggestions, lit: usize) -> Option<usize> {
    let mut taken = None;
    let area = Area::new(id.with("list")).order(Order::Tooltip).fixed_pos(at + vec2(0.0, 2.0)).constrain(true);
    area.show(ui.ctx(), |ui| {
        egui::Frame::popup(ui.style()).show(ui, |ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing.y = 1.0;
            let line = ui.spacing().interact_size.y + 1.0;
            ScrollArea::vertical().max_height(line * LINES).show(ui, |ui| {
                for (i, s) in found.list.iter().enumerate() {
                    // A function as it is written, with what goes between its parentheses.
                    let said = s.takes.map_or_else(|| s.name.clone(), |takes| format!("{}({takes})", s.name));
                    let r = ui.add_sized([ui.available_width(), line - 1.0], egui::Button::selectable(i == lit, said).truncate());
                    if i == lit {
                        r.scroll_to_me(None);
                    }
                    if r.clicked() {
                        taken = Some(i);
                    }
                }
            });
        });
    });
    taken
}
