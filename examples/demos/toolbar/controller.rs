// Adapted from UI SDK's Toolbar controller example (Apache-2.0).
use super::{Toolbar, command, layout};
use crate::shared::styles;
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::{button::Button, input::Textarea, toolbar::create_toolbar_controller};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let state = window.use_state(cx, |_, _| create_toolbar_controller());
    let controller = state.read(cx).clone();
    let focus = controller.clone();
    let shortcut = controller.clone();
    div()
        .id("notes-formatting")
        .flex()
        .flex_col()
        .items_start()
        .gap_2()
        .on_key_down(move |event, window, cx| {
            if event.keystroke.modifiers.alt && event.keystroke.key == "f10" {
                shortcut.focus(window, cx);
                window.prevent_default();
            }
        })
        .child(
            styles::button(Button::new().id("focus-toolbar"), false)
                .child("Focus Toolbar")
                .on_click(move |_, window, cx| focus.focus(window, cx)),
        )
        .child(
            layout(Toolbar::new().controller(controller))
                .aria_label("Notes formatting")
                .children(["Bold", "Italic", "Insert link"].map(|label| command(label, label))),
        )
        .child(
            Textarea::new()
                .aria_label("Notes")
                .placeholder("Type, then press Alt+F10")
                .w(px(260.))
                .min_h(px(70.))
                .border_1()
                .border_color(styles::colors().line)
                .rounded_md()
                .p_2(),
        )
}
