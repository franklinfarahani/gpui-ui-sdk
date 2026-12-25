use super::{actions, backdrop, button, description, panel, title};
use crate::shared::styles;
use gpui::{App, Context, FocusHandle, Render, Window, div, prelude::*};
use gpui_ui_sdk::{
    dialog::*,
    field::{Field, FieldLabel},
    input::Input,
};
use std::rc::Rc;

struct Share {
    dialog: Rc<Dialog>,
    trigger: FocusHandle,
    content: FocusHandle,
    done: FocusHandle,
    close: FocusHandle,
}

impl Render for Share {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dialog = self.dialog.clone();
        let trigger = DialogTrigger::bind(
            &dialog,
            "share".into(),
            self.trigger.clone(),
            DialogTriggerProps::default(),
            window,
            cx,
            |_| button("Share", false).debug_selector(|| "dialog-trigger".into()),
        );
        let dim = DialogBackdrop::bind(&dialog, |_| backdrop());
        let content = DialogContent::bind(
            &dialog,
            self.content.clone(),
            DialogContentProps {
                label: Some("Share link".into()),
                description: Some("Anyone who has this link will be able to view this.".into()),
                ..Default::default()
            },
            window,
            cx,
            |_, _, _| {
                panel()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(DialogTitle::bind(
                                &dialog,
                                "Share link".into(),
                                title("Share link"),
                            ))
                            .child(DialogDescription::bind(
                                &dialog,
                                "Anyone who has this link will be able to view this.".into(),
                                description("Anyone who has this link will be able to view this."),
                            )),
                    )
                    .child(
                        Field::new().child(FieldLabel::new().child("Link")).child(
                            Input::new()
                                .default_value("https://example.com/project")
                                .read_only(true)
                                .rounded_md()
                                .border_1()
                                .border_color(styles::colors().line)
                                .p_2(),
                        ),
                    )
                    .child(actions().child(DialogClose::bind(
                        &dialog,
                        "done".into(),
                        self.done.clone(),
                        DialogCloseProps {
                            label: Some("Done".into()),
                            ..Default::default()
                        },
                        |_| button("Done", true),
                    )))
                    .child(DialogClose::bind(
                        &dialog,
                        "close".into(),
                        self.close.clone(),
                        DialogCloseProps {
                            label: Some("Close".into()),
                            ..Default::default()
                        },
                        |_| {
                            div()
                                .absolute()
                                .top_2()
                                .right_2()
                                .p_1()
                                .cursor_pointer()
                                .child(styles::x_icon())
                        },
                    ))
            },
        );
        div().child(trigger).children(dim).children(content)
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| Share {
        dialog: Rc::new(Dialog::new(DialogOptions::default(), window, cx)),
        trigger: cx.focus_handle().tab_stop(true),
        content: cx.focus_handle(),
        done: cx.focus_handle().tab_stop(true),
        close: cx.focus_handle().tab_stop(true),
    })
}
