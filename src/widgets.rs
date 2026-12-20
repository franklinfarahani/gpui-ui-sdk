//! Controlled GPUI elements. Keep state in your view and pass a listener for each change.
//!
//! The free functions use [`Palette::LIGHT`]. To follow an application theme, call the
//! corresponding method on [`Palette::get(cx)`](Palette::get) while rendering.

use crate::controls::CheckState;
use gpui::{
    App, Div, ElementId, Role, SharedString, Stateful, Toggled, Window, div, prelude::*, px, rgb,
};

use crate::theme::Palette;

fn control(
    palette: Palette,
    id: impl Into<ElementId>,
    label: SharedString,
    role: Role,
) -> Stateful<Div> {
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
        .focus_visible(|s| s.border_color(rgb(palette.accent)))
}

/// A switch with a visible label. The listener receives the new value.
pub fn switch(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    checked: bool,
    change: impl Fn(&bool, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    Palette::LIGHT.switch(id, label, checked, change)
}

/// A three-state checkbox. Activating a mixed checkbox checks it.
pub fn checkbox(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    state: CheckState,
    change: impl Fn(&CheckState, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    Palette::LIGHT.checkbox(id, label, state, change)
}

impl Palette {
    /// A switch with a visible label. The listener receives the new value.
    pub fn switch(
        self,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        checked: bool,
        change: impl Fn(&bool, &mut Window, &mut App) + 'static,
    ) -> Stateful<Div> {
        let label = label.into();
        control(self, id, label.clone(), Role::Switch)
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
                    .bg(rgb(if checked { self.accent } else { self.muted }))
                    .when(checked, |d| d.justify_end())
                    .child(div().size(px(15.)).rounded_full().bg(rgb(self.on_accent))),
            )
            .on_click(move |_, window, cx| change(&!checked, window, cx))
    }

    /// A three-state checkbox. Activating a mixed checkbox checks it.
    pub fn checkbox(
        self,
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
        control(self, id, label.clone(), Role::CheckBox)
            .aria_toggled(toggled)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(17.))
                    .rounded_sm()
                    .border_1()
                    .border_color(rgb(self.accent))
                    .text_color(rgb(self.on_accent))
                    .when(state != CheckState::Unchecked, |d| d.bg(rgb(self.accent)))
                    .child(glyph),
            )
            .child(label)
            .on_click(move |_, window, cx| change(&state.toggled(), window, cx))
    }
}
