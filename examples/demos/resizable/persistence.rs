use super::{ResizableOptions, panel, panel_props, split};
use gpui::{App, IntoElement, Window};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    split(
        ResizableOptions {
            auto_save_id: Some("docs-persistence".into()),
            #[cfg(target_arch = "wasm32")]
            storage: Some(super::browser_storage(|window| {
                window.local_storage().ok().flatten()
            })),
            ..Default::default()
        },
        panel(
            panel_props("docs-sidebar", Some(30.), 20.),
            &["Outline", "Introduction", "Installation", "Usage"],
        ),
        panel(
            panel_props("docs-content", None, 30.),
            &["Introduction", "Last edited by Wren Takahashi"],
        ),
        "Resize outline",
        false,
    )
}
