use crate::shared::styles;
use gpui::{App, Context, Entity, FocusHandle, Render, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    field::{Field, FieldLabel},
    input::{Input, InputType},
    popover::{
        Popover, PopoverClose, PopoverContent, PopoverContentProps, PopoverDescription,
        PopoverShortcut, PopoverTitle, PopoverTrigger, PopoverTriggerProps,
    },
    shortcuts::{SHORTCUTS, Shortcuts, bind_shortcuts},
};
use std::rc::Rc;

const LINK: &str = "acme.app/d/q3-roadmap";

struct Preview {
    popover: Rc<Popover>,
    trigger: FocusHandle,
    content: FocusHandle,
    shortcuts: Option<Entity<Shortcuts>>,
}

impl Render for Preview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let button = move |text: &'static str| {
            div()
                .px_3()
                .py_1()
                .border_1()
                .border_color(colors.line)
                .rounded_md()
                .cursor_pointer()
                .child(text)
        };
        let invite = self.shortcuts.is_some();
        let props = PopoverTriggerProps {
            shortcut: invite.then(|| "mod+i".into()),
            ..Default::default()
        };
        let hint = PopoverShortcut::bind(Some(&props), Default::default(), cx, |state| {
            div()
                .text_xs()
                .text_color(colors.muted)
                .child(state.text)
                .into_any_element()
        });
        let trigger = PopoverTrigger::bind(
            Some(&self.popover),
            "share".into(),
            self.trigger.clone(),
            None,
            props,
            window,
            cx,
            |_| {
                button(if invite { "Invite" } else { "Share" })
                    .flex()
                    .items_center()
                    .gap_2()
                    .children(hint)
            },
        );
        let popover = self.popover.clone();
        let content = PopoverContent::bind(
            &self.popover,
            self.content.clone(),
            PopoverContentProps::default(),
            window,
            cx,
            move |_| {
                let (title, description, label, action) = if invite {
                    (
                        "Invite people",
                        "They'll get an email with a link to join.",
                        "Email",
                        "Send Invite",
                    )
                } else {
                    (
                        "Share this document",
                        "Anyone with the link can view it.",
                        "Link",
                        "Copy Link",
                    )
                };
                let input = if invite {
                    Input::new()
                        .r#type(InputType::Email)
                        .placeholder("wren@example.com")
                } else {
                    Input::new().read_only(true).default_value(LINK)
                };
                div()
                    .flex()
                    .flex_col()
                    .w(px(260.))
                    .gap_2()
                    .p_3()
                    .rounded_md()
                    .bg(colors.paper)
                    .border_1()
                    .border_color(colors.line)
                    .shadow_lg()
                    .child(PopoverTitle::bind(&popover, title, div().child(title)))
                    .child(PopoverDescription::bind(
                        &popover,
                        description,
                        div().text_sm().text_color(colors.muted).child(description),
                    ))
                    .child(
                        Field::new()
                            .map(styles::field)
                            .child(FieldLabel::new().map(styles::field_label).child(label))
                            .child(
                                input
                                    .h(px(32.))
                                    .px_2()
                                    .border_1()
                                    .border_color(colors.line)
                                    .rounded_md(),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .gap_2()
                            .child(PopoverClose::bind(
                                &popover,
                                "cancel-share",
                                None,
                                button("Cancel"),
                            ))
                            .child(PopoverClose::bind(
                                &popover,
                                "copy-link",
                                None,
                                button(action).bg(colors.ink).text_color(colors.paper),
                            )),
                    )
            },
        );
        let root = div().child(trigger).children(content);
        if let Some(registry) = &self.shortcuts {
            // Focusable child keeps key dispatch inside the stage.
            bind_shortcuts(root, registry.clone(), |_, _| Default::default())
        } else {
            root
        }
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    preview(window, cx, false)
}

pub(super) fn preview(window: &mut Window, cx: &mut App, invite: bool) -> impl IntoElement {
    window.use_state(cx, |window, cx| Preview {
        popover: Rc::new(Popover::new(Default::default(), window, cx)),
        trigger: cx.focus_handle().tab_stop(true),
        content: cx.focus_handle(),
        shortcuts: invite.then(|| SHORTCUTS(window, cx)),
    })
}
