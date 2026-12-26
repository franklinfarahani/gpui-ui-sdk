use crate::shared::styles;
use gpui::{App, Bounds, Context, FocusHandle, Pixels, Render, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    kernel::InputEvent,
    platform::{PhysicalSide, Side},
    popover::{
        Popover, PopoverArrow, PopoverContent, PopoverContentProps, PopoverDescription,
        PopoverOptions, PopoverTitle, PopoverTrigger,
    },
};
use std::{cell::Cell, rc::Rc};

struct Help {
    card: Rc<Popover>,
    trigger: FocusHandle,
    content: FocusHandle,
    controls: Rc<Cell<Bounds<Pixels>>>,
    side: Side,
}
impl Render for Help {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let bounds = self.controls.clone();
        let controls = div()
            .on_children_prepainted(move |children, _, _| {
                if let Some(rect) = children.first() {
                    bounds.set(*rect);
                }
            })
            .child(
                div().flex().gap_1().children(
                    [
                        ("Top", Side::Top),
                        ("Right", Side::Right),
                        ("Bottom", Side::Bottom),
                        ("Left", Side::Left),
                    ]
                    .map(|(name, side)| {
                        let owner = cx.weak_entity();
                        gpui_ui_sdk::button::Button::new()
                            .id(name)
                            .px_2()
                            .py_1()
                            .cursor_pointer()
                            .rounded_md()
                            .when(self.side == side, |b| b.bg(colors.surface_2))
                            .child(name)
                            .on_click(move |_, _, cx| {
                                let _ = owner.update(cx, |view, cx| {
                                    view.side = side;
                                    cx.notify();
                                });
                            })
                    }),
                ),
            );
        let trigger = PopoverTrigger::bind(
            Some(&self.card),
            "help".into(),
            self.trigger.clone(),
            None,
            Default::default(),
            window,
            cx,
            |_| {
                div()
                    .border_1()
                    .border_color(colors.line)
                    .p_2()
                    .rounded_full()
                    .child("Help")
            },
        );
        let card = self.card.clone();
        let content = PopoverContent::bind(
            &self.card,
            self.content.clone(),
            PopoverContentProps {
                side: Some(self.side),
                side_offset: Some(px(10.)),
                arrow_padding: Some(px(12.)),
                ..Default::default()
            },
            window,
            cx,
            move |_| {
                div()
                    .p_3()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .bg(colors.ink)
                    .text_color(colors.paper)
                    .rounded_md()
                    .child(PopoverArrow::bind(&card, |state| {
                        let Some(g) = state.geometry else {
                            return div().into_any_element();
                        };
                        let arrow = div()
                            .absolute()
                            .size(px(12.))
                            .text_color(colors.ink)
                            .line_height(px(12.))
                            .child("◆");
                        let at = g.arrow_offset - px(6.);
                        match g.side {
                            PhysicalSide::Top => arrow.bottom(px(-6.)).left(at),
                            PhysicalSide::Bottom => arrow.top(px(-6.)).left(at),
                            PhysicalSide::Right => arrow.left(px(-6.)).top(at),
                            PhysicalSide::Left => arrow.right(px(-6.)).top(at),
                        }
                        .into_any_element()
                    }))
                    .child(PopoverTitle::bind(
                        &card,
                        "Keyboard shortcuts",
                        div().child("Keyboard shortcuts"),
                    ))
                    .child(PopoverDescription::bind(
                        &card,
                        "Press ? anywhere to see them all.",
                        div().text_sm().child("Press ? anywhere to see them all."),
                    ))
            },
        );
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap_6()
            .child(controls)
            .child(trigger)
            .children(content)
    }
}
pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| {
        let controls = Rc::new(Cell::new(Bounds::default()));
        let bounds = controls.clone();
        let card = Popover::new(
            PopoverOptions {
                on_open_change: Some(Rc::new(move |_, d| {
                    if let Some(InputEvent::MouseDown(event)) = &d.event
                        && bounds.get().contains(&event.position)
                    {
                        d.cancel();
                    }
                })),
                ..Default::default()
            },
            window,
            cx,
        );
        Help {
            card: Rc::new(card),
            trigger: cx.focus_handle().tab_stop(true),
            content: cx.focus_handle(),
            controls,
            side: Side::Bottom,
        }
    })
}
