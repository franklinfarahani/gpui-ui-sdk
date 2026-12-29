// Adapted from UI SDK's Carousel Render example (Apache-2.0).
use super::fixtures::{
    GAP, PHOTOS, content, controls, previous, stack, tile, track_extent, viewport, viewport_width,
};
use crate::shared::styles;
use gpui::{AccessibleAction, App, ClickEvent, KeyboardButton, Role, Window, div, prelude::*, px};
use gpui_ui_sdk::carousel::{Carousel, CarouselItem, CarouselNext, CarouselOptions};

pub(crate) fn example(window: &mut Window, _: &mut App) -> impl IntoElement {
    let width = viewport_width(window, 384.);
    stack().child(
        Carousel::new(CarouselOptions::default())
            .aria_label("Photos")
            .child(
                stack()
                    .child(
                        viewport(width, width).child(
                            content()
                                .w(px(track_extent(width, GAP, PHOTOS.len())))
                                .children(PHOTOS.map(|photo| {
                                    CarouselItem::new(photo).aria_label(photo).render(
                                        move |props, state, _, _| {
                                            props.apply(
                                                div().w(px(width)).h(px(width)).flex_none().child(
                                                    tile(photo)
                                                        .opacity(if state.in_view {
                                                            1.
                                                        } else {
                                                            0.4
                                                        })
                                                        .child(
                                                            div()
                                                                .absolute()
                                                                .bottom_2()
                                                                .text_xs()
                                                                .line_height(px(16.))
                                                                .child(format!(
                                                                    "{} / {}{}",
                                                                    state.index + 1,
                                                                    PHOTOS.len(),
                                                                    if state.active {
                                                                        " · showing"
                                                                    } else {
                                                                        ""
                                                                    },
                                                                )),
                                                        ),
                                                ),
                                            )
                                        },
                                    )
                                })),
                        ),
                    )
                    .child(controls().child(previous("Previous", "‹  Previous")).child(
                        CarouselNext::new().render(|mut props, state, _, _| {
                            let button = div()
                                .flex()
                                .items_center()
                                .justify_center()
                                .h(px(32.))
                                .px_2()
                                .rounded_md()
                                .border_1()
                                .border_color(styles::colors().line);
                            if state.disabled {
                                // Keep the part's focus handle as the control becomes a link.
                                let attrs = props.attrs_mut();
                                attrs.disabled = false;
                                attrs.role = Some(Role::Link);
                                attrs.label = Some("See all photos".into());
                                props
                                    .apply(
                                        button.underline().cursor_pointer().child("See all photos"),
                                    )
                                    .on_click(|event, _, cx| {
                                            if !matches!(event, ClickEvent::Keyboard(key) if key.button == KeyboardButton::Space) {
                                                cx.open_url("https://example.com/gallery");
                                            }
                                        })
                                        .on_a11y_action(AccessibleAction::Click, |_, _, cx| {
                                            cx.open_url("https://example.com/gallery");
                                        })
                            } else {
                                props.attrs_mut().label = Some("Next".into());
                                props.apply(button.child("Next  ›"))
                            }
                        }),
                    )),
            ),
    )
}
