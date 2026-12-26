use super::{actions, input, state};
use crate::shared::styles;
use gpui::{App, SharedString, Window, div, prelude::*};
use gpui_ui_sdk::{
    checkbox::{Checkbox, CheckboxIndicator},
    forms::CheckedState,
    dialog::DialogOptions,
    input::Textarea,
    popups::Modal,
};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let selected = window.use_state(cx, |_, _| SharedString::from("Non-modal"));
    let outside = window.use_state(cx, |_, _| false);
    let mode = match selected.read(cx).as_ref() {
        "Modal" => Modal::Full,
        "Trap focus" => Modal::TrapFocus,
        _ => Modal::None,
    };
    let outside_press = *outside.read(cx);
    let dialog = state(window, cx, Default::default());
    dialog.root.configure(
        DialogOptions {
            modal: mode,
            close_on_outside_press: Some(outside_press),
            ..Default::default()
        },
        window,
        cx,
    );
    let select =
        styles::select_control("Modal", &["Modal", "Trap focus", "Non-modal"], selected, cx);
    let control = Checkbox::new()
        .checked(outside_press)
        .on_checked_change(move |next, _, _, cx| outside.write(cx, *next == CheckedState::Checked))
        .flex()
        .items_center()
        .gap_2()
        .child(styles::checkbox_indicator(CheckboxIndicator::new()).child(styles::check_icon()))
        .child("Close on outside press");
    let trigger = dialog.trigger("Open Notes", None, window, cx);
    let content = dialog.surface(Default::default(), window, cx, |_, _, _| {
        dialog.shell("Notes", match mode {
            Modal::Full => "The rest of the page is inert and doesn't scroll.",
            Modal::TrapFocus => "Tab stays inside, and the page still scrolls and takes clicks.",
            _ => "The page stays usable. Tab leaves the notes, and Escape closes them while focus is inside.",
        }).child(input("Notes", Textarea::new().default_value("Call the printer about the proofs.")))
            .child(actions().child(dialog.close("Done", true, None)))
    });
    div()
        .flex()
        .flex_col()
        .items_start()
        .gap_2()
        .child(select)
        .child(control)
        .child(trigger)
        .children((mode == Modal::Full).then(|| dialog.backdrop()).flatten())
        .children(content)
}
