//! A select's keys and pointer presses, as a native select takes them.

use super::core::{InitialHighlight, SelectApi, SelectModal, TriggerPress, how};
use crate::{
    kernel::{ChangeReason, InputEvent, Press, is_composing},
    lists::{Step, arrow_step, typed},
    overlays::DialogPanels,
};
use gpui::{
    App, ClickEvent, KeyDownEvent, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point,
    Window,
};
use std::time::Duration;

// How long a press, or how far a drag, before releasing over an item chooses it.
const HOLD: Duration = Duration::from_millis(200);
const DRAG: f64 = 4.;

fn used(window: &mut Window, cx: &mut App) {
    window.prevent_default();
    cx.stop_propagation();
}

impl SelectApi {
    pub(super) fn on_trigger(&self, position: Point<Pixels>) -> bool {
        self.context
            .parts()
            .first("trigger")
            .and_then(|trigger| trigger.bounds())
            .is_some_and(|bounds| bounds.contains(&position))
    }

    /// Keys on the trigger. While it is closed, arrows, Home and End open the
    /// list on an item, Enter and Space open it, and typing selects.
    pub(super) fn trigger_key(&self, event: &KeyDownEvent, window: &mut Window, cx: &mut App) {
        if self.is_disabled() {
            return;
        }
        if self.is_open() {
            // With virtual focus, focus stays here and the open list takes the keys.
            if self.options().virtual_focus && !self.is_searchable() {
                self.list_key(event, window, cx);
            }
            return;
        }
        let key = event.keystroke.key.as_str();
        if key == "space" && self.is_typing(cx) && self.type_on_trigger(event, window, cx) {
            return used(window, cx);
        }
        let highlight = match key {
            "down" | "up" => InitialHighlight::Selected,
            "home" => InitialHighlight::First,
            "end" => InitialHighlight::Last,
            "enter" | "space" if !event.is_held => InitialHighlight::Selected,
            _ => {
                if self.type_on_trigger(event, window, cx) {
                    used(window, cx);
                }
                return;
            }
        };
        let event = InputEvent::Key(event.clone());
        self.show(
            highlight,
            how(ChangeReason::TriggerPress, Some(event)),
            window,
            cx,
        );
        used(window, cx);
    }

    fn is_typing(&self, cx: &App) -> bool {
        self.typeahead.borrow().active(self.now(cx))
    }

    fn type_to(&self, event: &KeyDownEvent, from: Option<&str>, cx: &App) -> Option<usize> {
        let modifiers = event.keystroke.modifiers;
        if modifiers.control || modifiers.platform || modifiers.alt {
            return None;
        }
        let key = crate::printable_key(&event.keystroke)?;
        let now = self.now(cx);
        typed(
            &mut self.typeahead.borrow_mut(),
            &self.rows(),
            from,
            key,
            now,
        )
    }

    // Typing on the closed trigger selects the next item that starts with the
    // text, like a native select.
    fn type_on_trigger(&self, event: &KeyDownEvent, window: &mut Window, cx: &mut App) -> bool {
        if self.options().multiple || self.is_locked() {
            return false;
        }
        let value = self.value();
        let from = value.first().map(|value| self.to_key(value));
        let Some(found) = self.type_to(event, from.as_deref(), cx) else {
            return false;
        };
        let value = self.rows()[found].value.clone();
        let event = InputEvent::Key(event.clone());
        self.request_value(
            vec![value],
            how(ChangeReason::ListNavigation, Some(event)),
            window,
            cx,
        );
        true
    }

    /// Keys in the open list, from an item, the list, the trigger with virtual
    /// focus, or the search field, which keeps Home, End and text for itself.
    pub(super) fn list_key(&self, event: &KeyDownEvent, window: &mut Window, cx: &mut App) {
        // Keys that pick an input method's candidate aren't for the list.
        let composing = self
            .field
            .borrow()
            .as_ref()
            .is_some_and(|field| is_composing(field.input.read(cx)));
        if !self.is_open() || composing {
            return;
        }
        let key = event.keystroke.key.as_str();
        let modifiers = event.keystroke.modifiers;
        let input = InputEvent::Key(event.clone());
        let field = self.is_searchable();
        if modifiers.alt && key == "down" {
            return used(window, cx);
        }
        let highlighted = self.state().highlighted;
        if modifiers.alt && key == "up" {
            let how = how(ChangeReason::ItemPress, Some(input));
            match highlighted.filter(|_| !self.options().multiple) {
                Some(key) => self.choose(&key, how, window, cx),
                None => {
                    self.hide(how, true, window, cx);
                }
            }
            return used(window, cx);
        }
        let step = match key {
            "pageup" => Some(Step::First),
            "pagedown" => Some(Step::Last),
            "home" if !field => Some(Step::First),
            "end" if !field => Some(Step::Last),
            _ => arrow_step(key, modifiers, crate::platform::is_apple(cx)),
        };
        if let Some(step) = step {
            self.move_highlight(step, input, window, cx);
            return used(window, cx);
        }
        match key {
            "tab" => self.tab(event, window, cx),
            "escape"
                if self
                    .layer
                    .borrow()
                    .as_ref()
                    .is_none_or(|layer| layer.topmost(cx)) =>
            {
                self.hide(how(ChangeReason::EscapeKey, Some(input)), true, window, cx);
                used(window, cx);
            }
            "space" if field => {}
            // Space continues a search while it still matches.
            "space" if self.is_typing(cx) && self.type_in_list(event, window, cx) => {
                used(window, cx)
            }
            "enter" | "space" => {
                self.typeahead.borrow_mut().reset();
                if !event.is_held
                    && let Some(key) = highlighted
                {
                    self.choose(&key, how(ChangeReason::ItemPress, Some(input)), window, cx);
                }
                used(window, cx);
            }
            _ if field => {}
            _ => {
                if self.type_in_list(event, window, cx) {
                    used(window, cx);
                }
            }
        }
    }

