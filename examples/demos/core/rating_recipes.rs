use crate::shared::styles;
use gpui::{App, Context, Entity, Render, Window, div, prelude::*};
use gpui_ui_sdk::{
    button::Button,
    rating::{Rating, RatingRadio},
};
use std::cell::Cell;
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Example {
    State,
    Star,
    Stars,
    Focus,
    Rating,
    Keys,
}

struct Recipe {
    kind: Example,
    value: Rc<Cell<u8>>,
    preview: Option<u8>,
}

impl Render for Recipe {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let kind = self.kind;
        let picked = self.value.get();
        let value = self.preview.unwrap_or(picked);
        let mut shell = styles::stack()
            .id("rating-recipe")
            .debug_selector(|| "rating-recipe".to_owned());
        if kind == Example::State {
            for (label, rating) in [("Set to 3", 3), ("Reset", 0)] {
                shell = shell.child(
                    styles::button(Button::new(), false)
                        .aria_label(label)
                        .child(label)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.value.set(rating);
                            cx.notify();
                        })),
                );
            }
        } else if matches!(kind, Example::Star | Example::Stars) {
            let max = if kind == Example::Star { 1 } else { 5 };
            shell = shell.child(styles::row().children((1..=max).map(|number| {
                styles::button(Button::new(), false)
                    .aria_label(format!("{number} stars"))
                    .child(if value >= number { "★" } else { "☆" })
                    .on_hover(cx.listener(move |this, hover: &bool, _, cx| {
                        this.preview = (*hover && kind == Example::Stars).then_some(number);
                        cx.notify();
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.value.set(number);
                        cx.notify();
                    }))
            })));
        } else {
            let next = self.value.clone();
            let owner = cx.weak_entity();
            let window = window.to_async(cx);
            let mut group = Rating::new()
                .aria_label("Your rating")
                .value((picked > 0).then_some(f64::from(picked)))
                .on_value_change(move |rating, details| {
                    if kind == Example::Focus
                        && matches!(
                            details.reason,
                            gpui_ui_sdk::rating::RatingValueChangeReason::ListNavigation
                        )
                    {
                        details.cancel();
                        return;
                    }
                    next.set(rating.unwrap_or(0.) as u8);
                    let owner = owner.clone();
                    window
                        .spawn(async move |cx| {
                            let _ = cx.update(|_, cx| {
                                let _ = owner.update(cx, |_, cx| cx.notify());
                            });
                        })
                        .detach();
                });
            group = group.flex().gap_1().children((1..=5).map(|number| {
                RatingRadio::new(f64::from(number))
                    .aria_label(format!("{number} stars"))
                    .render(move |props, state, _, _| {
                        props.apply(
                            div()
                                .border_1()
                                .border_color(colors.line)
                                .rounded_md()
                                .p_1()
                                .child(if state.checked || (picked >= number && picked != 0) {
                                    "★"
                                } else {
                                    "☆"
                                }),
                        )
                    })
            }));
            if kind == Example::Keys {
                shell = shell.capture_key_down(cx.listener(
                    |this, event: &gpui::KeyDownEvent, window, cx| {
                        if let Ok(value @ 1..=5) = event.keystroke.key.parse::<u8>() {
                            this.value.set(value);
                            window.prevent_default();
                            cx.stop_propagation();
                            cx.notify();
                        }
                    },
                ));
            }
            shell = shell.child(group);
        }
        let label = format!("Rating {}", self.value.get());
        shell.child(
            div()
                .id("rating-recipe-value")
                .role(gpui::Role::Status)
                .aria_label(label.clone())
                .child(label),
        )
    }
}

pub(crate) fn open(kind: Example, window: &mut Window, cx: &mut App) -> Entity<impl Render> {
    window.use_state(cx, |_, _| Recipe {
        kind,
        value: Rc::new(Cell::new(0)),
        preview: None,
    })
}
