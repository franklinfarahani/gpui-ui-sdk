// Adapted from UI SDK's Tabs pattern-check example (Apache-2.0).
use super::test_confirm_button::{
    Target, after_frame, click, key, labeled_checkbox, snapshot, target,
};
use crate::shared::styles;
use gpui::{App, Context, Render, Window, div, prelude::*};
use gpui_ui_sdk::{
    button::Button,
    checkbox::Checkbox,
    tabs::{
        Tabs, TabsController, TabsList, TabsOptions, TabsPanel, TabsPanelProps, TabsTab,
        TabsTabProps, create_tabs_controller,
    },
};

const TABS: [(&str, &str, &str); 3] = [
    (
        "overview",
        "Overview",
        "The project plan and upcoming milestones.",
    ),
    (
        "activity",
        "Activity",
        "Recent updates from the project team.",
    ),
    ("files", "Files", "Briefs, mockups and other project files."),
];

struct CheckTabs {
    unnamed: bool,
    tabs: TabsController,
    first: Target,
    result: Option<String>,
}

impl CheckTabs {
    fn list_name(&self) -> Option<&'static str> {
        (!self.unnamed).then_some("Project")
    }
}

fn check_semantics(
    tree: Option<serde_json::Value>,
    authored_name: Option<&str>,
) -> Result<&'static str, String> {
    let Some(tree) = tree else {
        if authored_name.is_none_or(str::is_empty) {
            return Err(
                "The tab list needs an accessible name. The fixture supplies none, and the native accessibility tree is unavailable."
                    .into(),
            );
        }
        return Ok(
            "Passes: the arrows, Home and End. The native accessibility tree is unavailable.",
        );
    };
    let nodes = tree["nodes"]
        .as_object()
        .ok_or_else(|| "The native accessibility tree is unavailable.".to_string())?;
    let has_role = |role: &'static str| {
        nodes
            .values()
            .filter(move |node| node["aria"]["role"] == role)
    };
    let list = has_role("TabList")
        .next()
        .ok_or_else(|| "Missing tab list role.".to_string())?;
    if list["aria"]["label"].as_str().is_none_or(str::is_empty) {
        return Err("The tab list needs an accessible name.".into());
    }
    let items: Vec<_> = has_role("Tab").collect();
    if items.len() != 3
        || items.iter().any(|node| {
            node["aria"]["selected"].as_bool().is_none()
                || node["aria"]["label"].as_str().is_none_or(str::is_empty)
        })
        || items
            .iter()
            .filter(|node| node["aria"]["selected"] == true)
            .count()
            != 1
        || has_role("TabPanel").count() != 1
    {
        return Err(
            "Expected three named tabs with one selected tab and a visible tab panel.".into(),
        );
    }
    if tree["frame"]["tab_stop_count"].as_u64() != Some(4) {
        return Err(
            "Expected one stop among the tabs, one on the text panel and two fixture controls."
                .into(),
        );
    }
    Ok("Passes: roles, states, names, one tab stop, the arrows, Home and End.")
}

const WALK: [(&str, &str); 4] = [
    ("home", "overview"),
    ("right", "activity"),
    ("end", "files"),
    ("left", "activity"),
];

fn walk_tabs(
    runner: gpui::WeakEntity<CheckTabs>,
    tabs: TabsController,
    index: usize,
    pass: &'static str,
    window: &mut Window,
    cx: &mut App,
) {
    let (stroke, expected) = WALK[index];
    key(window, cx, stroke);
    after_frame(window, move |window, cx| {
        let focused = tabs.focused_value(window);
        let selected = tabs.get_value();
        let result =
            if focused.as_deref() != Some(expected) || selected.as_deref() != Some(expected) {
                Some(format!(
                    "{stroke} expected {expected}, focused {focused:?}, selected {selected:?}."
                ))
            } else if index + 1 == WALK.len() {
                Some(pass.to_owned())
            } else {
                None
            };
        if let Some(result) = result {
            let _ = runner.update(cx, |fixture, cx| {
                fixture.result = Some(result);
                cx.notify();
            });
        } else {
            walk_tabs(runner, tabs, index + 1, pass, window, cx);
        }
    });
}

