use crate::shared::styles;
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::toggle::{Toggle, ToggleIcon};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    let colors = styles::colors();
    Toggle::new()
        .aria_label("Favorite")
        .render(move |props, state, _, _| {
            props.apply(
                div()
                    .rounded_md()
                    .border_1()
                    .border_color(colors.line)
                    .px_3()
                    .py_1()
                    .text_xl()
                    .child(
                        ToggleIcon::with_props(Default::default()).child(if state.pressed {
                            "♥"
                        } else {
                            "♡"
                        }),
                    ),
            )
        })
}
