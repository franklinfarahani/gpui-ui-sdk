use crate::shared::{log, styles};
use gpui::{
    App, Context, Div, Entity, FocusHandle, Focusable, Render, Window, div, prelude::*, px,
};
use gpui_ui_sdk::{
    input::editor::{Textarea, TextareaOptions},
    kernel::InputEvent,
    popover::{
        Popover, PopoverClose, PopoverContent, PopoverDescription, PopoverOpenChangeReason,
        PopoverOptions, PopoverTitle, PopoverTrigger, PopoverTriggerProps,
    },
    popups::PopupChangeOptions,
};
use std::rc::Rc;

struct Preview {
    card: Rc<Popover>,
    note: Entity<Textarea>,
    trigger: FocusHandle,
    content: FocusHandle,
    primary: FocusHandle,
    secondary: FocusHandle,
    asking: bool,
}

fn button(label: &'static str) -> Div {
    let colors = styles::colors();
    div()
        .px_3()
        .py_1()
        .rounded_md()
        .border_1()
        .border_color(colors.line)
        .bg(colors.paper)
        .cursor_pointer()
        .child(label)
}

fn finish(
    card: &Popover,
    focus: &FocusHandle,
    label: &'static str,
    message: &'static str,
) -> impl IntoElement {
    let colors = styles::colors();
    let popup = card.api().clone();
    button(label)
        .id(label)
        .role(gpui::Role::Button)
        .track_focus(focus)
        .bg(colors.ink)
        .text_color(colors.paper)
        .on_click(move |event, window, cx| {
            log(message);
            popup.close(
                PopupChangeOptions {
                    reason: Some(PopoverOpenChangeReason::ClosePress),
                    event: Some(InputEvent::Click(event.clone())),
                },
                None,
                window,
                cx,
            );
        })
}

impl Render for Preview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let has_note = !self.note.read(cx).value().is_empty();
        let owner = cx.weak_entity();
        let app = cx.to_async();
        let native_window = window.window_handle();
        self.card.configure(
            PopoverOptions {
                dismissible: Some(!has_note),
                on_dismiss_attempt: Some(Rc::new({
                    let app = app.clone();
                    let owner = owner.clone();
                    move |details| {
                        log(format!("Kept open ({:?})", details.reason));
                        let owner = owner.clone();
                        app.spawn(async move |cx| {
                            let _ = owner.update(cx, |preview, cx| {
                                preview.asking = true;
                                cx.notify();
                            });
                        })
                        .detach();
                    }
                })),
                on_open_change: Some(Rc::new(move |open, _| {
                    if !open {
                        let owner = owner.clone();
                        app.spawn(async move |cx| {
                            let _ = native_window.update(cx, |_, window, cx| {
                                let _ = owner.update(cx, |preview, cx| {
                                    preview.asking = false;
                                    preview
                                        .note
                                        .update(cx, |note, cx| note.set_value("", window, cx));
                                    cx.notify();
                                });
                            });
                        })
                        .detach();
                    }
                })),
                ..Default::default()
            },
            window,
            cx,
        );
        let trigger = PopoverTrigger::bind(
            Some(&self.card),
            "add-note".into(),
            self.trigger.clone(),
            None,
            PopoverTriggerProps::default(),
            window,
            cx,
            |_| button("Add Note"),
        );
        let card = self.card.clone();
        let note = self.note.clone();
        let owner = cx.weak_entity();
        let asking = self.asking;
        let primary = self.primary.clone();
        let secondary = self.secondary.clone();
        let content = PopoverContent::bind(
            &self.card,
            self.content.clone(),
            Default::default(),
            window,
            cx,
            move |_| {
                let field = note.clone();
                let owner = owner.clone();
                div()
                    .w(px(300.))
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_3()
                    .bg(colors.paper)
                    .border_1()
                    .border_color(colors.line)
                    .rounded_md()
                    .child(PopoverTitle::bind(
                        &card,
                        "Add a note",
                        div().child("Add a note"),
                    ))
                    .child(PopoverDescription::bind(
                        &card,
                        "Only your team can see it.",
                        div()
                            .text_sm()
                            .text_color(colors.muted)
                            .child("Only your team can see it."),
                    ))
                    .child(div().text_sm().child("Note"))
                    .child(note.clone())
                    .when(asking, |panel| {
                        panel.child(
                            div()
                                .id("discard-confirmation")
                                .role(gpui::Role::Alert)
                                .child("Discard your note?")
                                .child(
                                    div()
                                        .flex()
                                        .justify_end()
                                        .gap_2()
                                        .child(
                                            button("Keep Editing")
                                                .id("editing")
                                                .role(gpui::Role::Button)
                                                .track_focus(&secondary)
                                                .on_click(move |_, window, cx| {
                                                    field
                                                        .read(cx)
                                                        .focus_handle(cx)
                                                        .focus(window, cx);
                                                    let _ = owner.update(cx, |preview, cx| {
                                                        preview.asking = false;
                                                        cx.notify();
                                                    });
                                                }),
                                        )
                                        .child(finish(
                                            &card,
                                            &primary,
                                            "Discard",
                                            "Discarded the note",
                                        )),
                                ),
                        )
                    })
                    .when(!asking, |panel| {
                        panel.child(
                            div()
                                .flex()
                                .gap_2()
                                .justify_end()
                                .child(PopoverClose::bind(
                                    &card,
                                    "cancel-note",
                                    None,
                                    button("Cancel").track_focus(&secondary),
                                ))
                                .child(finish(
                                    &card,
                                    &primary,
                                    "Save",
                                    if has_note {
                                        "Saved the note"
                                    } else {
                                        "Nothing to save"
                                    },
                                )),
                        )
                    })
            },
        );
        div().child(trigger).children(content)
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| {
        let note = cx.new(|cx| {
            Textarea::new(
                TextareaOptions {
                    label: "Note".into(),
                    placeholder: "Call the printer about the proofs.".into(),
                    rows: 2,
                    ..Default::default()
                },
                cx,
            )
        });
        cx.observe(&note, |_, _, cx| cx.notify()).detach();
        Preview {
            note,
            card: Rc::new(Popover::new(Default::default(), window, cx)),
            trigger: cx.focus_handle().tab_stop(true),
            content: cx.focus_handle(),
            primary: cx.focus_handle().tab_stop(true),
            secondary: cx.focus_handle().tab_stop(true),
            asking: false,
        }
    })
}
