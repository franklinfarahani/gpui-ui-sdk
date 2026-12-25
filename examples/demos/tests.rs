//! One mounted test per demo. Each one drives the demo by keys or clicks, and
//! reads it as assistive technology does.

use crate::shared::{self, LOGGED};
use gpui::{Modifiers, TestAppContext, VisualTestContext};
use serde_json::Value;
use std::time::Duration;

pub(crate) fn mount<'a>(id: &str, cx: &'a mut TestAppContext) -> &'a mut VisualTestContext {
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

pub(crate) fn press(keys: &str, cx: &mut VisualTestContext) {
    for key in keys.split(' ') {
        cx.simulate_keystrokes(key);
        cx.run_until_parked();
    }
}

pub(crate) fn click(part: &'static str, cx: &mut VisualTestContext) {
    let bounds = cx.debug_bounds(part);
    let at = bounds.unwrap_or_else(|| panic!("no {part}")).center();
    cx.simulate_click(at, Modifiers::none());
    cx.run_until_parked();
}

pub(crate) fn nodes(role: &str, cx: &mut VisualTestContext) -> Vec<Value> {
    let tree = cx.update(|window, _| window.debug_a11y_tree_json().unwrap());
    let tree: Value = serde_json::from_str(&tree).unwrap();
    let nodes = tree["nodes"].as_object().unwrap().values();
    nodes
        .filter(|node| node["role"] == role || node["aria"]["role"] == role)
        .map(|node| node["aria"].clone())
        .collect()
}

