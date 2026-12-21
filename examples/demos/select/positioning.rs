use crate::shared::styles::{self, check_icon, trigger_icon};
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::{
    field::{Field, FieldLabel},
    select::*,
};

const FONTS: [(&str, &str); 4] = [
    ("inter", "Inter"),
    ("geist", "Geist"),
    ("source-serif", "Source Serif"),
    ("geist-mono", "Geist Mono"),
];

use gpui::{Bounds, Pixels, canvas, div, px};
use gpui_ui_sdk::{
    checkbox::{Checkbox, CheckboxIndicator},
    label::Label,
    platform::{Align, Anchor, Side, VirtualAnchor},
};
use std::{cell::Cell, rc::Rc};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let settings = window.use_state(cx, |_, _| (Side::Bottom, Align::Start, false));
    let (side, align, anchored) = *settings.read(cx);
    let bounds = Rc::new(Cell::new(Bounds::<Pixels>::default()));
    let measure = bounds.clone();
    let anchor = Anchor::Virtual(VirtualAnchor::Rect(Rc::new(move || bounds.get())));
    let change_side = settings.clone();
    let change_align = settings.clone();
    let choices = |name: &'static str, select: Select, items: &[(&'static str, &'static str)]| {
        select
            .id(name)
            .child(SelectLabel::new().child(name))
            .child(
                SelectTrigger::new()
                    .map(styles::trigger)
                    .child(SelectValue::new().map(styles::value))
                    .child(trigger_icon()),
            )
            .child(
                SelectContent::new()
                    .map(styles::content)
                    .children(items.iter().map(|&(value, label)| {
                        SelectItem::new(value).map(styles::item).child(label).child(
                            SelectItemIndicator::new()
                                .map(styles::item_indicator)
                                .child(check_icon()),
                        )
                    })),
            )
    };
    styles::stack()
        .child(
            styles::row()
                .flex_wrap()
                .child(choices(
                    "Side",
                    Select::new().default_value("bottom").on_value_change(
                        move |value, _, _, cx| {
                            change_side.update(cx, |state, cx| {
                                state.0 = match value.as_deref() {
                                    Some("top") => Side::Top,
                                    Some("left") => Side::Left,
                                    Some("right") => Side::Right,
                                    _ => Side::Bottom,
                                };
                                cx.notify();
                            });
                        },
                    ),
                    &[
                        ("top", "Top"),
                        ("right", "Right"),
                        ("bottom", "Bottom"),
                        ("left", "Left"),
                    ],
                ))
                .child(choices(
                    "Align",
                    Select::new()
                        .default_value("start")
                        .on_value_change(move |value, _, _, cx| {
                            change_align.update(cx, |state, cx| {
                                state.1 = match value.as_deref() {
                                    Some("center") => Align::Center,
                                    Some("end") => Align::End,
                                    _ => Align::Start,
                                };
                                cx.notify();
                            });
                        }),
                    &[("start", "Start"), ("center", "Center"), ("end", "End")],
                ))
                .child(
                    Label::new()
                        .map(styles::check_label)
                        .child(
                            Checkbox::new()
                                .map(styles::checkbox)
                                .checked(anchored)
                                .on_checked_change(move |value, _, _, cx| {
                                    settings.update(cx, |state, cx| {
                                        state.2 = *value == true.into();
                                        cx.notify();
                                    })
                                })
                                .child(
                                    CheckboxIndicator::new()
                                        .map(styles::checkbox_indicator)
                                        .child(check_icon()),
                                ),
                        )
                        .child("Anchor to the box"),
                ),
        )
        .child(
            div()
                .relative()
                .p_6()
                .rounded_lg()
                .border_1()
                .border_color(styles::colors().line)
                .child(
                    canvas(move |b, _, _| measure.set(b), |_, (), _, _| {})
                        .absolute()
                        .inset_0(),
                )
                .child(
                    Field::new()
                        .map(styles::field)
                        .child(FieldLabel::new().map(styles::field_label).child("Font"))
                        .child(
                            Select::new()
                                .default_value("inter")
                                .child(
                                    SelectTrigger::new()
                                        .map(styles::trigger)
                                        .child(SelectValue::new().map(styles::value))
                                        .child(trigger_icon()),
                                )
                                .child(
                                    SelectContent::new()
                                        .side(side)
                                        .align(align)
                                        .side_offset(px(10.))
                                        .align_offset(px(0.))
                                        .collision_padding(px(16.))
                                        .when(anchored, |content| content.anchor(anchor))
                                        .child(
                                            SelectArrow::new().size_2().bg(styles::colors().paper),
                                        )
                                        .map(styles::content)
                                        .children(FONTS.map(|(value, label)| {
                                            SelectItem::new(value)
                                                .map(styles::item)
                                                .child(label)
                                                .child(
                                                    SelectItemIndicator::new()
                                                        .map(styles::item_indicator)
                                                        .child(check_icon()),
                                                )
                                        })),
                                ),
                        ),
                ),
        )
}
