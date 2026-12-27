// Adapted from UI SDK's Tabs pattern-check example (Apache-2.0).
use super::test_confirm_button::{Target, after_frame, click, key, snapshot, target};
use crate::shared::styles;
use gpui::{App, Context, Render, Window, div, prelude::*};
use gpui_ui_sdk::{
    button::Button,
    checkbox::{Checkbox, CheckboxIndicator},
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

fn check_tree(window: &mut Window) -> Result<(), String> {
    let tree = snapshot(window)
        .ok_or_else(|| "The native accessibility tree is unavailable.".to_string())?;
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
    Ok(())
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
    window: &mut Window,
    cx: &mut App,
) {
    let (stroke, expected) = WALK[index];
    key(window, cx, stroke);
    after_frame(window, move |window, cx| {
        let focused = tabs.focused_value(window);
        let selected = tabs.get_value();
        let result = if focused.as_deref() != Some(expected)
            || selected.as_deref() != Some(expected)
        {
            Some(format!(
                "{stroke} expected {expected}, focused {focused:?}, selected {selected:?}."
            ))
        } else if index + 1 == WALK.len() {
            Some("Passes: roles, states, names, one tab stop, the arrows, Home and End.".to_owned())
        } else {
            None
        };
        if let Some(result) = result {
            let _ = runner.update(cx, |fixture, cx| {
                fixture.result = Some(result);
                cx.notify();
            });
        } else {
            walk_tabs(runner, tabs, index + 1, window, cx);
        }
    });
}

impl Render for CheckTabs {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let runner = cx.weak_entity();
        let checkbox = runner.clone();
        let list =
            TabsList::with_props(())
                .flex()
                .gap_2()
                .children(TABS.map(|(value, label, _)| {
                    let tab = TabsTab::with_props(TabsTabProps {
                        value: value.into(),
                        disabled: false,
                    })
                    .aria_label(label)
                    .child(label);
                    if value == "overview" {
                        target(tab, self.first.clone()).into_any_element()
                    } else {
                        tab.into_any_element()
                    }
                }));
        let list = if self.unnamed {
            list
        } else {
            list.aria_label("Project")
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
                            .child("Check the Tabs Pattern")
                            .on_click(move |_, window, cx| {
                                let runner = runner.clone();
                                window.defer(cx, move |window, cx| {
                                    if let Err(result) = check_tree(window) {
                                        let _ = runner.update(cx, |fixture, cx| {
                                            fixture.result = Some(result);
                                            cx.notify();
                                        });
                                        return;
                                    }
                                    let Ok((tabs, at)) = runner.update(cx, |fixture, _| {
                                        (fixture.tabs.clone(), fixture.first.get())
                                    }) else {
                                        return;
                                    };
                                    if let Some(at) = at {
                                        click(window, cx, at);
                                        tabs.focus(window, cx);
                                        after_frame(window, move |window, cx| {
                                            walk_tabs(runner, tabs, 0, window, cx)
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
                    .child(
                        Checkbox::new()
                            .id("unnamed-control")
                            .checked(self.unnamed)
                            .aria_label("Leave the tab list unnamed")
                            .child(CheckboxIndicator::new().child("✓"))
                            .child("Leave the tab list unnamed")
                            .on_checked_change(move |value, _, _, cx| {
                                let _ = checkbox.update(cx, |fixture, cx| {
                                    fixture.unnamed = *value == true.into();
                                    fixture.result = None;
                                    cx.notify();
                                });
                            }),
                    ),
            )
            .child(
                Tabs::with_options(TabsOptions {
                    default_value: Some(Some("overview".into())),
                    controller: Some(self.tabs.clone()),
                    ..Default::default()
                })
                .id("checked-tabs")
                .child(list)
                .children(TABS.map(|(value, label, description)| {
                    TabsPanel::with_props(TabsPanelProps {
                        value: value.into(),
                        ..Default::default()
                    })
                    .aria_label(label)
                    .child(description)
                })),
            )
            .children(self.result.iter().map(|text| {
                div()
                    .id("tabs-check-result")
                    .role(gpui::Role::Status)
                    .aria_label(text.clone())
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
    use gpui::TestAppContext;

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
