use super::{detail, grip, panel, state};
use gpui::{App, ScrollHandle, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    drawer::{DrawerContent, DrawerContentProps, DrawerOptions},
    popups::PopupFocusTarget,
};

const PARAGRAPHS: [&str; 8] = [
    "The drawer rises from any edge, rests on snap points and follows your finger with the same spring as a system sheet.",
    "Snap points take fractions of the screen, pixels, rem, percentages or the content's own size. Points that land within a pixel of each other merge into one.",
    "Dragging a list scrolls it until it reaches the top, and then the same gesture moves the drawer, so closing a long sheet never needs two tries.",
    "The handle steps through the snap points with a press, the arrow keys, Home and End. Its name identifies the resize button to assistive technology.",
    "Below a snap point you choose, the page behind stays usable and undimmed, like a map with a sheet of results.",
    "Drawers opened from inside each other stack, and the one beneath steps back while the new one rises.",
    "When the native viewport changes size, the drawer measures its available space again.",
    "With reduced motion, the drawer settles without sliding through the resting points.",
];

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let scroll = window
        .use_state(cx, |_, _| ScrollHandle::new())
        .read(cx)
        .clone();
    let drawer = state(
        window,
        cx,
        DrawerOptions {
            scroll_handle: Some(scroll.clone()),
            ..Default::default()
        },
    );
    let trigger = drawer.trigger("Scrollable Content", window, cx);
    let content = DrawerContent::bind(
        &drawer.root,
        drawer.content.clone(),
        DrawerContentProps {
            initial_focus: PopupFocusTarget::Content,
            label: Some("Release notes".into()),
            description: Some("Everything new in the drawer.".into()),
            ..Default::default()
        },
        window,
        cx,
        |_, _, _| {
            panel()
                .child(div().flex().justify_center().child(grip()))
                .child(drawer.heading("Release notes", "Everything new in the drawer."))
                .child(
                    div()
                        .id("release-notes")
                        .track_scroll(&scroll)
                        .flex()
                        .flex_col()
                        .gap_3()
                        .max_h(px(150.))
                        .overflow_y_scroll()
                        .children(PARAGRAPHS.into_iter().chain(PARAGRAPHS).map(detail)),
                )
                .child(drawer.close("Got It", true, None))
        },
    );
    div()
        .child(trigger)
        .children(drawer.backdrop())
        .children(content)
}
