//! One mounted test per demo. Each one drives the demo by keys or clicks, and
//! reads it as assistive technology does.

use crate::shared::{self, LOGGED};
use gpui::{Modifiers, TestAppContext, VisualTestContext};
use serde_json::Value;
use std::time::Duration;

fn mount<'a>(id: &str, cx: &'a mut TestAppContext) -> &'a mut VisualTestContext {
    LOGGED.take();
    let (_, cx) = cx.add_window_view(|window, cx| {
        let stage = shared::open(id, window, cx);
        Host(stage.unwrap_or_else(|| panic!("unknown demo {id}")))
    });
    cx.update(|window, _| window.activate_window());
    cx.simulate_accessibility_activation();
    cx.run_until_parked();
    cx
}

struct Host(gpui::Entity<shared::Stage>);

impl gpui::Render for Host {
    fn render(
        &mut self,
        _: &mut gpui::Window,
        _: &mut gpui::Context<Self>,
    ) -> impl gpui::IntoElement {
        self.0.clone()
    }
}

fn press(keys: &str, cx: &mut VisualTestContext) {
    for key in keys.split(' ') {
        cx.simulate_keystrokes(key);
        cx.run_until_parked();
    }
}

fn click(part: &'static str, cx: &mut VisualTestContext) {
    let bounds = cx.debug_bounds(part);
    let at = bounds.unwrap_or_else(|| panic!("no {part}")).center();
    cx.simulate_click(at, Modifiers::none());
    cx.run_until_parked();
}

fn nodes(role: &str, cx: &mut VisualTestContext) -> Vec<Value> {
    let tree = cx.update(|window, _| window.debug_a11y_tree_json().unwrap());
    let tree: Value = serde_json::from_str(&tree).unwrap();
    let nodes = tree["nodes"].as_object().unwrap().values();
    nodes
        .filter(|node| node["role"] == role || node["aria"]["role"] == role)
        .map(|node| node["aria"].clone())
        .collect()
}

fn focused(cx: &mut VisualTestContext) -> Value {
    let tree = cx.update(|window, _| window.debug_a11y_tree_json().unwrap());
    let tree: Value = serde_json::from_str(&tree).unwrap();
    let focus = tree["gpui_focus"].as_str().expect("something has focus");
    tree["nodes"][focus]["aria"].clone()
}

/// What the only trigger says.
fn value(cx: &mut VisualTestContext) -> String {
    let trigger = &nodes("ComboBox", cx)[0];
    let text = trigger["value"]
        .as_str()
        .or(trigger["placeholder"].as_str());
    text.unwrap_or_default().to_owned()
}

fn is_open(cx: &mut VisualTestContext) -> bool {
    !nodes("ListBox", cx).is_empty()
}

fn options(cx: &mut VisualTestContext) -> Vec<String> {
    let options = nodes("ListBoxOption", cx);
    let mut options: Vec<_> = options
        .iter()
        .map(|option| {
            let label = option["label"].as_str().unwrap().to_owned();
            (option["position_in_set"].as_u64(), label)
        })
        .collect();
    options.sort();
    options.into_iter().map(|(_, label)| label).collect()
}

fn wait(ms: u64, cx: &mut VisualTestContext) {
    cx.executor().advance_clock(Duration::from_millis(ms));
    cx.run_until_parked();
}

#[gpui::test]
fn unknown_ids_fail(cx: &mut TestAppContext) {
    let cx = mount("select/demo", cx);
    cx.update(|window, cx| {
        assert!(shared::open("select/nope", window, cx).is_none());
        assert!(shared::open("nope/demo", window, cx).is_none());
    });
}

#[gpui::test]
fn every_demo_names_its_select(cx: &mut TestAppContext) {
    for id in shared::ids() {
        let cx = mount(&id, cx);
        let triggers = nodes("ComboBox", cx);
        assert!(!triggers.is_empty(), "{id}");
        assert!(triggers.iter().all(|trigger| trigger["label"].is_string()));
    }
}

#[gpui::test]
fn demo(cx: &mut TestAppContext) {
    let cx = mount("select/demo", cx);
    assert_eq!(value(cx), "Select a role");
    press("tab down", cx);
    assert_eq!(options(cx), ["Viewer", "Commenter", "Editor", "Admin"]);
    press("down down", cx);
    assert_eq!(focused(cx)["label"], "Editor");
    press("enter", cx);
    assert_eq!((value(cx).as_str(), is_open(cx)), ("Editor", false));
    assert_eq!(focused(cx)["label"], "Role");
}

