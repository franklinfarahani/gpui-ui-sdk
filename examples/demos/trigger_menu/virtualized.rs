use gpui::{App, IntoElement, Window};
use gpui_ui_sdk::trigger_menu::{TriggerDefinition, TriggerMenuDataItem};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    super::demo::preview(
        window,
        cx,
        "Type # to link an issue…",
        || {
            let issues = (1..=10_000)
                .map(|id| TriggerMenuDataItem::new(format!("issue-{id}"), format!("Issue {id}")))
                .collect();
            TriggerDefinition::new("#", issues)
        },
        true,
    )
}
