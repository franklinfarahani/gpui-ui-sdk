// Adapted from UI SDK's Fields in Toolbar example (Apache-2.0).
use super::{Toolbar, layout, separator};
use gpui::{App, AppContext as _, Window, prelude::*};
use gpui_ui_sdk::{
    number_input::{
        NumberInput, NumberInputControl, NumberInputDecrement, NumberInputGroup,
        NumberInputIncrement,
    },
    text::TextInput,
    toolbar::ToolbarInput,
};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let editor = window.use_state(cx, |window, cx| {
        cx.new(|cx| TextInput::new("Find…", window, cx))
    });
    layout(Toolbar::new())
        .aria_label("Text")
        .items_center()
        .child(
            NumberInput::new()
                .min(8.)
                .max(72.)
                .default_value(14.)
                .child(
                    NumberInputGroup::new()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(
                            NumberInputDecrement::new()
                                .aria_label("Decrease font size")
                                .w_6()
                                .child("−"),
                        )
                        .child(NumberInputControl::new().aria_label("Font size").w_10())
                        .child(
                            NumberInputIncrement::new()
                                .aria_label("Increase font size")
                                .w_6()
                                .child("+"),
                        ),
                ),
        )
        .child(separator())
        .child(
            ToolbarInput::new()
                .key("find")
                .aria_label("Find")
                .w_32()
                .editor(editor.read(cx).clone()),
        )
}