#[gpui::test]
fn data(cx: &mut TestAppContext) {
    let cx = mount("select/data", cx);
    assert_eq!(value(cx), "Pro");
    press("tab down", cx);
    assert!(cx.debug_bounds("select-separator").is_some());
    assert_eq!(nodes("Group", cx)[0]["label"], "Contact sales");
    click("select-item-education", cx);
    assert_eq!((value(cx).as_str(), is_open(cx)), ("Pro", true));
    press("down down", cx);
    assert_eq!(focused(cx)["label"], "Enterprise");
    press("enter", cx);
    assert_eq!(value(cx), "Enterprise");
}

#[gpui::test]
fn groups(cx: &mut TestAppContext) {
    let cx = mount("select/groups", cx);
    press("tab down down down down", cx);
    assert_eq!(focused(cx)["label"], "Lora");
    assert!(cx.debug_bounds("select-separator-2").is_some());
    assert_eq!(nodes("Group", cx).len(), 3);
    press("enter", cx);
    assert_eq!(value(cx), "Lora");
}

#[gpui::test]
fn icons(cx: &mut TestAppContext) {
    let cx = mount("select/icons", cx);
    assert!(cx.debug_bounds("select-value-icon").is_some());
    press("tab down down enter", cx);
    assert_eq!(value(cx), "Center");
    assert!(cx.debug_bounds("select-value-icon").is_some());
}

#[gpui::test]
fn typeahead(cx: &mut TestAppContext) {
    let cx = mount("select/typeahead", cx);
    assert_eq!(value(cx), "France");
    press("tab s w", cx);
    assert_eq!((value(cx).as_str(), is_open(cx)), ("Sweden", false));
    press("enter g", cx);
    assert_eq!(focused(cx)["label"], "Germany");
    press("enter", cx);
    assert_eq!(value(cx), "Germany");
}

#[gpui::test]
fn disabled(cx: &mut TestAppContext) {
    let cx = mount("select/disabled", cx);
    let says = |label: &str, cx: &mut VisualTestContext| {
        let triggers = nodes("ComboBox", cx);
        let trigger = triggers.iter().find(|node| node["label"] == label);
        trigger.unwrap().clone()
    };
    assert_eq!(says("Billing country", cx)["description"], "Unavailable");
    assert_eq!(says("Shipping from", cx)["description"], "Read only");
    press("tab", cx);
    assert_eq!(focused(cx)["label"], "Shipping from", "Tab skips disabled");
    press("down down enter", cx);
    assert_eq!(says("Shipping from", cx)["value"], "France");
    press("escape tab", cx);
    assert_eq!(focused(cx)["label"], "Shipping to");
    press("down down", cx);
    assert_eq!(focused(cx)["label"], "France", "Denmark is disabled");
}

#[gpui::test]
fn clearable(cx: &mut TestAppContext) {
    let cx = mount("select/clearable", cx);
    assert_eq!(value(cx), "Inès Moreau");
    assert_eq!(nodes("Button", cx)[0]["label"], "Clear assignee");
    click("select-clear", cx);
    assert_eq!(value(cx), "Unassigned");
    assert!(cx.debug_bounds("select-clear").is_none());
    assert_eq!(focused(cx)["label"], "Assignee");
    press("down enter", cx);
    assert_eq!(value(cx), "Hollis Grant");
    assert!(cx.debug_bounds("select-clear").is_some());
    assert_eq!(
        LOGGED.take(),
        [
            "value: null (clear-press)",
            "value: \"hollis\" (item-press)"
        ]
    );
}

