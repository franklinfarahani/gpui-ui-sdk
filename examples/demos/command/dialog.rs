use crate::shared::dialog::{backdrop, button, panel};
use gpui::{App, Entity, FocusHandle, Focusable, Window, div, prelude::*, px};
use gpui_ui_sdk::{command::Command, dialog::*, popups::PopupFocusTarget};
use std::rc::Rc;

struct Search {
    dialog: Rc<Dialog>,
    trigger: FocusHandle,
    content: FocusHandle,
    command: Entity<Command>,
}

#[cfg(test)]
#[gpui::test]
fn global_search_shortcut_opens_the_palette_from_the_stage(cx: &mut gpui::TestAppContext) {
    let view = crate::tests::mount("command/dialog", cx);
    let shortcut = view.update(|_, cx| {
        if gpui_ui_sdk::platform::is_apple(cx) {
            "cmd-k"
        } else {
            "ctrl-k"
        }
    });
    crate::tests::press(shortcut, view);
    assert!(!crate::tests::nodes("ListBox", view).is_empty());
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let search = window.use_state(cx, |window, cx| {
        let dialog = Rc::new(Dialog::new(DialogOptions::default(), window, cx));
        let api = dialog.api().clone();
        let command = super::variant::popup(
            "Search commands",
            "Type a command or search…",
            window,
            cx,
            move |key, window, cx| {
                crate::shared::log(format!("Ran {key}"));
                api.close(Default::default(), None, window, cx);
            },
        );
        Search {
            dialog,
            trigger: cx.focus_handle().tab_stop(true),
            content: cx.focus_handle(),
            command,
        }
    });
    let search = search.read(cx);
    let dialog = search.dialog.clone();
    let trigger_focus = search.trigger.clone();
    let content_focus = search.content.clone();
    let command = search.command.clone();
    let input_focus = command.focus_handle(cx);
    let trigger = DialogTrigger::bind(
        &dialog,
        "search".into(),
        trigger_focus,
        DialogTriggerProps {
            shortcut: Some("mod+k".into()),
            label: Some("Search…".into()),
            ..Default::default()
        },
        window,
        cx,
        |_| {
            let hint = DialogShortcut::bind(Default::default(), |state| {
                div().text_xs().ml_2().child(state.text)
            });
            button("Search…", false).child(hint)
        },
    );
    let width = (window.viewport_size().width - px(32.)).clamp(px(0.), px(448.));
    let content = DialogContent::bind(
        &dialog,
        content_focus,
        DialogContentProps {
            label: Some("Command palette".into()),
            initial_focus: PopupFocusTarget::Handle(input_focus),
            ..Default::default()
        },
        window,
        cx,
        |_, _, _| panel().p_0().w(width).child(command),
    );
    div()
        .child(trigger)
        .children(DialogBackdrop::bind(&dialog, |_| backdrop()))
        .children(content)
}
