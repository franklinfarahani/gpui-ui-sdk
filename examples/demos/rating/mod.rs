use crate::shared::{Example, log, styles};
use gpui::{AnyElement, App, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    button::{Button, ButtonType},
    field::{Field, FieldLabel},
    form::Form,
    rating::{Rating, RatingItem, RatingRadio, create_rating_controller, rating_item_values},
};
use std::{cell::Cell, rc::Rc};

const EXAMPLES: &[(&str, Example)] = &[
    ("basic", |_, _| {
        stars(Rating::new().aria_label("Rating").default_value(3.), 1.).into_any_element()
    }),
    ("controlled", controlled),
    ("deselectable", |_, _| {
        stars(
            Rating::new()
                .aria_label("Rating")
                .default_value(4.)
                .deselectable(true),
            1.,
        )
        .into_any_element()
    }),
    ("disabled", |_, _| {
        stars(
            Rating::new()
                .aria_label("Rating")
                .default_value(2.)
                .disabled(true),
            1.,
        )
        .into_any_element()
    }),
    ("form", review),
    ("half-stars", |_, _| {
        stars(Rating::new().aria_label("Rating").default_value(3.5), 0.5).into_any_element()
    }),
    ("read-only", |_, _| {
        stars(
            Rating::new()
                .value(Some(4.2))
                .read_only(true)
                .get_value_label(|value, maximum| format!("Rated {value} out of {maximum}").into()),
            1.,
        )
        .into_any_element()
    }),
];

pub(crate) fn names() -> Vec<String> {
    EXAMPLES.iter().map(|(name, _)| (*name).into()).collect()
}

pub(crate) fn example(name: &str) -> Option<Example> {
    EXAMPLES
        .iter()
        .find(|(id, _)| *id == name)
        .map(|(_, example)| *example)
}

fn stars(root: Rating, step: f64) -> Rating {
    let colors = styles::colors();
    root.step(step)
        .flex()
        .gap(px(4.))
        .children((1..=5).map(move |index| {
            RatingItem::new(index)
                .relative()
                .size(px(30.))
                .with_state(move |part, state| {
                    part.text_size(px(24.))
                        .text_color(colors.line)
                        .when(state.disabled, |part| part.opacity(0.55))
                        .child("★")
                        .child(
                            div()
                                .absolute()
                                .top_0()
                                .left_0()
                                .h_full()
                                .w(px(30. * state.fill as f32))
                                .overflow_hidden()
                                .text_color(colors.ink)
                                .child(div().w(px(30.)).child("★")),
                        )
                        .children(rating_item_values(index, step).into_iter().map(|score| {
                            RatingRadio::new(score)
                                .absolute()
                                .top_0()
                                .h_full()
                                .with_state(|radio, state| {
                                    radio
                                        .left(px(30. * state.offset as f32))
                                        .w(px(30. * state.width as f32))
                                })
                        }))
                })
        }))
}

fn controlled(window: &mut Window, cx: &mut App) -> AnyElement {
    let controller = window
        .use_keyed_state("review-stars-controller", cx, |_, _| {
            create_rating_controller()
        })
        .read(cx)
        .clone();
    let amount = window
        .use_keyed_state("review-stars-value", cx, |_, _| {
            Rc::new(Cell::new(Some(4.)))
        })
        .read(cx)
        .clone();
    let value = amount.get();
    let clear = controller.clone();
    styles::stack()
        .child(
            styles::button(Button::new(), false)
                .child("Clear Rating")
                .on_click(move |_, _, cx| {
                    clear.set_value(None, Default::default(), cx);
                }),
        )
        .child(stars(
            Rating::new()
                .aria_label("Rating")
                .controller(&controller)
                .value(value)
                .on_value_change(move |next, details| {
                    amount.set(*next);
                    let display = next.map_or_else(|| "null".into(), |value| value.to_string());
                    log(format!("value: {display} ({:?})", details.reason));
                }),
            1.,
        ))
        .into_any_element()
}

fn review(_: &mut Window, _: &mut App) -> AnyElement {
    Form::new()
        .flex()
        .flex_col()
        .gap(px(8.))
        .on_submit(|data, _, _| {
            let score = data
                .get("stay")
                .and_then(gpui_ui_sdk::forms::FormValue::as_text)
                .map_or("", |value| value.as_str());
            log(format!("Submitted stay={score}"));
        })
        .child(
            Field::new()
                .map(styles::field)
                .child(
                    FieldLabel::new()
                        .map(styles::field_label)
                        .child("Rate your stay"),
                )
                .child(stars(Rating::new().name("stay").required(true), 1.)),
        )
        .child(
            styles::row()
                .child(
                    styles::button(Button::new().r#type(ButtonType::Submit), true)
                        .child("Send Review"),
                )
                .child(
                    styles::button(Button::new().r#type(ButtonType::Reset), false).child("Reset"),
                ),
        )
        .into_any_element()
}
