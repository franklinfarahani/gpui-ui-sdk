// Adapted from UI SDK's combobox positioning example (Apache-2.0).
use super::variant::{SearchPopup, frameworks, row};
use crate::shared::styles;
use gpui::{App, Bounds, Pixels, Window, canvas, div, prelude::*, px};
use gpui_ui_sdk::{
    checkbox::{Checkbox, CheckboxIndicator},
    combobox::{Combobox, ComboboxContentProps, ComboboxOptions, ComboboxParts},
    label::Label,
    lists::{ListEntry, ListItem},
    platform::{Align, Anchor, Side, VirtualAnchor},
    select::{
        Select, SelectContent, SelectItem, SelectItemIndicator, SelectLabel, SelectTrigger,
        SelectValue,
    },
};
use std::{cell::Cell, rc::Rc};

const SIDES: [(&str, &str, Side); 4] = [
    ("top", "Top", Side::Top),
    ("right", "Right", Side::Right),
    ("bottom", "Bottom", Side::Bottom),
    ("left", "Left", Side::Left),
];
const ALIGNS: [(&str, &str, Align); 3] = [
    ("start", "Start", Align::Start),
    ("center", "Center", Align::Center),
    ("end", "End", Align::End),
];

fn picker<T: Copy + 'static, const N: usize>(
    label: &'static str,
    items: [(&'static str, &'static str, T); N],
    default: &'static str,
    update: impl Fn(T, &mut App) + 'static,
) -> Select {
    Select::new()
        .items(items.map(|(key, label, _)| ListEntry::from(ListItem::new(key, label))))
        .default_value(default)
        .on_value_change(move |value, _, _, cx| {
            if let Some((_, _, choice)) = items
                .iter()
                .find(|(key, _, _)| Some(*key) == value.as_deref())
            {
                update(*choice, cx);
            }
        })
        .child(SelectLabel::new().child(label))
        .child(
            SelectTrigger::new()
                .map(styles::trigger)
                .min_w(px(90.))
                .child(SelectValue::new().map(styles::value))
                .child(styles::trigger_icon()),
        )
        .child(
            SelectContent::new()
                .map(styles::content)
                .children(items.map(|(key, label, _)| {
                    SelectItem::new(key).map(styles::item).child(label).child(
                        SelectItemIndicator::new()
                            .map(styles::item_indicator)
                            .child(styles::check_icon()),
                    )
                })),
        )
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let bounds = window
        .use_state(cx, |_, _| Rc::new(Cell::new(Bounds::<Pixels>::default())))
        .read(cx)
        .clone();
    let placement = window
        .use_state(cx, |_, _| {
            Rc::new(Cell::new((Side::Bottom, Align::Start, false)))
        })
        .read(cx)
        .clone();
    let popup = window
        .use_state(cx, |_, _| SearchPopup::default())
        .read(cx)
        .clone();
    let setup = {
        let measure = popup.clone();
        let content = popup.clone();
        let field_placement = placement.clone();
        ComboboxParts {
            input: Rc::new(move |input| {
                let measure = measure.clone();
                let placement = field_placement.clone();
                div()
                    .w_full()
                    .on_children_prepainted(move |children, window, _| {
                        if !placement.get().2
                            && let Some(field) = children.first()
                        {
                            measure.measure_with_clearance(field, window, px(26.));
                        }
                    })
                    .child(
                        input
                            .w_full()
                            .px_3()
                            .py_2()
                            .rounded_md()
                            .border_1()
                            .border_color(styles::colors().input_edge)
                            .bg(styles::colors().surface_1)
                            .focus_visible(styles::search_focus),
                    )
            }),
            content: Rc::new(move || {
                content
                    .content()
                    .debug_selector(|| "framework-popup".into())
            }),
            content_props: ComboboxContentProps {
                side: Some(Side::Bottom),
                align: Some(Align::Start),
                side_offset: Some(px(10.)),
                align_offset: Some(px(0.)),
                collision_padding: Some(px(16.)),
                ..Default::default()
            },
            item: Rc::new(|item| {
                row(&item)
                    .child(item.label)
                    .when(item.selected, |row| row.child(styles::check_icon()))
            }),
            empty: Some(Rc::new(|_| div().p_2().child("No frameworks found."))),
            ..Default::default()
        }
    };
    let combo = window.use_state(cx, |_, cx| {
        let mut options = ComboboxOptions::default().items(frameworks());
        options.label = Some("Framework".into());
        options.placeholder = Some("Framework".into());
        let mut combo = Combobox::new(options, cx);
        combo.set_parts(setup.clone(), cx);
        combo
    });
    let update = {
        let bounds = bounds.clone();
        let combo = combo.clone();
        let placement = placement.clone();
        move |new_side: Option<Side>,
              new_align: Option<Align>,
              new_anchor: Option<bool>,
              cx: &mut App| {
            let (side, align, anchored) = placement.get();
            let side = new_side.unwrap_or(side);
            let align = new_align.unwrap_or(align);
            let anchored = new_anchor.unwrap_or(anchored);
            placement.set((side, align, anchored));
            let mut setup = setup.clone();
            setup.content_props.side = Some(side);
            setup.content_props.align = Some(align);
            setup.content_props.anchor = anchored.then(|| {
                let bounds = bounds.clone();
                Anchor::Virtual(VirtualAnchor::Rect(Rc::new(move || bounds.get())))
            });
            combo.update(cx, |combo, cx| combo.set_parts(setup, cx));
        }
    };
    let side = update.clone();
    let align = update.clone();
    let anchor = Label::new()
        .map(styles::check_label)
        .child(
            Checkbox::new()
                .aria_label("Anchor to the box")
                .map(styles::checkbox)
                .on_checked_change(move |checked, _, _, cx| {
                    let checked = *checked == true.into();
                    update(None, None, Some(checked), cx);
                })
                .child(
                    CheckboxIndicator::new()
                        .map(styles::checkbox_indicator)
                        .child(styles::check_icon()),
                ),
        )
        .child("Anchor to the box");
    styles::stack()
        .child(
            styles::row()
                .flex_wrap()
                .child(picker("Side", SIDES, "bottom", move |value, cx| {
                    side(Some(value), None, None, cx);
                }))
                .child(picker("Align", ALIGNS, "start", move |value, cx| {
                    align(None, Some(value), None, cx);
                }))
                .child(anchor),
        )
        .child(
            div()
                .relative()
                .w_full()
                .p_3()
                .rounded_lg()
                .shadow_sm()
                .bg(styles::colors().surface_1)
                .debug_selector(|| "framework-card".into())
                .child(div().w_full().child(combo))
                .child(
                    canvas(
                        move |value, window, _| {
                            bounds.set(value);
                            if placement.get().2 {
                                popup.measure_with_clearance(&value, window, px(26.));
                            }
                        },
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .inset_0()
                    .size_full(),
                ),
        )
}
