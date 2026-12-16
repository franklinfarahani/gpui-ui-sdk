//! Controlled GPUI elements. Keep state in your view and pass a listener for each change.

use crate::controls::{CheckState, Number};
use gpui::{
    App, ClickEvent, Div, ElementId, Role, SharedString, Stateful, Toggled, Window, div,
    prelude::*, px, relative, rgb,
};

const ACCENT: u32 = 0x22684f;
const TRACK: u32 = 0xdce4df;

fn control(id: impl Into<ElementId>, label: SharedString, role: Role) -> Stateful<Div> {
    div()
        .id(id)
        .role(role)
        .aria_label(label)
        .focusable()
        .tab_stop(true)
        .flex()
        .items_center()
        .gap_2()
        .px_1()
        .py_1()
        .rounded_md()
        .cursor_pointer()
        .border_1()
        .border_color(gpui::transparent_black())
        .focus_visible(|s| s.border_color(rgb(ACCENT)))
}

/// A switch with a visible label. The listener receives the new value.
pub fn switch(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    checked: bool,
    change: impl Fn(&bool, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let label = label.into();
    control(id, label.clone(), Role::Switch)
        .aria_toggled(checked.into())
        .justify_between()
        .child(label)
        .child(
            div()
                .flex()
                .items_center()
                .w(px(36.))
                .h(px(21.))
                .rounded_full()
                .p(px(3.))
                .bg(rgb(if checked { ACCENT } else { 0x919f98 }))
                .when(checked, |d| d.justify_end())
                .child(div().size(px(15.)).rounded_full().bg(rgb(0xffffff))),
        )
        .on_click(move |_, window, cx| change(&!checked, window, cx))
}

/// A three-state checkbox. Activating a mixed checkbox checks it.
pub fn checkbox(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    state: CheckState,
    change: impl Fn(&CheckState, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let label = label.into();
    let (toggled, glyph) = match state {
        CheckState::Checked => (Toggled::True, "✓"),
        CheckState::Unchecked => (Toggled::False, ""),
        CheckState::Mixed => (Toggled::Mixed, "−"),
    };
    control(id, label.clone(), Role::CheckBox)
        .aria_toggled(toggled)
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .size(px(17.))
                .rounded_sm()
                .border_1()
                .border_color(rgb(ACCENT))
                .text_color(rgb(0xffffff))
                .when(state != CheckState::Unchecked, |d| d.bg(rgb(ACCENT)))
                .child(glyph),
        )
        .child(label)
        .on_click(move |_, window, cx| change(&state.toggled(), window, cx))
}

/// An accordion or collapsible header. Render the panel when `open` is true.
pub fn disclosure(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    open: bool,
    toggle: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let label = label.into();
    control(id, label.clone(), Role::Button)
        .aria_expanded(open)
        .justify_between()
        .child(label)
        .child(if open { "−" } else { "+" })
        .on_click(toggle)
}

/// A determinate progress bar. The accessible value uses the domain's units.
pub fn progress(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    range: Number,
    value: f64,
) -> Stateful<Div> {
    let (min, max) = range.bounds();
    let fraction = range.gauge_fraction(Some(value)).unwrap_or_default();
    div()
        .id(id)
        .role(Role::ProgressIndicator)
        .aria_label(label)
        .aria_min_numeric_value(min)
        .aria_max_numeric_value(max)
        .aria_numeric_value(value.max(min).min(max))
        .w_full()
        .h(px(6.))
        .bg(rgb(TRACK))
        .rounded_full()
        .child(
            div()
                .h_full()
                .w(relative(fraction as f32))
                .rounded_full()
                .bg(rgb(ACCENT)),
        )
}
