//! What form controls share: their validity, what they submit, and the field
//! and form they belong to. A browser keeps these on its elements. GPUI has
//! none, so controls join their field and form as they render.

use gpui::{AnyElement, App, Bounds, IntoElement, Pixels, SharedString, Window, accesskit::Role};
use std::{
    cell::RefCell,
    rc::{Rc, Weak},
};

/// The browser's validity flags, as `ValidityState` names them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ValidityKey {
    /// A required control has no value.
    #[doc(alias = "valueMissing")]
    ValueMissing,
    /// The value isn't of the control's type, like an email address.
    #[doc(alias = "typeMismatch")]
    TypeMismatch,
    /// The value doesn't match the control's pattern.
    #[doc(alias = "patternMismatch")]
    PatternMismatch,
    /// The value is longer than its maximum length.
    #[doc(alias = "tooLong")]
    TooLong,
    /// The value is shorter than its minimum length.
    #[doc(alias = "tooShort")]
    TooShort,
    /// The value is below its minimum.
    #[doc(alias = "rangeUnderflow")]
    RangeUnderflow,
    /// The value is above its maximum.
    #[doc(alias = "rangeOverflow")]
    RangeOverflow,
    /// The value isn't a whole number of steps.
    #[doc(alias = "stepMismatch")]
    StepMismatch,
    /// The control can't read what was entered.
    #[doc(alias = "badInput")]
    BadInput,
    /// The app or a component said the value is invalid.
    #[doc(alias = "customError")]
    CustomError,
}

/// What a control's validation found.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Validity {
    pub flags: Vec<ValidityKey>,
    pub message: SharedString,
}

impl Validity {
    pub(crate) fn is_valid(&self) -> bool {
        self.flags.is_empty()
    }

    pub(crate) fn has(&self, key: ValidityKey) -> bool {
        self.flags.contains(&key)
    }

    pub(crate) fn missing(kind: Missing) -> Self {
        Self {
            flags: vec![ValidityKey::ValueMissing],
            message: kind.message().into(),
        }
    }
}

/// Which control lacks a value, for the browser's message.
#[derive(Clone, Copy)]
pub(crate) enum Missing {
    Text,
    Checkbox,
    Select,
}

impl Missing {
    // The messages Chromium shows in English.
    pub(crate) fn message(self) -> &'static str {
        match self {
            Missing::Text => "Please fill out this field.",
            Missing::Checkbox => "Please check this box if you want to proceed.",
            Missing::Select => "Please select an item in the list.",
        }
    }
}

use crate::forms::FormValue;

/// The entries a form submits, in the order of its controls.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FormData(crate::forms::FormEntries);

impl FormData {
    /// Adds an entry.
    pub(crate) fn append(&mut self, name: impl Into<SharedString>, value: impl Into<SharedString>) {
        self.0.push((name.into(), FormValue::Text(value.into())));
    }

    pub(crate) fn append_file(
        &mut self,
        name: SharedString,
        file: crate::file_input::SelectedFile,
        memory: Option<crate::file_input::InMemoryFile>,
    ) {
        self.0.push((
            name,
            memory.map_or(FormValue::File(file), FormValue::FileBytes),
        ));
    }

    /// The first value submitted under `name`.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&FormValue> {
        self.0
            .iter()
            .find(|(entry, _)| entry == name)
            .map(|(_, value)| value)
    }

    /// Every value submitted under `name`.
    #[must_use]
    pub fn get_all(&self, name: &str) -> Vec<&FormValue> {
        let entries = self.0.iter().filter(|(entry, _)| entry == name);
        entries.map(|(_, value)| value).collect()
    }

    /// The entries as name and value.
    pub fn iter(&self) -> impl Iterator<Item = (&SharedString, &FormValue)> {
        self.0.iter().map(|(name, value)| (name, value))
    }
}

/// What a control is to its form.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum ControlKind {
    /// It submits a value.
    Value,
    /// A text field. Two of them stop Enter from submitting a form without a
    /// submit button.
    Text,
    /// A button that submits the form.
    Submit,
    /// A button that resets the form.
    Reset,
    /// A button that does neither.
    Button,
}

/// Says `text` to screen readers. GPUI has no announcer, so it is a status
/// node, which is a polite live region, that never shows.
pub(crate) fn announcement(id: &'static str, text: SharedString) -> AnyElement {
    crate::platform::live_region(id, Role::Status, text).into_any_element()
}

/// A control as its form and field see it.
pub(crate) trait Control {
    fn part(&self) -> Option<Rc<crate::kernel::PartHandle>> {
        None
    }

    fn kind(&self) -> ControlKind {
        ControlKind::Value
    }

