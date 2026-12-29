use crate::shared::styles;
use gpui::{App, Context, FocusHandle, Render, SharedString, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    field::{Field, FieldLabel},
    input::Textarea,
    popover::{
        Popover, PopoverClose, PopoverContent, PopoverDescription, PopoverOptions, PopoverTitle,
        PopoverTrigger,
    },
    popups::DialogModal,
    select::{Select, SelectContent, SelectItem, SelectLabel, SelectTrigger, SelectValue},
};
use std::rc::Rc;
const MODES: [(&str, &str); 3] = [
    ("false", "Non-modal"),
    ("trap-focus", "Trap focus"),
    ("true", "Modal"),
];
struct Preview {
    card: Rc<Popover>,
    trigger: FocusHandle,
    content: FocusHandle,
    mode: SharedString,
}
impl Render for Preview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let (modal, note) = match self.mode.as_ref() {
            "true" => (
                DialogModal::Full,
                "Tab stays inside. The page is inert and doesn't scroll.",
            ),
            "trap-focus" => (
                DialogModal::TrapFocus,
                "Tab stays inside. The page still scrolls and takes clicks.",
            ),
            _ => (DialogModal::None, "Tab can leave, and focus leaving closes it."),
        };
        self.card.configure(
            PopoverOptions {
                modal: Some(modal),
                ..Default::default()
            },
            window,
            cx,
        );
        let view = cx.weak_entity();
        let modes = Select::new()
            .value(self.mode.clone())
            .on_value_change(move |value, _, _, cx| {
                if let Some(value) = value {
                    let _ = view.update(cx, |this, cx| {
                        this.mode = value.clone();
                        cx.notify();
                    });
                }
            })
            .child(SelectLabel::new().child("Modal"))
            .child(
                SelectTrigger::new()
                    .px_3()
                    .py_1()
                    .rounded_md()
                    .bg(colors.surface_2)
                    .child(SelectValue::new())
                    .child(" ▾"),
            )
            .child(
                SelectContent::new()
                    .bg(colors.paper)
                    .rounded_md()
                    .shadow_md()
                    .children(MODES.map(|(key, label)| {
                        SelectItem::new(key)
                            .label(label)
                            .map(styles::item)
                            .child(label)
                    })),
            );
        let trigger = PopoverTrigger::bind(
            Some(&self.card),
            "comment".into(),
            self.trigger.clone(),
            None,
            Default::default(),
            window,
            cx,
            |_| {
                div()
                    .px_3()
                    .py_1()
                    .rounded_md()
                    .border_1()
                    .border_color(colors.line)
                    .child("Add Comment")
            },
        );
        let card = self.card.clone();
        let content =
            PopoverContent::bind(
                &self.card,
                self.content.clone(),
                Default::default(),
                window,
                cx,
                move |_| {
                    div()
                        .p_3()
                        .w(px(260.))
                        .flex()
                        .flex_col()
                        .gap_2()
                        .bg(colors.paper)
                        .rounded_md()
                        .shadow_lg()
                        .border_1()
                        .border_color(colors.line)
                        .child(PopoverTitle::bind(
                            &card,
                            "Add a comment",
                            div().child("Add a comment"),
                        ))
                        .child(PopoverDescription::bind(
                            &card,
                            note,
                            div().text_sm().text_color(colors.muted).child(note),
                        ))
                        .child(
                            Field::new()
                                .map(styles::field)
                                .child(FieldLabel::new().map(styles::field_label).child("Comment"))
                                .child(
                                    Textarea::new()
                                        .default_value("Looks good to me.")
                                        .h(px(64.))
                                        .border_1()
                                        .border_color(colors.line)
                                        .p_1(),
                                ),
                        )
                        .child(div().flex().gap_2().justify_end().children(
                            ["Cancel", "Comment"].map(|action| {
                                PopoverClose::bind(
                                    &card,
                                    action,
                                    None,
                                    div()
                                        .cursor_pointer()
                                        .px_2()
                                        .py_1()
                                        .rounded_md()
                                        .bg(colors.surface_2)
                                        .child(action),
                                )
                            }),
                        ))
                },
            );
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap_3()
            .child(modes)
            .child(trigger)
            .children(content)
    }
}
pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| Preview {
        card: Rc::new(Popover::new(Default::default(), window, cx)),
        trigger: cx.focus_handle().tab_stop(true),
        content: cx.focus_handle(),
        mode: "false".into(),
    })
}
