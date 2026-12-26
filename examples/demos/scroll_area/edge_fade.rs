use super::{ScrollArea, area};
use crate::shared::styles;
use gpui::{App, Window, div, prelude::*, px};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    let colors = styles::colors();
    area(
        ScrollArea::new().with_state(move |part, state| {
            let edge = || {
                div()
                    .absolute()
                    .left_0()
                    .right_4()
                    .h(px(8.))
                    .bg(colors.line.opacity(0.35))
            };
            part.children((!state.at_start).then(|| edge().top_0()))
                .children((!state.at_end).then(|| edge().bottom_0()))
        }),
        false,
        true,
        true,
    )
}