impl Render for CheckTabs {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let runner = cx.weak_entity();
        let checkbox = runner.clone();
        let list = TabsList::with_props(())
            .flex()
            .flex_wrap()
            .gap_1()
            .rounded_md()
            .bg(colors.surface_2)
            .p_1()
            .children(TABS.map(|(value, label, _)| {
                let tab = TabsTab::with_props(TabsTabProps {
                    value: value.into(),
                    disabled: false,
                })
                .aria_label(label)
                .child(label)
                .rounded_md()
                .px_2()
                .py_1()
                .focus_visible(styles::search_focus)
                .with_state(move |tab, state| tab.when(state.selected, |tab| tab.bg(colors.paper)));
                if value == "overview" {
                    target(tab, self.first.clone()).into_any_element()
                } else {
                    tab.into_any_element()
                }
            }));
        let list = match self.list_name() {
            Some(name) => list.aria_label(name),
            None => list,
        };
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .id("check-tabs-pattern")
                    .debug_selector(|| "check-tabs-pattern".into())
                    .child(
                        styles::button(Button::new().id("check-tabs-run"), true)
                            .focus_visible(styles::search_focus)
                            .child("Check the Tabs Pattern")
                            .on_click(move |_, window, cx| {
                                let runner = runner.clone();
                                window.defer(cx, move |window, cx| {
                                    let Ok((tabs, at, name)) = runner.update(cx, |fixture, _| {
                                        (
                                            fixture.tabs.clone(),
                                            fixture.first.get(),
                                            fixture.list_name(),
                                        )
                                    }) else {
                                        return;
                                    };
                                    let pass = match check_semantics(snapshot(window), name) {
                                        Ok(pass) => pass,
                                        Err(result) => {
                                            let _ = runner.update(cx, |fixture, cx| {
                                                fixture.result = Some(result);
                                                cx.notify();
                                            });
                                            return;
                                        }
                                    };
                                    if let Some(at) = at {
                                        click(window, cx, at);
                                        tabs.focus(window, cx);
                                        after_frame(window, move |window, cx| {
                                            walk_tabs(runner, tabs, 0, pass, window, cx)
                                        });
                                    }
                                });
                            }),
                    ),
            )
            .child(
                div()
                    .id("unnamed-tab-list")
                    .debug_selector(|| "unnamed-tab-list".into())
                    .child(labeled_checkbox(
                        "Leave the tab list unnamed",
                        Checkbox::new()
                            .id("unnamed-control")
                            .checked(self.unnamed)
                            .on_checked_change(move |value, _, _, cx| {
                                let _ = checkbox.update(cx, |fixture, cx| {
                                    fixture.unnamed = *value == true.into();
                                    fixture.result = None;
                                    cx.notify();
                                });
                            }),
                    )),
            )
            .child(
                Tabs::with_options(TabsOptions {
                    default_value: Some(Some("overview".into())),
                    controller: Some(self.tabs.clone()),
                    ..Default::default()
                })
                .id("checked-tabs")
                .flex()
                .flex_col()
                .gap_2()
                .child(list)
                .children(TABS.map(|(value, label, description)| {
                    TabsPanel::with_props(TabsPanelProps {
                        value: value.into(),
                        ..Default::default()
                    })
                    .aria_label(label)
                    .p_2()
                    .text_color(colors.muted)
                    .child(description)
                })),
            )
            .children(self.result.iter().map(|text| {
                div()
                    .id("tabs-check-result")
                    .role(gpui::Role::Status)
                    .aria_label(text.clone())
                    .rounded_md()
                    .bg(colors.surface_2)
                    .p_2()
                    .child(text.clone())
            }))
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_keyed_state("check-tabs-fixture", cx, |_, _| CheckTabs {
        unnamed: false,
        tabs: create_tabs_controller(),
        first: Target::default(),
        result: None,
    })
}

#[cfg(test)]
mod tests {
    use super::check_semantics;
    use gpui::TestAppContext;

    #[test]
    fn tabs_check_reports_the_authored_name_and_tree_limits_without_a_tree() {
        let success = check_semantics(None, Some("Project")).unwrap();
        assert!(success.starts_with("Passes: the arrows, Home and End."));
        assert!(success.contains("native accessibility tree is unavailable"));

        let failure = check_semantics(None, None).unwrap_err();
        assert!(failure.contains("needs an accessible name"));
        assert!(failure.contains("The fixture supplies none"));
    }

    #[gpui::test]
    fn tabs_check_runs_and_reports_the_missing_name(cx: &mut TestAppContext) {
        let view = crate::tests::mount("core/check-tabs", cx);
        crate::tests::press("tab enter", view);
        for _ in 0..6 {
            view.update(|window, cx| window.simulate_next_frame(cx));
            view.run_until_parked();
        }
        let status = crate::tests::nodes("Status", view);
        assert!(
            status.iter().any(|node| node["label"]
                .as_str()
                .is_some_and(|text| text.starts_with("Passes:"))),
            "{status:?}"
        );
        assert_eq!(crate::tests::focused(view)["role"], "Tab");
        view.update(|window, cx| window.focus_next(cx));
        gpui_ui_sdk::testing::settle(view);
        let panel = crate::tests::focused(view);
        assert_eq!(panel["role"], "TabPanel");
        assert_eq!(panel["label"], "Activity");
        view.update(|window, cx| window.focus_prev(cx));
        gpui_ui_sdk::testing::settle(view);
        assert_eq!(crate::tests::focused(view)["role"], "Tab");
        crate::tests::click("unnamed-tab-list", view);
        crate::tests::click("check-tabs-pattern", view);
        let status = crate::tests::nodes("Status", view);
        assert!(
            status
                .iter()
                .any(|node| node["label"] == "The tab list needs an accessible name."),
            "{status:?}"
        );
    }
}
