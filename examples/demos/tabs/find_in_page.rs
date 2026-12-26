use crate::shared::styles;
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::{
    input::Input,
    tabs::{
        Tabs, TabsChangeOptions, TabsController, TabsList, TabsOptions, TabsPanel, TabsPanelProps,
        TabsTab, TabsTabProps, TabsValueChangeReason,
    },
};

const POLICIES: [(&str, &str, &str); 3] = [
    (
        "shipping",
        "Shipping",
        "Orders leave our warehouse within two working days. Express delivery arrives the next morning.",
    ),
    (
        "returns",
        "Returns",
        "Send anything back within 30 days. Opened electronics carry a restocking fee of 10 percent.",
    ),
    (
        "warranty",
        "Warranty",
        "Every product has a two-year warranty. Batteries are covered for one year from delivery.",
    ),
];

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let controller = window
        .use_state(cx, |_, _| TabsController::default())
        .read(cx)
        .clone();
    let reveal = controller.clone();
    let query = window.use_keyed_state("tabs-policy-find", cx, |_, _| String::new());
    let no_result = !query.read(cx).trim().is_empty() && find(query.read(cx)).is_none();
    let colors = styles::colors();
    div()
        .flex()
        .flex_col()
        .gap_3()
        .child(
            Input::new()
                .aria_label("Find in page")
                .placeholder("Find restocking fee")
                .border_1()
                .border_color(colors.line)
                .rounded_md()
                .p_2()
                .on_value_change(move |value, details, window, cx| {
                    query.update(cx, |query, cx| {
                        *query = value.to_string();
                        cx.notify();
                    });
                    if let Some(key) = find(value) {
                        reveal.select(
                            key.into(),
                            TabsChangeOptions {
                                reason: Some(TabsValueChangeReason::FindInPage),
                                event: details.event.clone(),
                            },
                            window,
                            cx,
                        );
                    }
                }),
        )
        .child(
            Tabs::with_options(TabsOptions {
                controller: Some(controller),
                default_value: Some(Some("shipping".into())),
                hidden_until_found: true,
                ..Default::default()
            })
            .flex()
            .flex_col()
            .gap_3()
            .child(
                TabsList::with_props(())
                    .aria_label("Policies")
                    .flex()
                    .gap_1()
                    .rounded_md()
                    .bg(colors.surface_2)
                    .p_1()
                    .children(POLICIES.map(|(value, label, _)| {
                        TabsTab::with_props(TabsTabProps {
                            value: value.into(),
                            ..Default::default()
                        })
                        .aria_label(label)
                        .px_2()
                        .py_1()
                        .rounded_md()
                        .with_state(move |tab, state| {
                            tab.when(state.selected, |tab| tab.bg(colors.paper))
                        })
                        .child(label)
                    })),
            )
            .children(POLICIES.map(|(value, _, text)| {
                TabsPanel::with_props(TabsPanelProps {
                    value: value.into(),
                    ..Default::default()
                })
                .text_color(colors.muted)
                .child(text)
            })),
        )
        .when(no_result, |root| root.child("No results"))
}

fn find(query: &str) -> Option<&'static str> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return None;
    }
    POLICIES
        .iter()
        .find(|(_, label, content)| {
            label.to_lowercase().contains(&query) || content.to_lowercase().contains(&query)
        })
        .map(|row| row.0)
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;

    #[gpui::test]
    fn policy_find_activates_a_matching_retained_panel(cx: &mut TestAppContext) {
        let view = crate::tests::mount("tabs/find-in-page", cx);
        crate::tests::press("tab r e s t o c k i n g", view);
        let tabs = crate::tests::nodes("Tab", view);
        assert!(
            tabs.iter()
                .any(|tab| tab["label"] == "Returns" && tab["selected"] == true)
        );
    }
}
