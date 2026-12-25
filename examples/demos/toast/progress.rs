use super::{Look, layout, push, queue, region};
use gpui::{App, Window, prelude::*};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let toaster = queue(window, cx);
    layout()
        .child(push("Save Changes", &toaster, |toaster, _, _| {
            toaster.show("Changes saved");
        }))
        .child(region(
            toaster,
            Default::default(),
            Look {
                progress: true,
                ..Default::default()
            },
            window,
            cx,
        ))
}
