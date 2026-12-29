use super::{ResizableOptions, panel, panel_props, split};
use gpui::{App, IntoElement, Window};
#[cfg(not(target_arch = "wasm32"))]
use gpui_ui_sdk::{resizable::ResizableStorage, storage::create_session_storage};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    #[cfg(target_arch = "wasm32")]
    let storage = super::browser_storage(|window| window.session_storage().ok().flatten());
    #[cfg(not(target_arch = "wasm32"))]
    let storage = ResizableStorage::new(
        |key, cx| create_session_storage(key.to_owned()).get(cx),
        |key, value, cx| create_session_storage(key.to_owned()).set(value, cx),
    );
    split(
        ResizableOptions {
            auto_save_id: Some("docs-storage".into()),
            storage: Some(storage),
            ..Default::default()
        },
        panel(
            panel_props("session-chats", Some(35.), 20.),
            &["Messages", "Inès Moreau", "Kofi Mensah", "Wren Takahashi"],
        ),
        panel(
            panel_props("session-thread", None, 20.),
            &["Inès Moreau", "Can we move the review to Friday?"],
        ),
        "Resize messages",
        false,
    )
}
