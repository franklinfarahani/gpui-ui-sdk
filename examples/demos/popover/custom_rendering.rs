use crate::shared::styles;
use gpui::{App, Context, Entity, FocusHandle, Render, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    kernel::InputEvent,
    popover::{
        Popover, PopoverContent, PopoverDescription, PopoverOpenChangeReason, PopoverShortcut,
        PopoverTitle, PopoverTrigger, PopoverTriggerProps,
    },
    popups::PopupChangeOptions,
    shortcuts::{SHORTCUTS, Shortcuts, bind_shortcuts},
};
use std::rc::Rc;

struct Preview {
    card: Rc<Popover>,
    shortcuts: Entity<Shortcuts>,
    trigger: FocusHandle,
    content: FocusHandle,
    close: FocusHandle,
}

impl Render for Preview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let props = PopoverTriggerProps {
            shortcut: Some("mod+u".into()),
            ..Default::default()
        };
        let hint = PopoverShortcut::bind(Some(&props), Default::default(), cx, |hint| {
            div()
                .text_sm()
                .text_color(colors.muted)
                .child(hint.text)
                .into_any_element()
        });
        let trigger = PopoverTrigger::bind(
            Some(&self.card),
            "updates".into(),
            self.trigger.clone(),
            None,
            props,
            window,
            cx,
            move |state| {
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .py_1()
                    .rounded_md()
                    .border_1()
                    .border_color(colors.line)
                    .child(if state.open {
                        "Hide Updates"
                    } else {
                        "Show Updates"
                    })
                    .children(hint)
            },
        );
        let card = self.card.clone();
        let close = self.close.clone();
        let content = PopoverContent::bind(
            &self.card,
            self.content.clone(),
            Default::default(),
            window,
            cx,
            move |_| {
                let controller = card.api().clone();
                div()
                    .w(px(270.))
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_3()
                    .rounded_md()
                    .border_1()
                    .border_color(colors.line)
                    .bg(colors.paper)
                    .child(PopoverTitle::bind(
                        &card,
                        "Updates",
                        div().child(
                            div()
                                .id("updates-title")
                                .role(gpui::Role::Heading)
                                .aria_level(3)
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_lg()
                                .child("Updates"),
                        ),
                    ))
                    .child(PopoverDescription::bind(
                        &card,
                        "Version 2.4 adds threaded comments.",
                        div()
                            .text_sm()
                            .text_color(colors.muted)
                            .child("Version 2.4 adds threaded comments."),
                    ))
                    .child(
                        div()
                            .id("changelog-link")
                            .role(gpui::Role::Link)
                            .track_focus(&close)
                            .underline()
                            .cursor_pointer()
                            .child("Read the Changelog")
                            .on_click(move |event, window, cx| {
                                controller.close(
                                    PopupChangeOptions {
                                        reason: Some(PopoverOpenChangeReason::ClosePress),
                                        event: Some(InputEvent::Click(event.clone())),
                                    },
                                    None,
                                    window,
                                    cx,
                                );
                            }),
                    )
            },
        );
        bind_shortcuts(
            div().child(trigger).children(content),
            self.shortcuts.clone(),
            |_, _| Default::default(),
        )
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| Preview {
        card: Rc::new(Popover::new(Default::default(), window, cx)),
        shortcuts: SHORTCUTS(window, cx),
        trigger: cx.focus_handle().tab_stop(true),
        content: cx.focus_handle(),
        close: cx.focus_handle().tab_stop(true),
    })
}