    /// Whether a field should prefer another control before attaching its label.
    fn is_field_fallback(&self) -> bool {
        false
    }

    /// Disabled controls neither validate nor submit.
    fn disabled(&self) -> bool;

    fn required(&self) -> bool {
        false
    }

    /// What its own validation finds. Read only while it validates.
    fn validity(&self) -> Validity {
        Validity::default()
    }

    /// Read-only controls don't validate.
    fn validates(&self) -> bool {
        !self.disabled()
    }

    /// Adds what it submits.
    fn before_submit(&self, _window: &mut Window, _cx: &mut App) {}

    fn entries(&self, _data: &mut FormData) {}

    fn focus(&self, window: &mut Window, cx: &mut App);

    fn is_focused(&self, window: &Window, cx: &App) -> bool;

    /// Where it is, so a press on it inside its label stays its own.
    fn bounds(&self) -> Option<Bounds<Pixels>> {
        None
    }

    /// What a press on its label does. Most controls take focus.
    fn activate(&self, window: &mut Window, cx: &mut App) {
        self.focus(window, cx)
    }

    /// What a button does when Enter submits its form.
    fn click(&self, _window: &mut Window, _cx: &mut App) {}

    fn reset(&self, _window: &mut Window, _cx: &mut App) {}
}

/// A field as its form sees it.
pub(crate) trait Owner {
    /// A submit found these controls invalid.
    fn invalid(&self, controls: &[Rc<dyn Control>], cx: &mut App);
    /// The form reset.
    fn reset(&self, cx: &mut App);
}

/// A cached subtree can skip a draw. Only reorder members that have
/// actually appeared together in the same draw.
#[derive(Debug)]
pub(crate) struct Members<T: ?Sized>(RefCell<Vec<Membership<T>>>);

#[derive(Debug)]
struct Membership<T: ?Sized> {
    member: Weak<T>,
    draw: u64,
    placement: Option<crate::parts::Placement>,
}

impl<T: ?Sized> Default for Members<T> {
    fn default() -> Self {
        Self(RefCell::default())
    }
}

impl<T: ?Sized> Members<T> {
    pub(crate) fn remove(&self, member: &Rc<T>) {
        self.0
            .borrow_mut()
            .retain(|entry| !std::ptr::addr_eq(entry.member.as_ptr(), Rc::as_ptr(member)));
    }

    pub(crate) fn join(&self, member: &Rc<T>) {
        self.join_at(member, None);
    }

    pub(crate) fn join_at(&self, member: &Rc<T>, placement: Option<crate::parts::Placement>) {
        let draw = crate::parts::current_draw();
        let mut members = self.0.borrow_mut();
        members.retain(|entry| entry.member.strong_count() > 0);
        let at = members
            .iter()
            .position(|entry| std::ptr::addr_eq(entry.member.as_ptr(), Rc::as_ptr(member)));
        if let Some(at) = at {
            members[at].draw = draw;
            members[at].placement = placement;
            // Move past earlier arrivals without displacing skipped siblings.
            let mut position = at;
            for next in at + 1..members.len() {
                if members[next].draw == draw {
                    members.swap(position, next);
                    position = next;
                }
            }
        } else {
            members.push(Membership {
                member: Rc::downgrade(member),
                draw,
                placement,
            });
        }
    }

    pub(crate) fn live(&self) -> Vec<Rc<T>> {
        self.0
            .borrow()
            .iter()
            .filter_map(|entry| entry.member.upgrade())
            .collect()
    }
}

impl Members<dyn Control> {
    pub(crate) fn finish_draw(&self, draw: u64) {
        self.finish_draw_by(draw, |control| Some(control.part()?.traversal()));
    }
}

impl<T: ?Sized> Members<T> {
    pub(crate) fn finish_draw_by(&self, draw: u64, traversal: impl Fn(&T) -> Option<(u64, usize)>) {
        let mut members = self.0.borrow_mut();
        if members.len() < 2 {
            return;
        }
        // Only compare controls visited in this traversal. A cached view
        // from a previous draw keeps its place between its siblings.
        let mut visited = Vec::new();
        let mut positions = Vec::new();
        for (index, entry) in members.iter().enumerate() {
            if entry.draw != draw {
                continue;
            }
            let position = entry
                .placement
                .as_ref()
                .map(|p| p.get())
                .or_else(|| traversal(entry.member.upgrade()?.as_ref()));
            if let Some((frame, order)) = position
                && frame == draw
            {
                positions.push(index);
                visited.push((order, entry.member.clone(), entry.placement.clone()));
            }
        }
        visited.sort_by_key(|(order, ..)| *order);
        for (index, (_, member, placement)) in positions.into_iter().zip(visited) {
            members[index].member = member;
            members[index].placement = placement;
        }
    }
}
