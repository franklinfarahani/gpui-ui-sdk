use crate::shared::styles;
use gpui::{App, Context, Div, FocusHandle, Render, Window, div, prelude::*, px};
use gpui_ui_sdk::popover::{
    Popover, PopoverClose, PopoverContent, PopoverContentProps, PopoverDescription, PopoverTitle,
    PopoverTrigger, PopoverTriggerProps,
};
use gpui_ui_sdk::{
    field::{Field, FieldLabel},
    input::{Input, InputController, create_input_controller},
    popups::PopupChangeOptions,
};
use std::rc::Rc;

struct Preview {
    card: Rc<Popover>,
    trigger: FocusHandle,
    content: FocusHandle,
    name: InputController,
    save: FocusHandle,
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
            PopoverTriggerProps::default(),
            window,
            cx,
            |_| button("Edit Profile"),
        );
        let card = self.card.clone();
        let name = self.name.clone();
        let save_focus = self.save.clone();
        let content = PopoverContent::bind(
            &self.card,
            self.content.clone(),
            PopoverContentProps::default(),
            window,
            cx,
            move |_| {
                let input = name.clone();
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
                        Field::new()
                            .map(styles::field)
                            .child(FieldLabel::new().map(styles::field_label).child("Name"))
                            .child(
                                Input::new()
                                    .name("name")
                                    .required(true)
                                    .controller(&name)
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
                                button("Save")
                                    .id("save-profile")
                                    .role(gpui::Role::Button)
                                    .track_focus(&save_focus)
                                    .bg(colors.ink)
                                    .text_color(colors.paper)
                                    .on_click(move |_, window, cx| {
                                        let name = input.get_value();
                                        if !name.trim().is_empty() {
                                            crate::shared::log(format!("Saved {name}"));
                                            save.close(
                                                PopupChangeOptions::default(),
                                                None,
                                                window,
                                                cx,
                                            );
                                        }
                                    }),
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
        name: create_input_controller(),
        save: cx.focus_handle().tab_stop(true),
        trigger: cx.focus_handle().tab_stop(true),
        content: cx.focus_handle(),
    })
}
