use super::{ScrollArea, area};
use crate::shared::styles;
use gpui::{App, Window, div, prelude::*};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    let colors = styles::colors();
    area(
        ScrollArea::new().with_state(move |part, state| {
            let text = if state.at_start {
                "Scroll for more releases"
            } else if state.at_end {
                "End"
            } else {
                "More releases below"
            };
            part.when(!state.at_end, |part| {
                part.child(
                    div()
                        .absolute()
                        .right_5()
                        .bottom_1()
                        .px_2()
                        .rounded_sm()
                        .bg(colors.paper)
                        .text_xs()
                        .child(text),
                )
            })
        }),
        false,
        true,
        true,
    )
}