    fn type_in_list(&self, event: &KeyDownEvent, window: &mut Window, cx: &mut App) -> bool {
        let highlighted = self.state().highlighted;
        let Some(found) = self.type_to(event, highlighted.as_deref(), cx) else {
            return false;
        };
        let row = self.rows()[found].clone();
        self.highlight(&row, Some(InputEvent::Key(event.clone())), window, cx);
        true
    }

    // Tab closes the list, and focus moves on from the trigger, like from a
    // native select. GPUI leaves Tab to the app, so this moves focus itself.
    fn tab(&self, event: &KeyDownEvent, window: &mut Window, cx: &mut App) {
        let content = self.focus_of("content", "", cx);
        // Tab owns this focus-out request. The watcher is reattached by the
        // open content on the next frame if its owner retains that content.
        self.focus_out.take();
        self.focus(window, cx);
        let input = InputEvent::Key(event.clone());
        self.hide(how(ChangeReason::FocusOut, Some(input)), false, window, cx);
        DialogPanels::tab_from_trigger(&content, event, window, cx);
        if self.is_open() {
            self.context.notify(cx);
        }
    }

    /// Opens on press, like a native select.
    pub(super) fn trigger_down(&self, event: &MouseDownEvent, window: &mut Window, cx: &mut App) {
        if self.is_disabled() {
            return;
        }
        // GPUI focuses what is pressed unless the press is claimed.
        window.prevent_default();
        let input = InputEvent::MouseDown(event.clone());
        let mut how = how(ChangeReason::TriggerPress, Some(input));
        // GPUI delivers a completed tap as a mouse down/up pair.
        if window.last_input_was_touch() {
            how.source = crate::kernel::ChangeSource::Touch;
        }
        if self.is_open() {
            self.hide(how, true, window, cx);
            return;
        }
        self.press.set(Some(TriggerPress {
            at: self.now(cx),
            position: event.position,
        }));
        self.focus(window, cx);
        self.show(InitialHighlight::Selected, how, window, cx);
    }

    /// A tap or an assistive technology's press. The mouse and keys have
    /// already opened or closed the list when their click arrives.
    pub(super) fn trigger_press(&self, press: Press<'_>, window: &mut Window, cx: &mut App) {
        let heard = matches!(
            press.event,
            Some(ClickEvent::Mouse(_) | ClickEvent::Keyboard(_))
        );
        if self.is_disabled() || heard {
            return;
        }
        let event = press.event.cloned().map(InputEvent::Click);
        let mut how = how(ChangeReason::TriggerPress, event);
        how.source = press.source;
        if self.is_open() {
            self.hide(how, true, window, cx);
        } else {
            self.focus(window, cx);
            self.show(InitialHighlight::Selected, how, window, cx);
        }
    }

    /// Releasing over an item after dragging or holding from the trigger
    /// chooses it. A quick click never does, even when the list covers the trigger.
    pub(super) fn release_over(
        &self,
        key: &str,
        event: &MouseUpEvent,
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some(press) = self.press.take() else {
            return;
        };
        let held = self.now(cx).saturating_sub(press.at) >= HOLD;
        let moved = (event.position - press.position).magnitude() > DRAG;
        if (held || moved) && !self.on_trigger(event.position) {
            let input = InputEvent::MouseUp(event.clone());
            self.choose(key, how(ChangeReason::ItemPress, Some(input)), window, cx);
        }
    }

    pub(super) fn item_press(
        &self,
        key: &str,
        press: Press<'_>,
        window: &mut Window,
        cx: &mut App,
    ) {
        // Enter and Space chose the item when they went down.
        if matches!(press.event, Some(ClickEvent::Keyboard(_))) {
            return;
        }
        let event = press.event.cloned().map(InputEvent::Click);
        let mut how = how(ChangeReason::ItemPress, event);
        how.source = press.source;
        self.choose(key, how, window, cx);
    }

    /// The pointer highlights what it moves onto. A list that scrolls under a
    /// still pointer keeps its highlight.
    pub(super) fn hover(
        &self,
        key: &str,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut App,
    ) {
        let moved = self.pointer.replace(Some(event.position)) != Some(event.position);
        let highlighted = self.state().highlighted;
        if !self.is_open()
            || highlighted.as_deref() == Some(key)
            || (!moved && highlighted.is_some())
        {
            return;
        }
        let rows = self.rows();
        if let Some(row) = rows.iter().find(|row| row.key == key && !row.disabled) {
            let event = InputEvent::MouseMove(event.clone());
            self.highlight(row, Some(event), window, cx);
        }
    }

    /// A press outside the list closes it. Unless `modal` is off, that is all it does.
    pub(super) fn outside_down(&self, event: &MouseDownEvent, window: &mut Window, cx: &mut App) {
        if !self.is_open()
            || self.on_trigger(event.position)
            || self
                .layer
                .borrow()
                .as_ref()
                .is_some_and(|layer| layer.covered(event.position, cx))
        {
            return;
        }
        let modal = self.options().modal != SelectModal::Off;
        let input = InputEvent::MouseDown(event.clone());
        let how = how(ChangeReason::OutsidePress, Some(input));
        self.hide(how, modal, window, cx);
        if modal {
            used(window, cx);
        }
    }
}
