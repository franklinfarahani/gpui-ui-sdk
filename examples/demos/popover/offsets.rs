use crate::shared::styles::{self, trigger_icon};
use gpui::{App, Context, FocusHandle, Render, SharedString, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    platform::Align,
    popover::{
        Popover, PopoverContent, PopoverContentProps, PopoverDescription, PopoverTitle,
        PopoverTrigger, PopoverTriggerProps,
    },
    select::{Select, SelectContent, SelectItem, SelectLabel, SelectTrigger, SelectValue},
};
use std::rc::Rc;

type OptionGroup = (&'static str, &'static [(&'static str, &'static str)]);
const CHOICES: [OptionGroup; 3] = [
    (
        "Side offset",
        &[("4", "4px"), ("8", "8px"), ("16", "16px"), ("24", "24px")],
    ),
    (
        "Align offset",
        &[("-16", "-16px"), ("0", "0px"), ("16", "16px")],
    ),
    (
        "Collision padding",
        &[("8", "8px"), ("24", "24px"), ("48", "48px")],
    ),
];

struct Preview {
    card: Rc<Popover>,
    trigger: FocusHandle,
    content: FocusHandle,
    choices: [SharedString; 3],
}

impl Render for Preview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let controls = div()
            .flex()
            .flex_wrap()
            .gap_2()
            .children(CHOICES.iter().enumerate().map(|(index, (label, items))| {
                let view = cx.weak_entity();
                Select::new()
                    .id(*label)
                    .value(self.choices[index].clone())
                    .on_value_change(move |value, _, _, cx| {
                        if let Some(value) = value {
                            let _ = view.update(cx, |this, cx| {
                                this.choices[index] = value.clone();
                                cx.notify();
                            });
                        }
                    })
                    .child(SelectLabel::new().child(*label))
                    .child(
                        SelectTrigger::new()
                            .map(styles::trigger)
                            .child(SelectValue::new().map(styles::value))
                            .child(trigger_icon()),
                    )
                    .child(
                        SelectContent::new()
                            .map(styles::content_with_list)
                            .children(items.iter().map(|(value, label)| {
                                SelectItem::new(*value)
                                    .label(*label)
                                    .map(styles::item)
                                    .child(*label)
                            })),
                    )
            }));
        let trigger = PopoverTrigger::bind(
            Some(&self.card),
            "delivery".into(),
            self.trigger.clone(),
            None,
            PopoverTriggerProps::default(),
            window,
            cx,
            |_| {
                div()
                    .px_3()
                    .py_1()
                    .rounded_md()
                    .border_1()
                    .border_color(colors.line)
                    .cursor_pointer()
                    .child("Delivery")
            },
        );
        let card = self.card.clone();
        let content = PopoverContent::bind(
            &self.card,
            self.content.clone(),
            PopoverContentProps {
                align: Some(Align::Start),
                side_offset: self.choices[0].parse::<f32>().ok().map(px),
                align_offset: self.choices[1].parse::<f32>().ok().map(px),
                collision_padding: self.choices[2].parse::<f32>().ok().map(px),
                ..Default::default()
            },
            window,
            cx,
            move |_| {
                div()
                    .w(px(260.))
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_3()
                    .rounded_md()
                    .border_1()
                    .border_color(colors.line)
                    .bg(colors.paper)
                    .shadow_lg()
                    .child(PopoverTitle::bind(
                        &card,
                        "Delivery window",
                        div().child("Delivery window"),
                    ))
                    .child(PopoverDescription::bind(
                        &card,
                        "Arrives Tuesday between 9 AM and noon.",
                        div()
                            .text_sm()
                            .text_color(colors.muted)
                            .child("Arrives Tuesday between 9 AM and noon."),
                    ))
            },
        );
        div()
            .flex()
            .flex_col()
            .gap_3()
            .items_start()
            .child(controls)
            .child(trigger)
            .children(content)
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| Preview {
        card: Rc::new(Popover::new(Default::default(), window, cx)),
        trigger: cx.focus_handle().tab_stop(true),
        content: cx.focus_handle(),
        choices: ["8", "0", "8"].map(SharedString::from),
    })
}
