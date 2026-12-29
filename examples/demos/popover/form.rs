use crate::shared::styles;
use gpui::{App, Context, Div, FocusHandle, Render, Window, div, prelude::*, px};
use gpui_ui_sdk::popover::{
    Popover, PopoverClose, PopoverContent, PopoverContentProps, PopoverDescription, PopoverTitle,
    PopoverTrigger, PopoverTriggerProps,
};
use gpui_ui_sdk::{
    button::{Button, ButtonType},
    field::{Field, FieldLabel},
    form::Form,
    input::Input,
    popups::PopupChangeOptions,
};
use std::rc::Rc;

struct Preview {
    card: Rc<Popover>,
    trigger: FocusHandle,
    content: FocusHandle,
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

impl Render for Preview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let trigger = PopoverTrigger::bind(
            Some(&self.card),
            "edit-profile".into(),
            self.trigger.clone(),
            None,
            PopoverTriggerProps {
                label: Some("Edit Profile".into()),
                ..Default::default()
            },
            window,
            cx,
            |_| button("Edit Profile"),
        );
        let card = self.card.clone();
        let content = PopoverContent::bind(
            &self.card,
            self.content.clone(),
            PopoverContentProps::default(),
            window,
            cx,
            move |_| {
                let save = card.api().clone();
                div()
                    .w(px(260.))
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_3()
                    .bg(colors.paper)
                    .border_1()
                    .border_color(colors.line)
                    .rounded_md()
                    .shadow_lg()
                    .child(PopoverTitle::bind(
                        &card,
                        "Edit profile",
                        div().child("Edit profile"),
                    ))
                    .child(PopoverDescription::bind(
                        &card,
                        "Your name shows on your posts.",
                        div()
                            .text_sm()
                            .text_color(colors.muted)
                            .child("Your name shows on your posts."),
                    ))
                    .child(
                        Form::new()
                            .id("edit-profile-form")
                            .flex()
                            .flex_col()
                            .gap_2()
                            .on_submit(move |data, window, cx| {
                                if let Some(name) = data.get("name") {
                                    crate::shared::log(format!("Saved {name}"));
                                    save.close(PopupChangeOptions::default(), None, window, cx);
                                }
                            })
                            .child(
                                Field::new()
                                    .map(styles::field)
                                    .child(FieldLabel::new().map(styles::field_label).child("Name"))
                                    .child(
                                        Input::new()
                                            .name("name")
                                            .required(true)
                                            .default_value("Hollis Grant")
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
                                        &card,
                                        "cancel-profile",
                                        None,
                                        button("Cancel"),
                                    ))
                                    .child(
                                        styles::button(
                                            Button::new()
                                                .id("save-profile")
                                                .r#type(ButtonType::Submit),
                                            true,
                                        )
                                        .child("Save"),
                                    ),
                            ),
                    )
            },
        );
        div().child(trigger).children(content)
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| Preview {
        card: Rc::new(Popover::new(Default::default(), window, cx)),
        trigger: cx.focus_handle().tab_stop(true),
        content: cx.focus_handle(),
    })
}

#[cfg(test)]
mod tests {
    use crate::tests::{focused, mount, nodes, press};
    use gpui::TestAppContext;

    #[gpui::test]
    fn edit_profile_validates_and_submits_with_enter(cx: &mut TestAppContext) {
        let view = mount("popover/form", cx);
        press("tab enter", view);
        assert_eq!(focused(view)["label"], "Name");
        press("ctrl-a backspace enter", view);
        assert!(
            nodes("Dialog", view)
                .iter()
                .any(|node| node["label"] == "Edit profile")
        );
        press("a enter", view);
        assert_eq!(focused(view)["label"], "Edit Profile");
    }
}
