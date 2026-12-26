// Adapted from UI SDK's position options example (Apache-2.0).
use crate::shared::styles;
use gpui::{
    App, Bounds, Context, FocusHandle, Pixels, Render, Window, canvas, div, prelude::*, px,
};
use gpui_ui_sdk::{
    platform::{Align, PhysicalSide, PositionOptions, Side, VirtualAnchor, position},
    select::{Select, SelectContent, SelectItem, SelectTrigger, SelectValue},
    slider::{Slider, SliderControl, SliderThumb, SliderTrack},
};
use std::{cell::Cell, rc::Rc};

type OptionChange = dyn Fn(&str, &mut App);

const SIDES: [(&str, Side); 6] = [
    ("top", Side::Top),
    ("right", Side::Right),
    ("bottom", Side::Bottom),
    ("left", Side::Left),
    ("start", Side::Start),
    ("end", Side::End),
];
const ALIGNS: [(&str, Align); 3] = [
    ("start", Align::Start),
    ("center", Align::Center),
    ("end", Align::End),
];

struct Callout {
    focus: FocusHandle,
    open: bool,
    options: PositionOptions,
    anchor: Rc<Cell<Bounds<Pixels>>>,
}

impl Render for Callout {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let bounds = self.anchor.clone();
        let target = div()
            .relative()
            .h_20()
            .flex()
            .justify_center()
            .items_center()
            .child(
                div()
                    .id("position-options-target")
                    .debug_selector(|| "position-options-target".to_string())
                    .role(gpui::Role::Button)
                    .track_focus(&self.focus)
                    .aria_expanded(self.open)
                    .relative()
                    .border_1()
                    .border_color(colors.line)
                    .rounded_md()
                    .px_2()
                    .py_1()
                    .child(
                        canvas(move |now, _, _| bounds.set(now), |_, (), _, _| {})
                            .absolute()
                            .size_full(),
                    )
                    .child("Shortcuts")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.open = !this.open;
                        cx.notify();
                    })),
            );
        let bubble = self.open.then(|| {
            let anchor = self.anchor.clone();
            position(
                VirtualAnchor::Rect(Rc::new(move || anchor.get())),
                move |geometry, _, _| {
                    let n = geometry.arrow_offset.max(px(8.)) - px(3.);
                    let arrow = div().absolute().size(px(6.)).bg(colors.ink);
                    let arrow = match geometry.side {
                        PhysicalSide::Top => arrow.left(n).bottom(px(-5.)),
                        PhysicalSide::Bottom => arrow.left(n).top(px(-5.)),
                        PhysicalSide::Left => arrow.top(n).right(px(-5.)),
                        PhysicalSide::Right => arrow.top(n).left(px(-5.)),
                    };
                    div()
                        .id("position-options-hint")
                        .debug_selector(|| "position-options-hint".to_string())
                        .role(gpui::Role::Tooltip)
                        .aria_label("Shortcuts")
                        .relative()
                        .w_12()
                        .h_6()
                        .bg(colors.ink)
                        .rounded_md()
                        .child(arrow)
                        .into_any_element()
                },
                self.options.clone(),
                None,
            )
        });
        let side = self.options.side;
        let align = self.options.align;
        let choose_side = cx.weak_entity();
        let choose_align = cx.weak_entity();
        let select =
            |label: &'static str, choices: Vec<&'static str>, value, callback: Rc<OptionChange>| {
                styles::stack().child(label).child(
                    Select::new()
                        .default_value(value)
                        .on_value_change(move |value, _, _, cx| {
                            if let Some(value) = value {
                                callback(value.as_ref(), cx);
                            }
                        })
                        .child(
                            SelectTrigger::new()
                                .map(styles::trigger)
                                .child(SelectValue::new()),
                        )
                        .child(SelectContent::new().map(styles::content).children(
                            choices.into_iter().map(|choice| {
                                SelectItem::new(choice).map(styles::item).child(choice)
                            }),
                        )),
                )
            };
        let side_values = SIDES.map(|(key, _)| key).into();
        let align_values = ALIGNS.map(|(key, _)| key).into();
        let side_key = SIDES.iter().find(|(_, item)| *item == side).unwrap().0;
        let align_key = ALIGNS.iter().find(|(_, item)| *item == align).unwrap().0;
        styles::stack()
            .child(target)
            .children(bubble)
            .child(select(
                "Side",
                side_values,
                side_key,
                Rc::new(move |key, cx| {
                    if let Some((_, side)) = SIDES.iter().find(|(choice, _)| *choice == key) {
                        let _ = choose_side.update(cx, |this, cx| {
                            this.options.side = *side;
                            cx.notify();
                        });
                    }
                }),
            ))
            .child(select(
                "Align",
                align_values,
                align_key,
                Rc::new(move |key, cx| {
                    if let Some((_, align)) = ALIGNS.iter().find(|(choice, _)| *choice == key) {
                        let _ = choose_align.update(cx, |this, cx| {
                            this.options.align = *align;
                            cx.notify();
                        });
                    }
                }),
            ))
            .children(
                [
                    ("sideOffset", self.options.side_offset, 0.),
                    ("alignOffset", self.options.align_offset, -40.),
                    ("collisionPadding", self.options.collision_padding, 0.),
                ]
                .into_iter()
                .map(|(label, current, min)| {
                    let app = cx.to_async();
                    let view = cx.weak_entity();
                    styles::stack().child(label).child(
                        Slider::new()
                            .value(f64::from(f32::from(current)))
                            .min(min)
                            .max(40.)
                            .on_value_change(move |values, _| {
                                if let Some(value) = values.as_ref().first().copied() {
                                    let view = view.clone();
                                    app.spawn(async move |cx| {
                                        let _ = view.update(cx, |this, cx| {
                                            let value = px(value as f32);
                                            match label {
                                                "sideOffset" => this.options.side_offset = value,
                                                "alignOffset" => this.options.align_offset = value,
                                                _ => this.options.collision_padding = value,
                                            }
                                            cx.notify();
                                        });
                                    })
                                    .detach();
                                }
                            })
                            .child(
                                SliderControl::new()
                                    .w_full()
                                    .h_4()
                                    .flex()
                                    .items_center()
                                    .child(
                                        SliderTrack::new()
                                            .relative()
                                            .w_full()
                                            .h_1()
                                            .bg(colors.line)
                                            .child(
                                                SliderThumb::new()
                                                    .aria_label(label)
                                                    .size_3()
                                                    .rounded_full()
                                                    .bg(colors.ink),
                                            ),
                                    ),
                            ),
                    )
                }),
            )
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, cx| Callout {
        focus: cx.focus_handle().tab_stop(true),
        open: true,
        options: PositionOptions {
            side: Side::Top,
            align: Align::Center,
            side_offset: px(8.),
            arrow_padding: px(8.),
            ..Default::default()
        },
        anchor: Rc::default(),
    })
}
