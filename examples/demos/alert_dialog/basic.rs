use crate::shared::dialog::{actions, backdrop, button, description, panel, title};
use gpui::{App, Context, FocusHandle, Render, Window, div, prelude::*};
use gpui_ui_sdk::dialog::*;
use std::rc::Rc;

struct DeleteProject {
    dialog: Rc<AlertDialog>,
    trigger: FocusHandle,
    content: FocusHandle,
    cancel: FocusHandle,
    delete: FocusHandle,
}

impl Render for DeleteProject {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dialog = self.dialog.clone();
        let trigger = AlertDialogTrigger::bind(
            &dialog,
            "delete".into(),
            self.trigger.clone(),
            AlertDialogTriggerProps::default(),
            window,
            cx,
            |_| button("Delete Project", false).debug_selector(|| "alert-trigger".into()),
        );
        let dim = AlertDialogBackdrop::bind(&dialog, |_| backdrop());
        let question = "Delete this project?";
        let consequence = "This permanently deletes the project, its files and its deployment history for everyone on your team.";
        let content = AlertDialogContent::bind(
            &dialog,
            self.content.clone(),
            AlertDialogContentProps {
                label: Some(question.into()),
                description: Some(consequence.into()),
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
                            .child(AlertDialogTitle::bind(
                                &dialog,
                                question.into(),
                                title(question),
                            ))
                            .child(AlertDialogDescription::bind(
                                &dialog,
                                consequence.into(),
                                description(consequence),
                            )),
                    )
                    .child(
                        actions()
                            .child(AlertDialogClose::bind(
                                &dialog,
                                "cancel".into(),
                                self.cancel.clone(),
                                AlertDialogCloseProps {
                                    label: Some("Cancel".into()),
                                    ..Default::default()
                                },
                                |_| {
                                    button("Cancel", false)
                                        .id("cancel-button")
                                        .aria_label("Cancel")
                                },
                            ))
                            .child(AlertDialogClose::bind(
                                &dialog,
                                "confirm".into(),
                                self.delete.clone(),
                                AlertDialogCloseProps {
                                    value: Some("confirm".into()),
                                    label: Some("Delete".into()),
                                    ..Default::default()
                                },
                                |_| button("Delete", true),
                            )),
                    )
            },
        );
        div().child(trigger).children(dim).children(content)
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| DeleteProject {
        dialog: Rc::new(AlertDialog::new(AlertDialogOptions::default(), window, cx)),
        trigger: cx.focus_handle().tab_stop(true),
        content: cx.focus_handle(),
        cancel: cx.focus_handle().tab_stop(true),
        delete: cx.focus_handle().tab_stop(true),
    })
}
