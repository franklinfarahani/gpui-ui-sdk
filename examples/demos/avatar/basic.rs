use super::initials;
use gpui::{App, SharedUri, Window, div, prelude::*};
use gpui_ui_sdk::avatar::AvatarImage;

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .gap_2()
        .child(
            initials("shadcn", "CN")
                .role(gpui::Role::Image)
                .size_10()
                .rounded_full()
                .overflow_hidden()
                .child(
                    AvatarImage::new(SharedUri::from("https://github.com/shadcn.png")).size_full(),
                ),
        )
        .child(div().child("shadcn"))
}

#[cfg(test)]
#[gpui::test]
fn avatar_keeps_the_person_name_independent_of_loading(cx: &mut gpui::TestAppContext) {
    let view = crate::tests::mount("avatar/basic", cx);
    assert!(
        crate::tests::nodes("Image", view)
            .iter()
            .any(|avatar| avatar["label"] == "shadcn")
    );
}
