use super::vertical::menu;
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::navigation_menu::NavigationMenuOptions;

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    menu(
        NavigationMenuOptions {
            open_on_hover: false,
            ..Default::default()
        },
        "Main",
    )
}