#[gpui::test]
fn multiple(cx: &mut TestAppContext) {
    let cx = mount("select/multiple", cx);
    assert_eq!(value(cx), "English, Japanese");
    press("tab down down enter", cx);
    assert_eq!(value(cx), "English, Japanese, French");
    assert!(is_open(cx));
    press("enter", cx);
    assert_eq!(value(cx), "English, Japanese");
    assert_eq!(
        LOGGED.take(),
        [r#"value: ["en","ja","fr"]"#, r#"value: ["en","ja"]"#]
    );
}

#[gpui::test]
fn select_all(cx: &mut TestAppContext) {
    let cx = mount("select/select-all", cx);
    press("tab down", cx);
    let all = "select-select-all-\u{e000}";
    let says = |cx: &mut VisualTestContext| {
        let all = nodes("ListBoxOption", cx);
        let all = all.iter().find(|node| node["label"] == "Select all");
        all.unwrap()["toggled"].as_str().map(str::to_owned)
    };
    assert_eq!(says(cx).as_deref(), Some("Mixed"));
    click(all, cx);
    assert_eq!(
        value(cx),
        "US East, Europe, Asia Pacific, US West, South America"
    );
    click(all, cx);
    assert_eq!(value(cx), "Select regions");
    click("select-item-us-west", cx);
    assert_eq!(value(cx), "US West");
}

#[gpui::test]
fn searchable(cx: &mut TestAppContext) {
    let cx = mount("select/searchable", cx);
    press("tab down", cx);
    assert_eq!(options(cx), ["Canada", "Germany", "Japan"]);
    assert_eq!(focused(cx)["label"], "Search countries");
    press("l a n d", cx);
    assert_eq!(
        options(cx),
        ["Finland", "Ireland", "Netherlands", "Switzerland"]
    );
    press("down enter", cx);
    assert_eq!(value(cx), "Ireland");
}

#[gpui::test]
fn search_groups(cx: &mut TestAppContext) {
    let cx = mount("select/search-groups", cx);
    press("tab down j a", cx);
    assert_eq!(options(cx), ["Japan"]);
    assert_eq!(nodes("Group", cx).len(), 1);
    press("backspace backspace z z", cx);
    assert!(options(cx).is_empty());
    assert!(cx.debug_bounds("select-empty").is_some());
    press("backspace backspace", cx);
    assert_eq!(options(cx).len(), 9);
}

#[gpui::test]
fn async_search(cx: &mut TestAppContext) {
    let cx = mount("select/async-search", cx);
    press("tab down", cx);
    assert!(options(cx).is_empty());
    wait(400, cx);
    assert_eq!(options(cx).len(), 6);
    press("a", cx);
    wait(200, cx);
    press("n", cx);
    wait(399, cx);
    assert_eq!(options(cx)[0], "Argentina");
    wait(1, cx);
    let found = ["Canada", "Finland", "France", "Germany", "Ireland", "Japan"];
    assert_eq!(options(cx), found);
    press("down down down down down", cx);
    wait(400, cx);
    assert_eq!(options(cx).len(), 8);
}

#[gpui::test]
fn object_values(cx: &mut TestAppContext) {
    let cx = mount("select/object-values", cx);
    assert_eq!(value(cx), "Inès Moreau");
    press("tab down down enter", cx);
    assert_eq!(value(cx), "Kofi Mensah");
    assert_eq!(LOGGED.take(), ["Submits assignee=3"]);
}

#[gpui::test]
fn virtualized(cx: &mut TestAppContext) {
    let cx = mount("select/virtualized", cx);
    press("tab down end", cx);
    assert_eq!(focused(cx)["label"], "Item 10000");
    assert_eq!(focused(cx)["position_in_set"], 10_000);
    assert!(options(cx).len() < 20);
    let content = cx.debug_bounds("select-content").unwrap();
    let last = cx.debug_bounds("select-item-item-10000").unwrap();
    assert!(last.bottom() <= content.bottom());
    press("enter", cx);
    assert_eq!(value(cx), "Item 10000");
}

#[gpui::test]
fn scrollable(cx: &mut TestAppContext) {
    let cx = mount("select/scrollable", cx);
    press("tab down", cx);
    assert!(cx.debug_bounds("select-scroll-up-arrow").is_none());
    assert!(cx.debug_bounds("select-scroll-down-arrow").is_some());
    press("end", cx);
    assert_eq!(focused(cx)["label"], "Fiji Time");
    let content = cx.debug_bounds("select-content").unwrap();
    let last = cx.debug_bounds("select-item-fjt").unwrap();
    assert!(last.bottom() <= content.bottom());
    let list = cx.debug_bounds("select-list").unwrap();
    assert!(last.bottom() <= list.bottom(), "{last:?} {list:?}");
    assert!(cx.debug_bounds("select-scroll-up-arrow").is_some());
}
