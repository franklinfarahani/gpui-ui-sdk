// Adapted from UI SDK's bind-drag-scrub example (Apache-2.0).
use super::drag_pointer_examples::{self, Example, Meter};
use crate::shared::styles;
use gpui::{App, Context, Div, Stateful, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    checkbox::{Checkbox, CheckboxIndicator},
    label::Label,
};

pub(super) fn layout(handle: Stateful<Div>, value: f32, locked: bool, cx: &Context<Meter>) -> Div {
    let c = styles::colors();
    let owner = cx.weak_entity();
    let locked = Label::new()
        .map(styles::check_label)
        .child(
            Checkbox::new()
                .checked(locked)
                .aria_label("Locked")
                .map(styles::checkbox)
                .on_checked_change(move |next, _, _, cx| {
                    let _ = owner.update(cx, |this, cx| {
                        this.locked = *next == true.into();
                        cx.notify();
                    });
                })
                .child(
                    CheckboxIndicator::new()
                        .map(styles::checkbox_indicator)
                        .child(styles::check_icon()),
                ),
        )
        .child("Locked");
    styles::stack().child(locked).child(
        handle
            .w_full()
            .h(px(36.))
            .px_3()
            .rounded_md()
            .border_1()
            .border_color(c.ink)
            .bg(c.surface_1)
            .cursor_ew_resize()
            .focus_visible(styles::search_focus)
            .hover(move |s| s.bg(c.tint))
            .flex()
            .items_center()
            .justify_between()
            .gap_3()
            .child(styles::hint().child("Opacity"))
            .child(div().child(format!("{value}%"))),
    )
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    drag_pointer_examples::open(Example::Scrub, window, cx)
}
