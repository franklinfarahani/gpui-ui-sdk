// Adapted from UI SDK’s reactions guide (Apache-2.0).
use crate::shared::styles;
use gpui::prelude::*;
use gpui_ui_sdk::toggle::{Toggle, ToggleOptions};

demos!(reactions, reactions_state, reactions_keyboard, dark_mode);

fn reactions() -> [Toggle; 4] {
    let colors = styles::colors();
    [
        ("thumbs-up", "Thumbs up", "👍"),
        ("heart", "Heart", "❤️"),
        ("laugh", "Laugh", "😂"),
        ("celebrate", "Celebrate", "🎉"),
    ]
    .map(|(key, label, symbol)| {
        Toggle::with_options(ToggleOptions {
            value: Some(key.into()),
            ..Default::default()
        })
        .id(key)
        .aria_label(label)
        .cursor_pointer()
        .rounded_md()
        .p_2()
        .border_1()
        .border_color(colors.line)
        .text_lg()
        .child(symbol)
        .with_state(move |button, state| {
            button.when(state.pressed, |button| {
                button.bg(colors.surface_2).border_color(colors.ink)
            })
        })
    })
}

#[cfg(test)]
#[gpui::test]
fn reaction_arrows_move_focus_without_changing_the_pressed_item(cx: &mut gpui::TestAppContext) {
    let view = crate::tests::mount("guides/reactions", cx);
    crate::tests::press("tab enter right", view);
    assert_eq!(crate::tests::focused(view)["label"], "Heart");
    crate::tests::press("left", view);
    assert_eq!(crate::tests::focused(view)["label"], "Thumbs up");
    assert_eq!(crate::tests::focused(view)["toggled"], "True");
}