pub(crate) fn focused(cx: &mut VisualTestContext) -> Value {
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

fn labels(cx: &mut VisualTestContext) -> Vec<String> {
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
    for id in shared::ids()
        .into_iter()
        .filter(|id| id.starts_with("select/"))
    {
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
    assert_eq!(labels(cx), ["Viewer", "Commenter", "Editor", "Admin"]);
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
    let all = "select-select-all-\0select-all";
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
    assert_eq!(labels(cx), ["Canada", "Germany", "Japan"]);
    assert_eq!(focused(cx)["label"], "Search countries");
    press("l a n d", cx);
    assert_eq!(
        labels(cx),
        ["Finland", "Ireland", "Netherlands", "Switzerland"]
    );
    press("down enter", cx);
    assert_eq!(value(cx), "Ireland");
}

#[gpui::test]
fn search_groups(cx: &mut TestAppContext) {
    let cx = mount("select/search-groups", cx);
    press("tab down j a", cx);
    assert_eq!(labels(cx), ["Japan"]);
    assert_eq!(nodes("Group", cx).len(), 1);
    press("backspace backspace z z", cx);
    assert!(labels(cx).is_empty());
    assert!(cx.debug_bounds("select-empty").is_some());
    press("backspace backspace", cx);
    assert_eq!(labels(cx).len(), 9);
}

#[gpui::test]
fn async_search(cx: &mut TestAppContext) {
    let cx = mount("select/async-search", cx);
    press("tab down", cx);
    assert!(labels(cx).is_empty());
    wait(400, cx);
    assert_eq!(labels(cx).len(), 6);
    press("a", cx);
    wait(200, cx);
    press("n", cx);
    wait(399, cx);
    assert_eq!(labels(cx)[0], "Argentina");
    wait(1, cx);
    let found = ["Canada", "Finland", "France", "Germany", "Ireland", "Japan"];
    assert_eq!(labels(cx), found);
    press("down down down down down", cx);
    wait(400, cx);
    assert_eq!(labels(cx).len(), 8);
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
    assert!(labels(cx).len() < 20);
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

#[gpui::test]
fn align_item(cx: &mut TestAppContext) {
    let cx = mount("select/align-item", cx);
    assert_eq!(nodes("CheckBox", cx)[0]["toggled"], "True");
    press("tab tab down", cx);
    let trigger = cx.debug_bounds("select-trigger").unwrap();
    let medium = cx.debug_bounds("select-item-medium").unwrap();
    assert!((medium.top() - trigger.top()).abs() < gpui::px(8.));
    press("escape", cx);
    click("checkbox", cx);
    assert_eq!(nodes("CheckBox", cx)[0]["toggled"], "False");
    press("tab down", cx);
    let content = cx.debug_bounds("select-content").unwrap();
    assert!(content.top() >= trigger.bottom());
}

#[gpui::test]
fn invalid(cx: &mut TestAppContext) {
    let cx = mount("select/invalid", cx);
    assert!(cx.debug_bounds("field-error").is_none());
    press("tab tab enter", cx);
    assert!(LOGGED.take().is_empty());
    assert!(cx.debug_bounds("field-error").is_some());
    assert_eq!(focused(cx)["label"], "Shipping method");
    press("down down enter", cx);
    assert_eq!(value(cx), "Express");
    assert!(cx.debug_bounds("field-error").is_none());
    press("tab enter", cx);
    assert_eq!(LOGGED.take(), ["Submitted shipping=express"]);
}

#[gpui::test]
fn form(cx: &mut TestAppContext) {
    let cx = mount("select/form", cx);
    press("tab tab tab tab enter", cx);
    assert!(LOGGED.take().is_empty());
    assert_eq!(focused(cx)["label"], "Country");
    press("down down enter", cx);
    press("tab tab tab enter", cx);
    assert_eq!(
        LOGGED.take(),
        ["Submitted country=br&topics=Design&frequency=Weekly"]
    );
    press("tab enter", cx);
    assert_eq!(nodes("ComboBox", cx)[0]["placeholder"], "Select a country");
}

#[gpui::test]
fn presentation(cx: &mut TestAppContext) {
    let cx = mount("select/presentation", cx);
    assert_eq!(value(cx), "Todo");
    press("tab down", cx);
    let viewport = cx.debug_bounds("select-viewport").unwrap();
    let content = cx.debug_bounds("select-content").unwrap();
    assert_eq!(content.bottom(), viewport.bottom());
    assert_eq!(focused(cx)["label"], "Todo");
    press("down enter", cx);
    assert_eq!((value(cx).as_str(), is_open(cx)), ("In Progress", false));
}

#[gpui::test]
fn controller(cx: &mut TestAppContext) {
    let cx = mount("select/controller", cx);
    assert_eq!(nodes("ComboBox", cx)[0]["label"], "Status");
    assert_eq!(value(cx), "Select a status");
    press("tab tab enter", cx);
    assert_eq!(value(cx), "Done");
    press("tab enter", cx);
    assert_eq!(value(cx), "Select a status");
    press("tab enter", cx);
    assert_eq!(focused(cx)["label"], "Status");
    press("shift-tab shift-tab shift-tab shift-tab enter", cx);
    assert!(is_open(cx));
    press("down enter", cx);
    assert_eq!(LOGGED.take(), ["Closed by item-press, with todo"]);
}

#[gpui::test]
fn controlled(cx: &mut TestAppContext) {
    let cx = mount("select/controlled", cx);
    assert_eq!(value(cx), "Viewer");
    press("tab enter", cx);
    assert_eq!(value(cx), "Editor");
    press("tab enter", cx);
    assert!(is_open(cx));
    press("escape", cx);
    assert!(!is_open(cx));
    press("down", cx);
    // Upstream closes on an item press even when the value change is canceled.
    press("down down enter", cx);
    assert_eq!((value(cx).as_str(), is_open(cx)), ("Editor", false));
    press("down down enter", cx);
    assert_eq!(value(cx), "Admin");
    assert_eq!(
        LOGGED.take(),
        [
            "open: false (escape-key)",
            "open: true (trigger-press)",
            "Only the owner can transfer ownership",
            "open: false (item-press)",
            "open: true (trigger-press)",
            "value: admin (item-press)",
            "open: false (item-press)",
        ]
    );
}

#[gpui::test]
fn modal(cx: &mut TestAppContext) {
    let cx = mount("select/modal", cx);
    assert_eq!(nodes("Group", cx)[0]["label"], "Modal");
    press("tab tab enter", cx);
    press("tab tab down", cx);
    assert!(is_open(cx));
    press("escape tab enter", cx);
    assert_eq!(LOGGED.take(), ["Pressed Save Draft"]);
}

#[gpui::test]
fn placeholder(cx: &mut TestAppContext) {
    let cx = mount("select/placeholder", cx);
    let triggers = nodes("ComboBox", cx);
    assert_eq!(triggers[0]["placeholder"], "Select a size");
    assert!(triggers[1]["placeholder"].is_null() && triggers[1]["value"].is_null());
}

#[gpui::test]
fn options(cx: &mut TestAppContext) {
    let cx = mount("select/options", cx);
    assert_eq!(value(cx), "Medium");
    press("tab down", cx);
    assert_eq!(nodes("Group", cx).len(), 2);
    press("down down enter", cx);
    assert_eq!(value(cx), "Extra small");
}

#[gpui::test]
fn r#loop(cx: &mut TestAppContext) {
    let cx = mount("select/loop", cx);
    press("tab down", cx);
    assert_eq!(focused(cx)["label"], "No priority");
    press("down", cx);
    assert_eq!(focused(cx)["label"], "No priority");
    press("home up", cx);
    assert_eq!(focused(cx)["label"], "Urgent");
}

#[gpui::test]
fn virtual_focus(cx: &mut TestAppContext) {
    let cx = mount("select/virtual-focus", cx);
    press("tab down", cx);
    assert!(is_open(cx));
    assert_eq!(focused(cx)["role"], "ComboBox");
    press("up enter", cx);
    assert_eq!(value(cx), "Low");
}

#[gpui::test]
fn custom_rendering(cx: &mut TestAppContext) {
    let cx = mount("select/custom-rendering", cx);
    assert_eq!(value(cx), "Hollis Grant");
    press("tab down", cx);
    let names = [
        "Hollis Grant",
        "Inès Moreau",
        "Kofi Mensah",
        "Wren Takahashi",
    ];
    assert_eq!(labels(cx), names);
    // Wren is disabled, so the highlight wraps past it.
    press("down down down", cx);
    assert_eq!(focused(cx)["label"], "Hollis Grant");
    press("up enter", cx);
    assert_eq!(value(cx), "Kofi Mensah");
}

#[gpui::test]
fn rtl(cx: &mut TestAppContext) {
    let cx = mount("select/rtl", cx);
    assert_eq!(value(cx), "اختر لغة");
    press("tab down down enter", cx);
    assert_eq!(value(cx), "الإنجليزية");
}

#[gpui::test]
fn image_cropper_basic_selection_is_accessible_and_moves_with_arrow_keys(cx: &mut TestAppContext) {
    assert!(shared::ids().iter().any(|id| id == "image-cropper/basic"));
    let cx = mount("image-cropper/basic", cx);
    let selection = |cx: &mut VisualTestContext| {
        nodes("Slider", cx)
            .into_iter()
            .find(|node| node["label"] == "Photo")
            .expect("named crop selection")
    };
    let initial = selection(cx);
    assert!(initial["value"].as_str().unwrap().contains("pixels"));
    click("image-cropper-viewport", cx);
    assert_eq!(focused(cx)["label"], "Photo");
    press("right", cx);
    let moved = selection(cx);
    assert_ne!(moved["value"], initial["value"]);
    press("left", cx);
    assert_eq!(selection(cx)["value"], initial["value"]);
}

#[gpui::test]
fn image_cropper_basic_changes_ratio_and_saves_pressed_crop(cx: &mut TestAppContext) {
    let cx = mount("image-cropper/basic", cx);
    press("tab down end enter", cx);
    assert_eq!(value(cx), "16:9");
    assert!(cx.debug_bounds("crop-preview").is_none());
    press("tab enter", cx);
    assert!(cx.debug_bounds("crop-preview").is_some());
}

#[gpui::test]
fn image_cropper_aspect_ratio_changes_the_selection_and_can_flip(cx: &mut TestAppContext) {
    let cx = mount("image-cropper/aspect-ratio", cx);
    let crop_value = |cx: &mut VisualTestContext| {
        nodes("Slider", cx)
            .into_iter()
            .find(|node| node["label"] == "Photo")
            .expect("named selection")["value"]
            .clone()
    };
    let initial = crop_value(cx);
    press("tab tab enter", cx);
    let square = crop_value(cx);
    assert_ne!(initial, square);
    let text = square.as_str().unwrap();
    let dimensions: Vec<_> = text.split_whitespace().take(3).collect();
    assert_eq!(dimensions[0], dimensions[2]);
    click("image-cropper-viewport", cx);
    press("shift-right", cx);
    let moved = crop_value(cx);
    assert_ne!(moved, square);
    click("Flip", cx);
    assert_ne!(crop_value(cx), moved);
    assert!(cx.debug_bounds("Flip Vertically").is_some());
}

#[gpui::test]
fn image_cropper_avatar_zooms_and_saves_the_circular_crop(cx: &mut TestAppContext) {
    let cx = mount("image-cropper/avatar", cx);
    press("tab tab", cx);
    assert_eq!(focused(cx)["label"], "Zoom");
    let previous = focused(cx)["value"].clone();
    press("right", cx);
    assert_ne!(focused(cx)["value"], previous);
    assert!(cx.debug_bounds("saved-avatar").is_none());
    press("tab tab enter", cx);
    assert!(cx.debug_bounds("saved-avatar").is_some());
}

#[gpui::test]
fn select_animation_reports_both_transitions(cx: &mut TestAppContext) {
    let cx = mount("select/animation", cx);
    press("tab enter", cx);
    wait(200, cx);
    press("escape", cx);
    wait(200, cx);
    assert_eq!(LOGGED.take(), ["Finished opening", "Finished closing"]);
}
#[gpui::test]
fn select_container_keeps_the_popup_interactive(cx: &mut TestAppContext) {
    let cx = mount("select/container", cx);
    assert_eq!(value(cx), "Inter");
    press("tab enter down enter", cx);
    assert_eq!(value(cx), "Geist");
}
#[gpui::test]
fn select_positioning_exposes_both_controls_and_the_font(cx: &mut TestAppContext) {
    let cx = mount("select/positioning", cx);
    assert_eq!(nodes("ComboBox", cx).len(), 3);
    assert_eq!(nodes("CheckBox", cx).len(), 1);
}

#[gpui::test]
fn collection_and_popup_examples_mount_their_native_views(cx: &mut TestAppContext) {
    let components = [
        "autocomplete",
        "combobox",
        "command",
        "listbox",
        "menu",
        "navigation-menu",
        "popover",
        "tabs",
        "toggle",
        "token-input",
        "tooltip",
        "tree",
        "trigger-menu",
        "waterfall",
    ];
    for id in shared::ids() {
        if !components.contains(&id.split_once('/').unwrap().0) {
            continue;
        }
        let view = mount(&id, cx);
        let tree = view.update(|window, _| window.debug_a11y_tree_json().unwrap());
        let tree: Value = serde_json::from_str(&tree).unwrap();
        assert!(tree["nodes"].as_object().unwrap().len() > 1, "{id}");
        view.update(|window, _| window.remove_window());
    }
}

#[gpui::test]
fn command_popover_runs_an_action_and_closes(cx: &mut TestAppContext) {
    let cx = mount("command/popover", cx);
    press("tab enter", cx);
    assert!(!nodes("ListBox", cx).is_empty());
    press("enter", cx);
    assert!(nodes("ListBox", cx).is_empty());
    assert!(LOGGED.take().iter().any(|line| line == "Ran calendar"));
}

#[gpui::test]
fn command_dialog_clears_the_search_before_escape_dismisses_it(cx: &mut TestAppContext) {
    let cx = mount("command/dialog", cx);
    press("tab ctrl-k", cx);
    assert!(!nodes("ListBox", cx).is_empty());
    press("b i l escape", cx);
    assert!(!nodes("ListBox", cx).is_empty());
    press("escape", cx);
    assert!(nodes("ListBox", cx).is_empty());
}

#[gpui::test]
fn every_layer_nine_demo_mounts(cx: &mut TestAppContext) {
    let mut count = 0;
    for id in shared::ids() {
        if !matches!(
            id.split_once('/').unwrap().0,
            "dialog" | "alert-dialog" | "toast"
        ) {
            continue;
        }
        let demo = mount(&id, cx);
        let tree = demo.update(|window, _| window.debug_a11y_tree_json().unwrap());
        let tree: Value = serde_json::from_str(&tree).unwrap();
        assert!(tree["nodes"].as_object().unwrap().len() > 1, "{id}");
        demo.update(|window, _| window.remove_window());
        count += 1;
    }
    assert_eq!(count, 42);
}

#[gpui::test]
fn dialog_share_closes_with_escape(cx: &mut TestAppContext) {
    let demo = mount("dialog/basic", cx);
    press("tab enter", demo);
    assert!(!nodes("Dialog", demo).is_empty());
    press("escape", demo);
    assert!(nodes("Dialog", demo).is_empty());
}

#[gpui::test]
fn alert_dialog_initial_focus_is_cancel(cx: &mut TestAppContext) {
    let demo = mount("alert-dialog/basic", cx);
    press("tab enter", demo);
    assert!(!nodes("AlertDialog", demo).is_empty());
    assert_eq!(focused(demo)["label"], "Cancel");
    press("enter", demo);
    assert!(nodes("AlertDialog", demo).is_empty());
}

#[gpui::test]
fn alert_dialog_async_demo_announces_failure_and_retries(cx: &mut TestAppContext) {
    let demo = mount("alert-dialog/async-action", cx);
    press("tab enter tab enter", demo);
    wait(1200, demo);
    assert!(!nodes("AlertDialog", demo).is_empty());
    assert_eq!(
        nodes("Alert", demo)[0]["label"],
        "Couldn't delete the project."
    );
    press("enter", demo);
    wait(1200, demo);
    assert!(nodes("AlertDialog", demo).is_empty());
}

#[gpui::test]
fn toast_demo_undoes_the_event(cx: &mut TestAppContext) {
    let demo = mount("toast/demo", cx);
    press("tab enter", demo);
    click("toast-action", demo);
    assert!(LOGGED.take().iter().any(|line| line == "Event removed"));
}

#[gpui::test]
fn dialog_form_reports_the_submitter(cx: &mut TestAppContext) {
    let demo = mount("dialog/form", cx);
    press("tab enter", demo);
    assert!(!nodes("Dialog", demo).is_empty());
    press("tab tab enter", demo);
    assert!(nodes("Dialog", demo).is_empty());
    assert!(
        LOGGED
            .take()
            .iter()
            .any(|line| line == "Submitted: published")
    );
}

#[gpui::test]
fn dialog_dirty_form_announces_discard_and_reopens_with_a_blank_draft(cx: &mut TestAppContext) {
    let demo = mount("dialog/dirty-form", cx);
    click("dialog-trigger", demo);
    press("d r a f t escape", demo);
    assert!(!nodes("Dialog", demo).is_empty());
    assert_eq!(nodes("Alert", demo)[0]["label"], "Discard your changes?");
    press("tab enter", demo);
    assert!(nodes("Alert", demo).is_empty());
    assert_eq!(focused(demo)["role"], "MultilineTextInput");
    assert_eq!(focused(demo)["value"], "draft");
    press("escape tab tab enter", demo);
    assert!(nodes("Dialog", demo).is_empty());
    click("dialog-trigger", demo);
    assert_eq!(focused(demo)["role"], "MultilineTextInput");
    assert_ne!(focused(demo)["value"], "draft");
    press("escape", demo);
    assert!(nodes("Dialog", demo).is_empty());
}

#[gpui::test]
fn alert_dialog_queue_presents_questions_in_order(cx: &mut TestAppContext) {
    let demo = mount("alert-dialog/queue", cx);
    press("tab enter", demo);
    assert_eq!(nodes("AlertDialog", demo)[0]["label"], "Archive Acme?");
    press("escape", demo);
    assert_eq!(nodes("AlertDialog", demo)[0]["label"], "Archive Globex?");
    press("tab enter", demo);
    assert!(nodes("AlertDialog", demo).is_empty());
    assert_eq!(LOGGED.take(), ["Acme: canceled", "Globex: confirmed"]);
}

#[gpui::test]
fn alert_dialog_shared_host_returns_the_answer(cx: &mut TestAppContext) {
    let demo = mount("alert-dialog/confirm-anywhere", cx);
    press("tab enter", demo);
    assert_eq!(
        nodes("AlertDialog", demo)[0]["label"],
        "Archive this project?"
    );
    press("tab enter", demo);
    assert!(nodes("AlertDialog", demo).is_empty());
    assert_eq!(LOGGED.take(), ["Archived the project"]);
}

#[gpui::test]
fn toast_overlay_host_confirms_and_keeps_a_neighbor_focused(cx: &mut TestAppContext) {
    let demo = mount("toast/overlay-host", cx);
    press("tab tab enter", demo);
    assert_eq!(nodes("AlertDialog", demo)[0]["label"], "Delete Acme?");
    press("tab enter", demo);
    assert!(nodes("AlertDialog", demo).is_empty());
    assert_eq!(focused(demo)["label"], "Delete Globex");
    assert!(
        nodes("Region", demo)
            .iter()
            .any(|region| region["label"] == "Notifications")
    );
}

#[gpui::test]
fn every_drawer_demo_mounts_and_opens(cx: &mut TestAppContext) {
    let mut count = 0;
    for id in shared::ids()
        .into_iter()
        .filter(|id| id.starts_with("drawer/"))
    {
        let demo = mount(&id, cx);
        let keys = if id == "drawer/non-modal" {
            "tab tab tab tab tab tab enter"
        } else {
            "tab enter"
        };
        press(keys, demo);
        assert_eq!(nodes("Dialog", demo).len(), 1, "{id}");
        if id == "drawer/non-modal" {
            assert_eq!(
                nodes("Dialog", demo)[0]["description"],
                "12 min walk. Pick another place behind the sheet."
            );
        }
        press("escape", demo);
        assert!(nodes("Dialog", demo).is_empty(), "{id}");
        if id == "drawer/action-sheet" {
            assert!(LOGGED.take().iter().any(|line| line == "Canceled"));
        }
        demo.update(|window, _| window.remove_window());
        count += 1;
    }
    assert_eq!(count, 9);
}

#[gpui::test]
fn drawer_action_sheet_logs_a_chosen_value(cx: &mut TestAppContext) {
    let demo = mount("drawer/action-sheet", cx);
    press("tab enter", demo);
    if focused(demo)["label"] != "Share" {
        press("tab", demo);
    }
    assert_eq!(focused(demo)["label"], "Share");
    press("enter", demo);
    assert!(nodes("Dialog", demo).is_empty());
    assert!(LOGGED.take().iter().any(|line| line == "Chose share"));
}
