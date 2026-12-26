use super::variant::{action, countries, parts};
use crate::shared::styles;
use gpui::{App, Bounds, Pixels, Window, canvas, div, prelude::*, px};
use gpui_ui_sdk::{
    combobox::{Combobox, ComboboxOptions, create_combobox_controller},
    platform::{Align, Anchor, Side, VirtualAnchor},
};
use std::{cell::Cell, rc::Rc};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let controller = window
        .use_state(cx, |_, _| create_combobox_controller())
        .read(cx)
        .clone();
    let mut options = ComboboxOptions::default().items(countries());
    options.label = Some("Country".into());
    options.controller = Some(controller.clone());
    let setup = parts("Country", controller);
    let combo = window.use_state(cx, |_, cx| {
        let mut combo = Combobox::new(options, cx);
        combo.set_parts(setup.clone(), cx);
        combo
    });
    let placement = window
        .use_state(cx, |_, _| {
            Rc::new(Cell::new((Side::Bottom, Align::Start, false)))
        })
        .read(cx)
        .clone();
    let bounds = window
        .use_state(cx, |_, _| Rc::new(Cell::new(Bounds::<Pixels>::default())))
        .read(cx)
        .clone();
    let update = {
        let bounds = bounds.clone();
        let combo = combo.clone();
        let placement = placement.clone();
        move |side: Option<Side>,
              align: Option<Align>,
              anchor: Option<bool>,
              window: &mut Window,
              cx: &mut App| {
            let (last_side, last_align, last_anchor) = placement.get();
            let side = side.unwrap_or(last_side);
            let align = align.unwrap_or(last_align);
            let anchor = anchor.unwrap_or(last_anchor);
            placement.set((side, align, anchor));
            let mut setup = setup.clone();
            setup.content_props.side = Some(side);
            setup.content_props.align = Some(align);
            setup.content_props.side_offset = Some(px(6.));
            if anchor {
                let bounds = bounds.clone();
                setup.content_props.anchor =
                    Some(Anchor::Virtual(VirtualAnchor::Rect(Rc::new(move || {
                        bounds.get()
                    }))));
            }
            combo.update(cx, |combo, cx| {
                combo.set_parts(setup, cx);
                combo.focus(window, cx);
                combo.set_open(true, Default::default(), window, cx);
            });
        }
    };
    let box_color = styles::colors().surface_2;
    let sides = [
        ("Top", Side::Top),
        ("Right", Side::Right),
        ("Bottom", Side::Bottom),
        ("Left", Side::Left),
    ];
    let alignments = [
        ("Start", Align::Start),
        ("Center", Align::Center),
        ("End", Align::End),
    ];
    div()
        .flex()
        .flex_col()
        .gap_3()
        .child(combo)
        .child(
            div()
                .flex()
                .gap_2()
                .child("Side")
                .children(sides.into_iter().map(|(label, side)| {
                    let update = update.clone();
                    action(label).on_click(move |_, w, cx| update(Some(side), None, None, w, cx))
                })),
        )
        .child(
            div()
                .flex()
                .gap_2()
                .child("Alignment")
                .children(alignments.into_iter().map(|(label, align)| {
                    let update = update.clone();
                    action(label).on_click(move |_, w, cx| update(None, Some(align), None, w, cx))
                })),
        )
        .child(
            div()
                .flex()
                .gap_2()
                .child(action("Anchor to the box").on_click({
                    let update = update.clone();
                    move |_, w, cx| update(None, None, Some(true), w, cx)
                }))
                .child(
                    action("Anchor to the input")
                        .on_click(move |_, w, cx| update(None, None, Some(false), w, cx)),
                ),
        )
        .child(
            div()
                .relative()
                .w(px(150.))
                .p_3()
                .bg(box_color)
                .child("Anchor box")
                .child(
                    canvas(move |value, _, _| bounds.set(value), |_, _, _, _| {})
                        .absolute()
                        .size_full(),
                ),
        )
}
