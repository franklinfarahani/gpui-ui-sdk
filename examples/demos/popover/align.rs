// Adapted from UI SDK's Popover Align and RTL examples (Apache-2.0).
use crate::shared::styles;
use gpui::{App, Context, FocusHandle, Render, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    platform::{Align, PhysicalSide},
    popover::{
        Popover, PopoverArrow, PopoverContent, PopoverContentProps, PopoverDescription,
        PopoverTitle, PopoverTrigger,
    },
};
use std::rc::Rc;

struct Alignment {
    popover: Rc<Popover>,
    trigger: FocusHandle,
    content: FocusHandle,
    label: &'static str,
    align: Align,
    rtl: bool,
}

impl Render for Alignment {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let label = self.label;
        let trigger = PopoverTrigger::bind(
            Some(&self.popover),
            label.into(),
            self.trigger.clone(),
            None,
            gpui_ui_sdk::popover::PopoverTriggerProps {
                label: Some(label.into()),
                ..Default::default()
            },
            window,
            cx,
            move |_| {
                div()
                    .border_1()
                    .border_color(colors.line)
                    .rounded_md()
                    .px_3()
                    .py_1()
                    .child(label)
            },
        );
        let popover = self.popover.clone();
        let rtl = self.rtl;
        let content = PopoverContent::bind(
            &self.popover,
            self.content.clone(),
            PopoverContentProps {
                align: Some(self.align),
                side_offset: Some(px(8.)),
                ..Default::default()
            },
            window,
            cx,
            move |_| {
                let (title, description) = if rtl {
                    ("الأبعاد", "اضبط أبعاد الطبقة.")
                } else {
                    ("Delivery window", "Arrives Tuesday between 9 AM and noon.")
                };
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .p_3()
                    .gap_2()
                    .w(px(232.))
                    .border_1()
                    .border_color(colors.line)
                    .rounded_md()
                    .bg(colors.paper)
                    .shadow_lg()
                    .when(rtl, |surface| {
                        surface
                            .text_right()
                            .child(PopoverArrow::bind(&popover, move |state| {
                                let Some(placement) = state.geometry else {
                                    return div().into_any_element();
                                };
                                let arrow = div()
                                    .absolute()
                                    .size(px(10.))
                                    .text_color(colors.paper)
                                    .line_height(px(10.))
                                    .child("◆");
                                let offset = placement.arrow_offset - px(5.);
                                match placement.side {
                                    PhysicalSide::Top => arrow.left(offset).bottom(px(-5.)),
                                    PhysicalSide::Bottom => arrow.left(offset).top(px(-5.)),
                                    PhysicalSide::Left => arrow.top(offset).right(px(-5.)),
                                    PhysicalSide::Right => arrow.top(offset).left(px(-5.)),
                                }
                                .into_any_element()
                            }))
                    })
                    .child(PopoverTitle::bind(&popover, title, div().child(title)))
                    .child(PopoverDescription::bind(
                        &popover,
                        description,
                        div().text_sm().text_color(colors.muted).child(description),
                    ))
            },
        );
        div()
            .flex()
            .when(rtl, |row| row.w_full().justify_end())
            .child(trigger)
            .children(content)
    }
}

fn alignment(
    label: &'static str,
    align: Align,
    rtl: bool,
    window: &mut Window,
    cx: &mut App,
) -> gpui::Entity<Alignment> {
    window.use_keyed_state(label, cx, |window, cx| Alignment {
        popover: Rc::new(Popover::new(Default::default(), window, cx)),
        trigger: cx.focus_handle().tab_stop(true),
        content: cx.focus_handle(),
        label,
        align,
        rtl,
    })
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    div().flex().gap_2().children(
        [
            ("Start", Align::Start),
            ("Center", Align::Center),
            ("End", Align::End),
        ]
        .map(|(label, align)| alignment(label, align, false, window, cx)),
    )
}

pub(super) fn right_to_left(window: &mut Window, cx: &mut App) -> impl IntoElement {
    // Popover’s Align values use physical positioning because GPUI has no inherited direction.
    alignment("الأبعاد", Align::End, true, window, cx)
}
