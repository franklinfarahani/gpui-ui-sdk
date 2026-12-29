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

/// Stateful GPUI buttons activate on release. simulate_keystrokes sends only key-down.
pub(crate) fn complete_key(key: &'static str, view: &mut VisualTestContext) {
    press(key, view);
    view.simulate_event(gpui::KeyUpEvent {
        keystroke: gpui::Keystroke::parse(key).unwrap(),
    });
    gpui_ui_sdk::testing::settle(view);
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

#[track_caller]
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
fn registered_demos_mount_and_survive_a_stage_refresh(cx: &mut TestAppContext) {
    let mut seen = std::collections::HashSet::new();
    for id in shared::ids() {
        assert!(seen.insert(id.clone()), "duplicate demo {id}");
        let view = mount(&id, cx);
        for pass in ["mount", "refresh"] {
            if pass == "refresh" {
                view.update(|window, _| window.refresh());
                view.run_until_parked();
            }
            let tree = view.update(|window, _| window.debug_a11y_tree_json().unwrap());
            let tree: Value = serde_json::from_str(&tree).unwrap();
            let root = tree["root"].as_str().unwrap();
            assert_eq!(tree["nodes"][root]["aria"]["label"], id, "{id} at {pass}");
        }
        view.update(|window, _| window.remove_window());
        view.run_until_parked();
    }
    assert!(!seen.is_empty());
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
    cx.executor().advance_clock(Duration::from_millis(500));
    cx.run_until_parked();
    assert!(
        nodes("Status", cx)
            .iter()
            .any(|node| node["label"] == "4 countries found")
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
    let groups = nodes("Group", cx);
    assert_eq!(groups.len(), 2);
    assert_eq!(groups[0]["label"], "Common");
    assert_eq!(groups[1]["label"], "Extended");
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
    let preview = cx.debug_bounds("crop-preview").unwrap();
    let result = cx.debug_bounds("crop-result").unwrap();
    assert_eq!(preview, result);
    let image = cx.debug_bounds("crop-preview-image").unwrap();
    assert!(image.left() >= result.left() && image.right() <= result.right());
    assert!(image.top() >= result.top() && image.bottom() <= result.bottom());
    assert_eq!(f32::from(image.size.height), 112.);
    assert_eq!(f32::from(result.size.height), 112.);
    assert!(
        nodes("Image", cx)
            .iter()
            .any(|node| node["label"] == "Your crop")
    );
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
    assert_eq!(focused(cx)["label"], "Square");
    assert_eq!(focused(cx)["toggled"], "True");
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
    assert!(
        nodes("Image", cx)
            .iter()
            .any(|node| node["label"] == "Your new avatar")
    );
}

#[gpui::test]
fn select_animation_reports_both_transitions(cx: &mut TestAppContext) {
    let cx = mount("select/animation", cx);
    press("tab enter", cx);
    wait(100, cx);
    assert!(LOGGED.take().is_empty());
    wait(60, cx);
    assert_eq!(LOGGED.take(), ["Finished opening"]);
    press("escape", cx);
    wait(100, cx);
    assert!(LOGGED.take().is_empty());
    assert!(cx.debug_bounds("select-content").is_some());
    wait(60, cx);
    assert_eq!(LOGGED.take(), ["Finished closing"]);
    assert!(cx.debug_bounds("select-content").is_none());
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
fn command_matching_keeps_the_original_labels_and_follows_guide_sections(cx: &mut TestAppContext) {
    let view = mount("command/highlight", cx);
    press("tab", view);
    assert_eq!(focused(view)["label"], "Search commands");
    assert_eq!(focused(view)["placeholder"], "Try “prf” or “emo”…");
    press("p r f", view);
    assert_eq!(labels(view), ["Profile"]);
    press("escape e m o", view);
    assert_eq!(labels(view), ["Search Emoji"]);
    press("escape down down", view);
    assert_eq!(selected_options(view), ["Profile"]);

    let view = mount("command/custom-rendering", cx);
    press("tab", view);
    assert_eq!(focused(view)["label"], "Search docs");
    assert_eq!(focused(view)["placeholder"], "Search docs…");
    assert_eq!(labels(view), ["Composition", "Installation", "Styling"]);
    press("s t y enter", view);
    assert_eq!(LOGGED.take(), ["#styling"]);
    press("escape i n s enter", view);
    assert_eq!(LOGGED.take(), ["#installation"]);
}

#[gpui::test]
fn command_arabic_search_keeps_the_authored_labels(cx: &mut TestAppContext) {
    let view = mount("command/rtl", cx);
    press("tab", view);
    assert_eq!(focused(view)["label"], "ابحث عن أمر");
    assert_eq!(focused(view)["placeholder"], "ابحث…");
    assert_eq!(
        labels(view),
        ["التقويم", "البحث", "الإعدادات", "الملف الشخصي"]
    );
    view.simulate_input("البح");
    view.run_until_parked();
    assert_eq!(selected_options(view), ["البحث"]);
    press("escape", view);
    assert_eq!(labels(view).len(), 4);
    view.simulate_input("ززز");
    view.run_until_parked();
    assert!(labels(view).is_empty());
    assert!(
        nodes("Label", view)
            .iter()
            .any(|label| label["label"] == "لا توجد نتائج.")
    );
}

#[gpui::test]
fn command_filter_switches_live_between_fuzzy_words_and_keyword_search(cx: &mut TestAppContext) {
    let view = mount("command/filter", cx);
    press("tab tab", view);
    assert_eq!(focused(view)["label"], "Search commands");
    assert_eq!(
        focused(view)["placeholder"],
        "Try “nf”, “zo in” or “smiley”"
    );
    press("n f", view);
    assert_eq!(labels(view), ["New file", "New folder"]);
    press("shift-tab down end enter", view);
    assert_eq!(value(view), "Words");
    assert!(labels(view).is_empty());
    press("tab ctrl-a", view);
    view.simulate_input("zo in");
    view.run_until_parked();
    assert_eq!(labels(view), ["Zoom in"]);
    press("shift-tab down home down enter", view);
    assert_eq!(value(view), "Contains");
    press("tab ctrl-a", view);
    view.simulate_input("smiley");
    view.run_until_parked();
    assert_eq!(labels(view), ["Search emoji"]);
}

#[gpui::test]
fn command_issues_debounce_and_abort_stale_requests(cx: &mut TestAppContext) {
    let view = mount("command/async", cx);
    press("tab", view);
    assert_eq!(focused(view)["label"], "Search issues");
    assert_eq!(focused(view)["placeholder"], "Search issues…");
    let status = |view: &mut VisualTestContext| {
        assert!(!nodes("Status", view).is_empty());
        nodes("Label", view)
            .into_iter()
            .find_map(|label| {
                let text = label["label"].as_str()?;
                (text == "Searching…" || text.ends_with(" issue") || text.ends_with(" issues"))
                    .then(|| text.to_owned())
            })
            .expect("visible issue count or searching message")
    };
    assert_eq!(status(view), "Searching…");
    wait(399, view);
    assert!(labels(view).is_empty());
    wait(1, view);
    let all = labels(view);
    assert_eq!(
        all,
        [
            "Fix login redirect",
            "Dark mode flicker",
            "Add billing page",
            "Search is slow",
            "Update dependencies",
            "Crash on upload",
            "Export to CSV",
            "Keyboard shortcuts help"
        ]
    );
    assert_eq!(status(view), "8 issues");
    assert!(
        view.debug_bounds("issues-status").unwrap().bottom()
            <= view.debug_bounds("issues-list").unwrap().top()
    );
    view.simulate_input("login");
    view.run_until_parked();
    wait(250, view);
    wait(130, view);
    press("shift-home", view);
    view.simulate_input("  cSv ");
    view.run_until_parked();
    assert_eq!(focused(view)["value"], "  cSv ");
    wait(250, view);
    wait(399, view);
    assert_eq!(labels(view), all);
    assert_eq!(status(view), "Searching…");
    wait(1, view);
    assert_eq!(labels(view), ["Export to CSV"]);
    assert_eq!(status(view), "1 issue");
    press("escape z z z", view);
    wait(250, view);
    wait(400, view);
    assert_eq!(status(view), "0 issues");
    assert!(labels(view).is_empty());
    assert!(
        nodes("Label", view)
            .iter()
            .any(|label| label["label"] == "No issues match “zzz”.")
    );
}

#[gpui::test]
fn command_pending_rows_run_independently_and_retry(cx: &mut TestAppContext) {
    let view = mount("command/pending", cx);
    press("tab", view);
    assert_eq!(focused(view)["label"], "Search actions");
    assert_eq!(focused(view)["placeholder"], "Search actions…");
    press("enter enter", view);
    assert_eq!(selected_options(view), ["Deploy to production"]);
    press("down enter enter", view);
    wait(599, view);
    assert!(LOGGED.take().is_empty());
    wait(1, view);
    assert_eq!(LOGGED.take(), ["Couldn't sync: offline"]);
    assert!(view.debug_bounds("retry-sync").is_some());
    press("enter", view);
    assert!(view.debug_bounds("retry-sync").is_none());
    wait(599, view);
    assert!(LOGGED.take().is_empty());
    wait(1, view);
    let mut logged = LOGGED.take();
    logged.sort();
    assert_eq!(logged, ["Couldn't sync: offline", "Deployed to production"]);
}

#[gpui::test]
fn command_virtualized_reveals_the_final_row_and_refilters(cx: &mut TestAppContext) {
    let view = mount("command/virtualized", cx);
    press("tab", view);
    assert_eq!(focused(view)["label"], "Search 10,000 commands");
    assert_eq!(focused(view)["placeholder"], "Search 10,000 commands…");
    assert_eq!(selected_options(view), ["Command 1"]);
    assert!(labels(view).len() <= 16);
    press("end", view);
    gpui_ui_sdk::testing::settle(view);
    let mounted = nodes("ListBoxOption", view);
    assert!(mounted.len() <= 16);
    let last = mounted.iter().find(|row| row["selected"] == true).unwrap();
    assert_eq!(last["label"], "Command 10000");
    assert_eq!(last["position_in_set"], 10000);
    assert_eq!(last["size_of_set"], 10000);
    view.simulate_input("9999");
    gpui_ui_sdk::testing::settle(view);
    assert_eq!(labels(view), ["Command 9999"]);
    assert_eq!(selected_options(view), ["Command 9999"]);
    press("escape", view);
    gpui_ui_sdk::testing::settle(view);
    assert_eq!(selected_options(view), ["Command 1"]);
}

#[gpui::test]
fn command_controlled_accepts_keyboard_changes_and_reports_reasons(cx: &mut TestAppContext) {
    let view = mount("command/controlled", cx);
    press("tab", view);
    assert_eq!(selected_options(view), ["Dark"]);
    assert_eq!(focused(view)["label"], "Search themes");
    assert_eq!(focused(view)["placeholder"], "Search themes…");
    assert!(LOGGED.take().is_empty());
    press("down enter", view);
    assert_eq!(
        LOGGED.take(),
        ["Highlighted system (list-navigation)", "Ran system"]
    );
    press("l i", view);
    assert_eq!(selected_options(view), ["Light"]);
    assert_eq!(focused(view)["value"], "li");
    assert_eq!(
        LOGGED.take(),
        [
            "Query “l” (input-change)",
            "Highlighted light (input-change)",
            "Query “li” (input-change)"
        ]
    );
    press("escape backspace", view);
    assert_eq!(selected_options(view), ["Change theme…"]);
    assert_eq!(
        LOGGED.take(),
        [
            "Query “” (escape-key)",
            "Pages [] (back)",
            "Highlighted theme (back)"
        ]
    );
    press("enter", view);
    assert_eq!(selected_options(view), ["Light"]);
    assert_eq!(
        LOGGED.take(),
        [
            "Pages [theme] (item-press)",
            "Highlighted light (item-press)"
        ]
    );
    press("backspace t h enter", view);
    assert_eq!(selected_options(view), ["Light"]);
    LOGGED.take();
    press("backspace", view);
    assert_eq!(focused(view)["value"], "th");
    assert_eq!(selected_options(view), ["Change theme…"]);
    assert_eq!(
        LOGGED.take(),
        [
            "Pages [] (back)",
            "Query “th” (back)",
            "Highlighted theme (back)"
        ]
    );
}

#[gpui::test]
fn command_pages_restore_queries_and_offer_a_back_action(cx: &mut TestAppContext) {
    let view = mount("command/pages", cx);
    press("tab", view);
    assert_eq!(focused(view)["placeholder"], "What do you need?");
    assert_eq!(labels(view), ["Change theme…", "Switch team…"]);
    press("t e a m enter", view);
    assert_eq!(
        focused(view)["placeholder"],
        "Search… (Backspace to go back)"
    );
    assert_eq!(
        labels(view),
        ["Design", "Engineering", "Marketing", "Go back"]
    );
    press("end enter", view);
    assert_eq!(focused(view)["value"], "team");
    assert_eq!(labels(view), ["Switch team…"]);
    press("escape enter", view);
    assert_eq!(labels(view), ["Light", "Dark", "System", "Go back"]);
    press("backspace", view);
    assert_eq!(focused(view)["placeholder"], "What do you need?");
    assert!(LOGGED.take().is_empty());
}

#[gpui::test]
fn command_data_preserves_language_keys_and_hidden_shortcuts(cx: &mut TestAppContext) {
    let view = mount("command/data", cx);
    press("tab", view);
    assert_eq!(focused(view)["placeholder"], "Type a command…");
    assert_eq!(
        view.debug_bounds("command-separator").unwrap().size.height,
        gpui::px(1.)
    );
    assert!(nodes("Splitter", view).is_empty());
    press("s t a r t", view);
    assert_eq!(labels(view), ["Go home"]);
    assert!(view.debug_bounds("command-separator").is_none());
    assert!(nodes("Splitter", view).is_empty());
    press("escape l a n g enter", view);
    assert_eq!(labels(view), ["English", "Français", "Deutsch", "日本語"]);
    press("end enter", view);
    let inbox = command_demo_shortcut(view, "cmd-i", "ctrl-i");
    press(inbox, view);
    assert_eq!(LOGGED.take(), ["Ran 日本語", "Ran inbox"]);
}

#[gpui::test]
fn command_demo_filters_and_restores_the_groups(cx: &mut TestAppContext) {
    let view = mount("command/demo", cx);
    press("tab", view);
    let input = focused(view);
    assert_eq!(input["label"], "Search commands");
    assert_eq!(input["placeholder"], "Type a command or search…");
    let all = labels(view);
    assert_eq!(
        all,
        [
            "Calendar",
            "Search Emoji",
            "Calculator",
            "Profile",
            "Billing",
            "Settings"
        ]
    );
    press("b i l", view);
    assert_eq!(labels(view), ["Billing"]);
    press("escape", view);
    assert_eq!(labels(view), all);
    assert_eq!(focused(view)["label"], "Search commands");
}

#[gpui::test]
fn command_popover_runs_an_action_and_closes(cx: &mut TestAppContext) {
    let cx = mount("command/popover", cx);
    press("tab enter", cx);
    let input = focused(cx);
    assert_eq!(input["label"], "Search actions");
    assert_eq!(input["placeholder"], "Search actions…");
    press("enter", cx);
    assert!(nodes("ListBox", cx).is_empty());
    assert!(LOGGED.take().iter().any(|line| line == "Ran calendar"));
}

#[gpui::test]
fn command_dialog_clears_the_search_before_escape_dismisses_it(cx: &mut TestAppContext) {
    let cx = mount("command/dialog", cx);
    let shortcut = command_demo_shortcut(cx, "cmd-k", "ctrl-k");
    press(shortcut, cx);
    let input = focused(cx);
    assert_eq!(input["label"], "Search commands");
    assert_eq!(input["placeholder"], "Type a command or search…");
    let all = labels(cx);
    assert!(all.iter().any(|label| label == "Billing"));
    press("b i l", cx);
    assert_eq!(labels(cx), ["Billing"]);
    press("escape", cx);
    assert_eq!(labels(cx), all);
    press("escape", cx);
    assert!(nodes("ListBox", cx).is_empty());
    press(shortcut, cx);
    press("b i l enter", cx);
    assert!(nodes("ListBox", cx).is_empty());
    assert!(LOGGED.take().iter().any(|line| line == "Ran billing"));
}

fn command_demo_shortcut<'a>(
    cx: &mut VisualTestContext,
    apple: &'a str,
    other: &'a str,
) -> &'a str {
    cx.update(|_, cx| {
        if gpui_ui_sdk::platform::is_apple(cx) {
            apple
        } else {
            other
        }
    })
}

#[gpui::test]
fn command_shortcuts_runs_a_filtered_out_command(cx: &mut TestAppContext) {
    let view = mount("command/shortcuts", cx);
    press("tab", view);
    let input = focused(view);
    assert_eq!(input["label"], "Search settings");
    assert_eq!(input["placeholder"], "Search settings…");
    press("b i l", view);
    assert_eq!(labels(view), ["Billing"]);
    let shortcut = command_demo_shortcut(view, "cmd-p", "ctrl-p");
    press(shortcut, view);
    assert_eq!(labels(view), ["Billing"]);
    assert!(LOGGED.take().iter().any(|line| line == "Ran profile"));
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
fn toast_action_demo_reports_the_cancel_callback_and_dismissal(cx: &mut TestAppContext) {
    let demo = mount("toast/action", cx);
    press("tab enter", demo);
    click("toast-close", demo);
    assert_eq!(LOGGED.take(), ["Kept archived", "Closed (close-press)"]);
}

#[gpui::test]
fn toast_shortcut_demo_labels_its_landmark_and_restores_focus(cx: &mut TestAppContext) {
    let demo = mount("toast/shortcut", cx);
    press("tab enter", demo);
    assert!(
        nodes("Region", demo)
            .iter()
            .any(|node| node["label"] == "Alerts")
    );
    press("alt-t", demo);
    assert_eq!(focused(demo)["label"], "Message sent");
    press("escape", demo);
    assert_eq!(focused(demo)["label"], "Send Message");
}

#[gpui::test]
fn toast_async_action_demo_holds_undo_open_until_the_restore_finishes(cx: &mut TestAppContext) {
    let demo = mount("toast/async-action", cx);
    press("tab enter", demo);
    click("toast-action", demo);
    assert!(
        nodes("Label", demo)
            .iter()
            .any(|node| node["label"] == "Restoring…")
    );
    assert!(LOGGED.take().is_empty());
    wait(1_500, demo);
    assert_eq!(LOGGED.take(), ["Q3 report.pdf restored"]);
    assert!(
        !nodes("Label", demo)
            .iter()
            .any(|node| node["label"] == "Restoring…")
    );
}

#[gpui::test]
fn toast_types_demo_updates_loading_after_two_seconds(cx: &mut TestAppContext) {
    let demo = mount("toast/types", cx);
    press("tab tab tab tab tab tab enter", demo);
    let shown = |demo: &mut VisualTestContext| {
        nodes("Group", demo)
            .iter()
            .any(|node| node["label"] == "Uploading photos…")
    };
    assert!(shown(demo));
    wait(1_999, demo);
    assert!(shown(demo));
    wait(1, demo);
    assert!(
        nodes("Group", demo)
            .iter()
            .any(|node| node["label"] == "Photos uploaded")
    );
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

#[gpui::test]
fn mute_button_toggles_with_enter_space_and_click(cx: &mut TestAppContext) {
    let cx = mount("core/mute-button", cx);
    assert_eq!(nodes("Button", cx)[0]["label"], "Mute");
    assert_eq!(nodes("Button", cx)[0]["toggled"], "False");
    press("tab enter", cx);
    assert_eq!(focused(cx)["toggled"], "True");
    cx.simulate_event(gpui::KeyDownEvent {
        keystroke: gpui::Keystroke::parse("enter").unwrap(),
        is_held: true,
        prefer_character_input: false,
    });
    cx.run_until_parked();
    assert_eq!(focused(cx)["toggled"], "True");
    press("space", cx);
    assert_eq!(focused(cx)["toggled"], "True");
    cx.simulate_event(gpui::KeyUpEvent {
        keystroke: gpui::Keystroke::parse("space").unwrap(),
    });
    cx.run_until_parked();
    assert_eq!(focused(cx)["toggled"], "False");
    click("mute-button", cx);
    assert_eq!(nodes("Button", cx)[0]["toggled"], "True");
}

#[gpui::test]
fn platform_page_stepper_reverses_arrow_direction(cx: &mut TestAppContext) {
    let cx = mount("core/page-stepper", cx);
    assert_eq!(nodes("SpinButton", cx)[0]["label"], "Page");
    press("tab tab right", cx);
    assert_eq!(focused(cx)["role"], "SpinButton");
    assert_eq!(focused(cx)["numeric_value"], 2.0);
    press("shift-tab space", cx);
    cx.simulate_event(gpui::KeyUpEvent {
        keystroke: gpui::Keystroke::parse("space").unwrap(),
    });
    press("tab left", cx);
    assert_eq!(focused(cx)["numeric_value"], 3.0);
}

#[gpui::test]
fn platform_bold_shortcut_works_in_note(cx: &mut TestAppContext) {
    let cx = mount("core/bold-shortcut", cx);
    cx.update(|_, cx| {
        gpui_ui_sdk::platform::set_platform(cx, gpui_ui_sdk::platform::ShortcutPlatform::Other);
    });
    press("tab tab ctrl-b", cx);
    assert_eq!(nodes("Button", cx)[0]["toggled"], "True");
    press("ctrl-b", cx);
    assert_eq!(nodes("Button", cx)[0]["toggled"], "False");
}

#[gpui::test]
fn platform_copy_publishes_a_polite_announcement(cx: &mut TestAppContext) {
    let cx = mount("behaviors/announce", cx);
    assert_eq!(nodes("Status", cx)[0]["label"], "");
    press("tab enter", cx);
    wait(100, cx);
    assert_eq!(nodes("Status", cx)[0]["label"], "Copied");
}

#[gpui::test]
fn platform_position_map_opens_and_dismisses_pin(cx: &mut TestAppContext) {
    let cx = mount("behaviors/position", cx);
    assert!(cx.debug_bounds("pin-card").is_none());
    click("pin-map", cx);
    assert!(cx.debug_bounds("pin-card").is_some());
    press("escape", cx);
    assert!(cx.debug_bounds("pin-card").is_none());
    assert_eq!(focused(cx)["label"], "Map, press to drop a pin");
}

#[gpui::test]
fn platform_modal_layer_keeps_player_usable(cx: &mut TestAppContext) {
    let cx = mount("behaviors/layer-modal", cx);
    press("tab tab enter", cx);
    assert!(cx.debug_bounds("timer-panel").is_some());
    press("escape", cx);
    assert!(cx.debug_bounds("timer-panel").is_none());
    assert!(
        LOGGED
            .take()
            .iter()
            .any(|message| message == "Dismissed by escape-key")
    );
}

#[gpui::test]
fn platform_chart_follows_keyboard_day(cx: &mut TestAppContext) {
    let cx = mount("behaviors/position-chart", cx);
    press("tab end", cx);
    assert_eq!(focused(cx)["numeric_value"], 7.0);
    assert_eq!(focused(cx)["value"], "Sunday, 1,580 visitors");
    let sunday = cx.debug_bounds("visitors-tooltip").unwrap();
    press("home", cx);
    assert_eq!(focused(cx)["numeric_value"], 1.0);
    assert_eq!(focused(cx)["value"], "Monday, 820 visitors");
    assert!(cx.debug_bounds("visitors-tooltip").unwrap().origin.x < sunday.origin.x);
}

#[gpui::test]
fn platform_order_layer_dismissal_restores_its_opener(cx: &mut TestAppContext) {
    let cx = mount("behaviors/layer-details", cx);
    click("order-1048", cx);
    assert!(cx.debug_bounds("order-details").is_some());
    click("ship-order", cx);
    assert!(cx.debug_bounds("order-details").is_some());
    assert_eq!(nodes("Dialog", cx)[0]["label"], "Order #1048, Shipped");
    press("escape", cx);
    assert!(cx.debug_bounds("order-details").is_none());
    assert!(
        focused(cx)["label"]
            .as_str()
            .unwrap_or_default()
            .contains("1048")
    );
}

#[gpui::test]
fn platform_share_escape_closes_menu_before_its_layer(cx: &mut TestAppContext) {
    let cx = mount("behaviors/layer", cx);
    click("share-trigger", cx);
    assert!(cx.debug_bounds("share-panel").is_some());
    click("menu-trigger-0", cx);
    assert!(!nodes("Menu", cx).is_empty());
    press("escape", cx);
    assert!(nodes("Menu", cx).is_empty());
    assert!(cx.debug_bounds("share-panel").is_some());
    press("escape", cx);
    assert!(cx.debug_bounds("share-panel").is_none());
    assert_eq!(focused(cx)["label"], "Share");
}

#[gpui::test]
fn platform_position_options_starts_above_the_trigger(cx: &mut TestAppContext) {
    let cx = mount("behaviors/position-options", cx);
    let target = cx.debug_bounds("position-options-target").unwrap();
    let hint = cx.debug_bounds("position-options-hint").unwrap();
    assert!(hint.bottom() <= target.origin.y);
    click("position-options-target", cx);
    assert!(cx.debug_bounds("position-options-hint").is_none());
}

#[gpui::test]
fn platform_mentions_filters_and_inserts_into_the_reply(cx: &mut TestAppContext) {
    let cx = mount("behaviors/position-mentions", cx);
    press("tab", cx);
    cx.simulate_input("@m");
    cx.run_until_parked();
    let before = cx.debug_bounds("mention-people").unwrap();
    cx.simulate_input("ay");
    cx.run_until_parked();
    assert_eq!(
        cx.debug_bounds("mention-people").unwrap().origin.x,
        before.origin.x
    );
    let options = nodes("ListBoxOption", cx);
    assert_eq!(options.len(), 1, "{options:?}");
    assert_eq!(options[0]["label"], "Maya");
    press("down enter", cx);
    let editor = focused(cx);
    assert!(
        editor["value"]
            .as_str()
            .unwrap_or_default()
            .starts_with("@Maya"),
        "{editor:?}"
    );
}

#[gpui::test]
fn platform_notifications_escape_reaches_the_item_menu_before_the_panel(cx: &mut TestAppContext) {
    let cx = mount("behaviors/layer-stack", cx);
    click("notification-bell", cx);
    assert!(cx.debug_bounds("notifications-panel").is_some());
    click("notification-row-options-0", cx);
    assert!(!nodes("Menu", cx).is_empty());
    press("escape", cx);
    assert!(nodes("Menu", cx).is_empty());
    assert!(cx.debug_bounds("notifications-panel").is_some());
    press("escape", cx);
    assert!(cx.debug_bounds("notifications-panel").is_none());
}

#[gpui::test]
fn platform_support_chat_stays_mounted_above_dialog(cx: &mut TestAppContext) {
    let cx = mount("behaviors/layer-support", cx);
    click("support-delete-workspace", cx);
    assert!(!nodes("Dialog", cx).is_empty());
    assert!(
        nodes("Log", cx)
            .iter()
            .any(|log| log["label"] == "Messages")
    );
    press("escape", cx);
    assert!(nodes("Dialog", cx).is_empty());
    assert!(
        LOGGED
            .take()
            .iter()
            .any(|message| message == "Dismissed by escape-key")
    );
}

#[gpui::test]
fn platform_selection_toolbar_follows_text_selection_and_returns_focus(cx: &mut TestAppContext) {
    let cx = mount("behaviors/position-selection", cx);
    assert!(cx.debug_bounds("format-selection").is_none());
    press("tab shift-right shift-right", cx);
    assert!(cx.debug_bounds("format-selection").is_some());
    press("alt-f10", cx);
    assert_eq!(focused(cx)["label"], "Bold");
    press("right", cx);
    assert_eq!(focused(cx)["label"], "Italic");
    press("escape", cx);
    assert!(cx.debug_bounds("format-selection").is_none());
    assert_eq!(focused(cx)["label"], "Weekend trip notes");
}

#[gpui::test]
fn storage_demo_saves_and_clears_the_selected_session_note(cx: &mut TestAppContext) {
    let cx = mount("behaviors/storage", cx);
    press("tab right tab", cx);
    assert_eq!(focused(cx)["label"], "Note");
    cx.simulate_input("Buy milk");
    cx.run_until_parked();
    let storage = gpui_ui_sdk::storage::create_session_storage("ui-sdk-note");
    cx.update(|_, cx| assert_eq!(storage.get(cx).as_deref(), Some("Buy milk")));
    click("clear-storage-note", cx);
    cx.update(|_, cx| assert_eq!(storage.get(cx), None));
}

#[gpui::test]
fn input_hints_describe_each_layout_without_submitting_on_enter(cx: &mut TestAppContext) {
    let cx = mount("behaviors/input-hints", cx);
    for (label, description) in [
        ("Email", "Email keys · Return says next or ›"),
        ("Phone", "Phone pad with + * #"),
        ("Verification code", "Number pad"),
        ("Search", "Search keys · Return says search or →"),
        ("Message", "Letter keys · Return says send or ↑"),
    ] {
        press("tab", cx);
        let field = focused(cx);
        assert_eq!(field["label"], label);
        assert_eq!(field["description"], description);
        cx.simulate_input("test");
        press("enter", cx);
        let field = focused(cx);
        assert_eq!(field["label"], label);
        assert_eq!(field["value"], "test");
    }
}

#[gpui::test]
fn input_hints_code_rejects_an_incomplete_code_and_accepts_six_digits(cx: &mut TestAppContext) {
    let cx = mount("behaviors/input-hints-code", cx);
    press("tab", cx);
    assert_eq!(focused(cx)["label"], "Phone number");
    cx.simulate_input("5550142");
    press("enter", cx);
    settle_recovery(cx);
    assert_eq!(focused(cx)["label"], "Verification code");
    cx.simulate_input("123");
    press("enter", cx);
    assert!(
        nodes("Status", cx)
            .iter()
            .any(|node| node["label"] == "Enter the 6 digits from the message.")
    );
    assert_eq!(focused(cx)["label"], "Verification code");
    cx.simulate_input("4567");
    cx.run_until_parked();
    assert_eq!(focused(cx)["value"], "123456");
    press("enter", cx);
    settle_recovery(cx);
    assert_eq!(focused(cx)["label"], "You're signed in");
    press("tab enter", cx);
    settle_recovery(cx);
    assert_eq!(focused(cx)["label"], "Phone number");
    assert!(focused(cx)["value"].as_str().unwrap_or_default().is_empty());
}

#[gpui::test]
fn input_hints_code_preserves_the_phone_and_limits_an_edit_in_place(cx: &mut TestAppContext) {
    let cx = mount("behaviors/input-hints-code", cx);
    press("tab", cx);
    cx.simulate_input("555 0142");
    press("enter", cx);
    settle_recovery(cx);
    cx.simulate_input("123a56");
    press("enter", cx);
    assert_eq!(focused(cx)["label"], "Verification code");
    assert!(
        nodes("Status", cx)
            .iter()
            .any(|node| node["label"] == "Enter the 6 digits from the message.")
    );
    press("home right right right shift-right", cx);
    cx.simulate_input("478");
    cx.run_until_parked();
    assert_eq!(focused(cx)["value"], "123456");
    assert!(
        nodes("Status", cx)
            .iter()
            .all(|node| node["label"] != "Enter the 6 digits from the message.")
    );
    press("backspace", cx);
    assert!(
        focused(cx)["description"]
            .as_str()
            .unwrap()
            .contains("Enter the 6 digits from the message.")
    );
    press("tab tab enter", cx);
    settle_recovery(cx);
    assert_eq!(focused(cx)["label"], "Phone number");
    assert_eq!(focused(cx)["value"], "555 0142");
    press("enter", cx);
    settle_recovery(cx);
    assert_eq!(focused(cx)["label"], "Verification code");
    assert!(focused(cx)["value"].as_str().unwrap_or_default().is_empty());
    assert!(
        nodes("Status", cx)
            .iter()
            .all(|node| node["label"] != "Enter the 6 digits from the message.")
    );
}

#[gpui::test]
fn input_hints_checkout_advances_before_validation_and_returns_from_the_receipt(
    cx: &mut TestAppContext,
) {
    let cx = mount("behaviors/input-hints-checkout", cx);
    for field in ["hint-input-expiry", "hint-input-code", "hint-input-postal"] {
        assert!(cx.debug_bounds(field).unwrap().size.width >= gpui::px(88.));
    }
    press("tab", cx);
    assert_eq!(focused(cx)["label"], "Email");
    assert!(
        nodes("Button", cx)
            .iter()
            .any(|node| node["label"] == "Pay $48.00")
    );
    for label in [
        "Card number",
        "Expiry",
        "Security code",
        "Postal code",
        "Email",
    ] {
        press("enter", cx);
        assert_eq!(focused(cx)["label"], label);
    }
    for (typed, label) in [
        ("robin@example.com", "Card number"),
        ("1234 5678a901234567", "Expiry"),
        ("12345", "Security code"),
        ("1x2345", "Postal code"),
    ] {
        cx.simulate_input(typed);
        press("enter", cx);
        assert_eq!(focused(cx)["label"], label);
    }
    cx.simulate_input("A1B 2C3");
    press("enter", cx);
    settle_recovery(cx);
    assert_eq!(focused(cx)["label"], "Payment received");
    assert!(
        nodes("Status", cx)
            .iter()
            .any(|node| node["label"] == "We sent a receipt to robin@example.com.")
    );
    press("tab enter", cx);
    settle_recovery(cx);
    assert_eq!(focused(cx)["label"], "Email");
    assert!(focused(cx)["value"].as_str().unwrap_or_default().is_empty());
}

#[gpui::test]
fn input_hints_checkout_rejects_incomplete_groups_in_order(cx: &mut TestAppContext) {
    let cx = mount("behaviors/input-hints-checkout", cx);
    press("tab", cx);
    for value in ["a@example.com", "1234", "01", "1"] {
        cx.simulate_input(value);
        press("enter", cx);
    }
    cx.simulate_input("98765");
    for (field, remainder) in [
        ("Card number", "123456789012"),
        ("Expiry", "28"),
        ("Security code", "00"),
    ] {
        press("enter", cx);
        assert_eq!(focused(cx)["label"], field);
        press("end", cx);
        cx.simulate_input(remainder);
        click("hint-input-postal", cx);
    }
    press("enter", cx);
    settle_recovery(cx);
    assert_eq!(focused(cx)["label"], "Payment received");
}

#[gpui::test]
fn input_hints_checkout_filters_pastes_and_keeps_the_caret_at_the_edited_digit(
    cx: &mut TestAppContext,
) {
    let cx = mount("behaviors/input-hints-checkout", cx);
    press("tab tab", cx);
    assert_eq!(focused(cx)["label"], "Card number");
    cx.update(|_, cx| {
        cx.write_to_clipboard(gpui::ClipboardItem::new_string("12x34 5678-90".into()))
    });
    press("ctrl-v", cx);
    assert_eq!(focused(cx)["value"], "1234 5678 90");
    press("home right right right right delete delete", cx);
    assert_eq!(focused(cx)["value"], "1234 6789 0");
    cx.simulate_input("5");
    cx.run_until_parked();
    assert_eq!(focused(cx)["value"], "1234 5678 90");
    cx.simulate_input("q9");
    cx.run_until_parked();
    assert_eq!(focused(cx)["value"], "1234 5967 890");
    press("tab", cx);
    cx.simulate_input("1a234567");
    cx.run_until_parked();
    assert_eq!(focused(cx)["value"], "12 / 34");
    press("tab", cx);
    cx.simulate_input("12-345");
    cx.run_until_parked();
    assert_eq!(focused(cx)["value"], "1234");
}

#[gpui::test]
fn input_hints_shipping_preserves_delivery_details_between_edits(cx: &mut TestAppContext) {
    let cx = mount("behaviors/input-hints-contact", cx);
    let fields = [
        ("Full name", "Sam Green"),
        ("Email", "sam@example.com"),
        ("Phone", ""),
        ("Street address", "17 Ridge Road"),
        ("City", "Hillside"),
        ("Postal code", "23456"),
        ("Delivery notes", "Leave inside"),
    ];
    press("tab", cx);
    assert!(
        nodes("Button", cx)
            .iter()
            .any(|node| node["label"] == "Save Address")
    );
    for (label, value) in fields {
        assert_eq!(focused(cx)["label"], label);
        if !value.is_empty() {
            cx.simulate_input(value);
        }
        press("tab", cx);
    }
    assert_eq!(focused(cx)["label"], "Save Address");
    press("enter", cx);
    settle_recovery(cx);
    assert_eq!(focused(cx)["label"], "Delivering to");
    assert!(
        nodes("Group", cx)
            .iter()
            .any(|node| node["label"] == "Sam Green · 17 Ridge Road · Hillside, 23456")
    );
    let saved = nodes("Status", cx);
    for line in ["sam@example.com", "“Leave inside”"] {
        assert!(
            saved.iter().any(|node| node["label"] == line),
            "{line}: {saved:?}"
        );
    }
    press("tab enter", cx);
    settle_recovery(cx);
    for (label, value) in fields {
        let field = focused(cx);
        assert_eq!(field["label"], label);
        assert_eq!(field["value"].as_str().unwrap_or_default(), value);
        if label == "Phone" {
            cx.simulate_input("555 0111");
        }
        press("tab", cx);
    }
    press("enter", cx);
    settle_recovery(cx);
    assert_eq!(focused(cx)["label"], "Delivering to");
    assert!(
        nodes("Status", cx)
            .iter()
            .any(|node| node["label"] == "sam@example.com · 555 0111")
    );
}

#[gpui::test]
fn preferences_demo_saves_the_grid_view_and_restores_it(cx: &mut TestAppContext) {
    let path = std::env::temp_dir().join(format!(
        "gpui-sdk-preferences-demo-{}-{}.json",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos(),
    ));
    cx.update(|cx| gpui_ui_sdk::storage::set_storage_file(&path, cx).unwrap());
    let view = mount("preferences/basic", cx);
    assert_eq!(nodes("Status", view)[0]["label"], "List view");
    press("tab right", view);
    assert_eq!(nodes("Status", view)[0]["label"], "Grid view");
    assert_eq!(LOGGED.take(), ["Saved the grid view"]);
    let restored = mount("preferences/basic", cx);
    assert_eq!(nodes("Status", restored)[0]["label"], "Grid view");
    std::fs::remove_file(path).unwrap();
}

#[gpui::test]
fn preferences_demos_mount_their_native_choice_and_preview(cx: &mut TestAppContext) {
    for (id, role, expected) in [
        ("behaviors/color-scheme", "Status", "Preview"),
        (
            "behaviors/color-scheme-appearance",
            "Status",
            "Current appearance",
        ),
        (
            "behaviors/color-scheme-editor",
            "Status",
            "Editor theme · Dark",
        ),
        ("behaviors/color-scheme-header", "Status", "Site theme"),
        ("behaviors/preference-density", "Status", "rows"),
        ("behaviors/preference-reader", "Status", "Text size"),
        ("behaviors/preference-sidebar", "Status", "Sidebar"),
        ("behaviors/skin-tone", "Image", "Waving hand"),
    ] {
        let view = mount(id, cx);
        assert!(
            nodes(role, view).iter().any(|node| {
                node["label"]
                    .as_str()
                    .is_some_and(|label| label.contains(expected))
            }),
            "{id} missing {expected}"
        );
    }
}

fn selected_options(cx: &mut VisualTestContext) -> Vec<String> {
    let mut labels: Vec<_> = nodes("ListBoxOption", cx)
        .into_iter()
        .filter(|option| option["selected"] == true)
        .map(|option| option["label"].as_str().unwrap().to_owned())
        .collect();
    labels.sort();
    labels
}

#[gpui::test]
fn text_demo_contacts_keep_invitations_separate_from_roving_focus(cx: &mut TestAppContext) {
    let view = mount("behaviors/typeahead-contacts", cx);
    assert_eq!(selected_options(view), ["Ana Flores", "Jon Reyes"]);
    assert!(
        nodes("Status", view)
            .iter()
            .any(|node| node["label"] == "2 invited")
    );
    click("Ada Brooks", view);
    assert_eq!(
        selected_options(view),
        ["Ada Brooks", "Ana Flores", "Jon Reyes"]
    );
    press("j o n", view);
    assert_eq!(focused(view)["label"], "Jon Reyes");
    press("a", view);
    assert_eq!(focused(view)["label"], "Jonas Weber");
    press("space", view);
    assert_eq!(selected_options(view).len(), 3);
    wait(600, view);
    press("space", view);
    assert!(
        nodes("Status", view)
            .iter()
            .any(|node| node["label"] == "4 invited")
    );
    assert_eq!(
        selected_options(view),
        ["Ada Brooks", "Ana Flores", "Jon Reyes", "Jonas Weber"]
    );
    press("enter", view);
    assert_eq!(
        selected_options(view),
        ["Ada Brooks", "Ana Flores", "Jon Reyes"]
    );
}

#[gpui::test]
fn file_list_preserves_name_space_when_columns_collapse(cx: &mut TestAppContext) {
    let view = mount("behaviors/typeahead-files", cx);
    for width in [600., 320., 600.] {
        view.simulate_resize(gpui::size(gpui::px(width), gpui::px(315.)));
        view.run_until_parked();
        let name = view.debug_bounds("file-name").unwrap();
        let kind = view.debug_bounds("file-kind");
        let size = view.debug_bounds("file-size").unwrap();
        assert!(name.size.width >= gpui::px(130.), "{name:?}");
        assert!(name.right() <= size.left());
        assert_eq!(kind.is_some(), width >= 384.);
        if let Some(kind) = kind {
            assert!(name.right() <= kind.left() && kind.right() <= size.left());
        }
    }
}

#[gpui::test]
fn text_demo_files_keep_a_longer_query_and_escape_resets_it(cx: &mut TestAppContext) {
    let view = mount("behaviors/typeahead-files", cx);
    assert_eq!(selected_options(view), ["Invoices"]);
    press("tab end", view);
    assert_eq!(focused(view)["label"], "Documents");
    assert_eq!(selected_options(view), ["Report.pdf"]);
    click("New Folder", view);
    assert_eq!(selected_options(view), ["New Folder"]);
    press("home n", view);
    assert_eq!(selected_options(view), ["New Folder"]);
    wait(750, view);
    press("e w space l", view);
    assert_eq!(selected_options(view), ["New Logo.png"]);
    for (keys, name) in [
        ("escape p", "Photos"),
        ("p", "Plan.pdf"),
        ("p", "Poster.png"),
        ("end", "Report.pdf"),
        ("home", "Invoices"),
    ] {
        press(keys, view);
        assert_eq!(focused(view)["label"], "Documents");
        assert_eq!(selected_options(view), [name]);
    }
}

#[gpui::test]
fn text_demo_commands_match_the_icon_name_and_skip_shortcuts(cx: &mut TestAppContext) {
    let view = mount("core/command-list", cx);
    press("tab", view);
    assert_eq!(focused(view)["label"], "Edit");
    click("command-list", view);
    assert_eq!(focused(view)["label"], "Edit");
    let mut labels: Vec<_> = nodes("ListBoxOption", view)
        .into_iter()
        .map(|option| option["label"].as_str().unwrap().to_owned())
        .collect();
    labels.sort();
    assert_eq!(labels, ["Copy", "Cut", "Delete", "Paste"]);
    assert_eq!(selected_options(view), ["Copy"]);
    press("c", view);
    assert_eq!(selected_options(view), ["Cut"]);
    press("c", view);
    assert_eq!(selected_options(view), ["Copy"]);
    wait(600, view);
    press("d", view);
    assert_eq!(selected_options(view), ["Delete"]);
    press("up", view);
    assert_eq!(selected_options(view), ["Delete"]);
    assert_eq!(focused(view)["label"], "Edit");
}

#[gpui::test]
fn text_demo_typeahead_moves_roving_focus_and_virtual_selection(cx: &mut TestAppContext) {
    let roving = mount("behaviors/typeahead", cx);
    press("tab p", roving);
    assert_eq!(focused(roving)["label"], "Peach");
    press("p", roving);
    assert_eq!(focused(roving)["label"], "Pear");
    assert!(selected_options(roving).is_empty());
    wait(600, roving);
    press("p l", roving);
    assert_eq!(focused(roving)["label"], "Plum");
    press("home down", roving);
    assert_eq!(focused(roving)["label"], "Banana");
    let virtual_list = mount("core/fruit-picker", cx);
    click("fruit-picker", virtual_list);
    assert_eq!(selected_options(virtual_list), ["Apple"]);
    press("p p", virtual_list);
    assert_eq!(focused(virtual_list)["label"], "Fruit");
    assert_eq!(selected_options(virtual_list), ["Pear"]);
    wait(600, virtual_list);
    press("p l", virtual_list);
    assert_eq!(selected_options(virtual_list), ["Plum"]);
    press("down down", virtual_list);
    assert_eq!(selected_options(virtual_list), ["Quince"]);
    press("up", virtual_list);
    assert_eq!(selected_options(virtual_list), ["Plum"]);
    assert_eq!(focused(virtual_list)["label"], "Fruit");
}

#[gpui::test]
fn city_demo_distinguishes_typeahead_from_picking_and_updates_the_timeout(cx: &mut TestAppContext) {
    let view = mount("core/city-picker", cx);
    let selected = |view: &mut VisualTestContext, city: &str| {
        let selection: Vec<_> = nodes("ListBoxOption", view)
            .into_iter()
            .filter(|option| option["selected"] == true)
            .map(|option| option["label"].clone())
            .collect();
        assert_eq!(selection, [Value::from(city)]);
    };
    let picked = |view: &mut VisualTestContext, city: Option<&str>| {
        let status = nodes("Status", view);
        let label = status
            .iter()
            .filter_map(|node| node["label"].as_str())
            .find(|label| label.starts_with("Picked "));
        assert_eq!(
            label.map(str::to_owned),
            city.map(|city| format!("Picked {city}"))
        );
    };
    let pick_log = |city: Option<&str>| {
        let picks: Vec<_> = LOGGED
            .take()
            .into_iter()
            .filter(|line| line.starts_with("Picked "))
            .collect();
        assert_eq!(
            picks,
            city.into_iter()
                .map(|city| format!("Picked {city}"))
                .collect::<Vec<_>>()
        );
    };
    selected(view, "Nairobi");
    picked(view, None);
    press("tab", view);
    assert_eq!(focused(view)["label"], "Wait 1.5 seconds between keys");
    assert_eq!(focused(view)["toggled"], "False");
    press("tab", view);
    assert_eq!(focused(view)["label"], "City");
    press("shift-tab", view);
    click("city-list", view);
    assert_eq!(focused(view)["label"], "City");
    picked(view, None);

    press("n e w space", view);
    selected(view, "New Delhi");
    picked(view, None);
    pick_log(None);
    press("y enter", view);
    selected(view, "New York");
    picked(view, Some("New York"));
    pick_log(Some("New York"));
    press("escape n i", view);
    selected(view, "Nice");
    picked(view, Some("New York"));
    pick_log(None);
    press("escape space", view);
    picked(view, Some("Nice"));
    pick_log(Some("Nice"));

    press("n", view);
    selected(view, "Nairobi");
    wait(900, view);
    press("e", view);
    selected(view, "Nairobi");

    press("escape n", view);
    selected(view, "Naples");
    press("shift-tab space", view);
    view.simulate_event(gpui::KeyUpEvent {
        keystroke: gpui::Keystroke::parse("space").unwrap(),
    });
    view.run_until_parked();
    assert_eq!(focused(view)["toggled"], "True");
    press("tab e", view);
    selected(view, "Naples");
    press("escape n", view);
    selected(view, "New Delhi");
    wait(900, view);
    press("e w space y", view);
    selected(view, "New York");
    picked(view, Some("Nice"));
    pick_log(None);
    assert_eq!(focused(view)["label"], "City");
}

#[gpui::test]
fn country_demo_keyboard_navigation_keeps_selection_and_shipping_in_sync(cx: &mut TestAppContext) {
    let view = mount("behaviors/typeahead-countries", cx);
    let check = |view: &mut VisualTestContext, country: &str, estimate: &str| {
        let selection: Vec<_> = nodes("ListBoxOption", view)
            .into_iter()
            .filter(|option| option["selected"] == true)
            .map(|option| option["label"].clone())
            .collect();
        assert_eq!(selection, [Value::from(country)]);
        assert!(
            nodes("Status", view)
                .iter()
                .any(|node| node["label"] == estimate),
            "{country}: {estimate}"
        );
    };
    check(view, "Australia", "Delivery 8 to 11 days, Shipping $22.00");
    press("tab tab", view);
    assert_eq!(focused(view)["label"], "Australia");
    press("down", view);
    assert_eq!(focused(view)["label"], "Austria");
    check(view, "Austria", "Delivery 4 to 6 days, Shipping $12.00");
    click("Argentina", view);
    assert_eq!(focused(view)["label"], "Argentina");
    check(view, "Argentina", "Delivery 9 to 12 days, Shipping $24.00");
    press("c h", view);
    assert_eq!(focused(view)["label"], "Chile");
    check(view, "Chile", "Delivery 9 to 12 days, Shipping $24.00");
    wait(600, view);
    press("n e w space z", view);
    assert_eq!(focused(view)["label"], "New Zealand");
    check(
        view,
        "New Zealand",
        "Delivery 9 to 12 days, Shipping $24.00",
    );
    wait(600, view);
    press("s s s", view);
    assert_eq!(focused(view)["label"], "Spain");
    check(view, "Spain", "Delivery 4 to 6 days, Shipping $12.00");
}

#[gpui::test]
fn text_demo_search_reports_native_edits(cx: &mut TestAppContext) {
    let view = mount("core/search-as-you-type", cx);
    press("tab tab", view);
    view.simulate_input("Oslo");
    view.run_until_parked();
    assert!(LOGGED.take().iter().any(|line| line == "Search “Oslo”"));
}

#[gpui::test]
fn text_demo_message_history_recalls_and_sends(cx: &mut TestAppContext) {
    let view = mount("core/message-history", cx);
    press("tab up", view);
    assert_eq!(focused(view)["value"], "Ship it.");
    press("enter", view);
    assert!(LOGGED.take().iter().any(|line| line == "Sent “Ship it.”"));
    assert_eq!(focused(view)["value"], "");
}

#[gpui::test]
fn motion_demo_animates_a_notice_and_retains_its_exit(cx: &mut TestAppContext) {
    let view = mount("behaviors/presence", cx);
    press("tab enter", view);
    assert!(view.debug_bounds("animated-item-0").is_some());
    wait(200, view);
    click("dismiss-animated-item-0", view);
    assert!(view.debug_bounds("animated-item-0").is_some());
    wait(200, view);
    assert!(view.debug_bounds("animated-item-0").is_none());
}

#[gpui::test]
fn motion_demo_panel_retains_visible_content_until_exit(cx: &mut TestAppContext) {
    let view = mount("behaviors/panel", cx);
    assert!(view.debug_bounds("panel-content-0").is_none());
    click("panel-trigger-0", view);
    wait(200, view);
    assert!(view.debug_bounds("panel-content-0").is_some());
    click("panel-trigger-0", view);
    assert!(view.debug_bounds("panel-content-0").is_some());
    wait(200, view);
    assert!(view.debug_bounds("panel-content-0").is_none());
}

#[gpui::test]
fn motion_demo_fan_speed_has_keyboard_equivalent(cx: &mut TestAppContext) {
    let view = mount("behaviors/gestures", cx);
    press("tab right right", view);
    assert_eq!(focused(view)["label"], "Fan speed");
    assert_eq!(focused(view)["value"], "Medium");
    press("left", view);
    assert_eq!(focused(view)["value"], "Low");
}

#[gpui::test]
fn motion_demos_mount_all_native_examples(cx: &mut TestAppContext) {
    for name in [
        "findable",
        "gesture-band",
        "gesture-radial",
        "gesture-refresh",
        "gesture-sector",
        "gesture-sheet",
        "panel-faq",
        "panel-filters",
        "panel-findable",
        "panel-order",
        "presence-banner",
        "presence-tasks",
        "presence-toasts",
    ] {
        let view = mount(&format!("behaviors/{name}"), cx);
        if name == "gesture-radial" {
            press("tab enter", view);
        }
        assert!(
            !nodes("Button", view).is_empty() || !nodes("Slider", view).is_empty(),
            "{name}"
        );
    }
}

#[gpui::test]
fn text_demos_mount_matching_fixtures(cx: &mut TestAppContext) {
    for id in ["core/command-search", "core/command-highlights"] {
        let view = mount(id, cx);
        let matches = nodes("ListItem", view);
        assert_eq!(matches.len(), 7);
        assert!(
            matches
                .iter()
                .any(|item| item["label"] == "Résumé template")
        );
    }
}

#[gpui::test]
fn language_tag_edits_reformat_the_example_date(cx: &mut TestAppContext) {
    let view = mount("core/language-tag", cx);
    let status = |view: &mut VisualTestContext| nodes("Status", view)[0].clone();
    assert_eq!(status(view)["label"], "Resolved language tag en-US");
    assert_eq!(status(view)["description"], "October 21, 2026");
    press("tab end shift-home", view);
    view.simulate_input("de_DE");
    view.run_until_parked();
    assert_eq!(status(view)["label"], "Resolved language tag de-DE");
    assert_eq!(status(view)["description"], "21. Oktober 2026");
    view.simulate_input("!");
    view.run_until_parked();
    assert_eq!(status(view)["label"], "Not a language tag");
}

#[gpui::test]
fn price_list_formats_currency_and_names_in_the_page_language(cx: &mut TestAppContext) {
    let view = mount("core/price-list", cx);
    press("tab", view);
    for (keys, language, amount, names) in [
        (None, "English", "€1,234.50", "Anna, Åsa, Örjan, and Zoë"),
        (
            Some("down down enter"),
            "Deutsch",
            "1.234,50\u{a0}€",
            "Anna, Åsa, Örjan und Zoë",
        ),
        (
            Some("down down enter"),
            "Svenska",
            "1\u{a0}234,50\u{a0}€",
            "Anna, Zoë, Åsa och Örjan",
        ),
        (
            Some("down end enter"),
            "العربية",
            "\u{200f}١٬٢٣٤٫٥٠\u{a0}€",
            "Anna وÅsa وÖrjan وZoë",
        ),
        (
            Some("down home enter"),
            "English",
            "€1,234.50",
            "Anna, Åsa, Örjan, and Zoë",
        ),
    ] {
        if let Some(keys) = keys {
            press(keys, view);
        }
        assert_eq!(value(view), language);
        let status = &nodes("Status", view)[0];
        assert_eq!(status["label"], amount);
        assert_eq!(status["description"], names);
    }
}

#[gpui::test]
fn command_search_ranks_and_displays_each_score(cx: &mut TestAppContext) {
    let view = mount("core/command-search", cx);
    let mut tied = nodes("ListItem", view);
    tied.sort_by_key(|row| row["position_in_set"].as_u64());
    assert_eq!(tied.len(), 7);
    assert!(tied.iter().all(|row| row["description"] == "1.00"));
    assert_eq!(tied[0]["label"], "Git push");
    assert_eq!(tied[1]["label"], "Git pull");
    press("tab", view);
    view.simulate_input("set");
    view.run_until_parked();
    let mut rows = nodes("ListItem", view);
    rows.sort_by_key(|row| row["position_in_set"].as_u64());
    assert_eq!(rows.len(), 3);
    for (index, (label, score)) in [
        ("Settings", "0.93"),
        ("Open settings", "0.77"),
        ("Résumé template", "0.17"),
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(rows[index]["position_in_set"], index + 1);
        assert_eq!(rows[index]["label"], label);
        assert_eq!(rows[index]["description"], score);
        assert!(view.debug_bounds(score).is_some());
    }
}

#[gpui::test]
fn command_highlights_preserve_original_text_and_change_modes(cx: &mut TestAppContext) {
    let view = mount("core/command-highlights", cx);
    press("tab tab", view);
    view.simulate_input("set");
    view.run_until_parked();
    assert_eq!(nodes("ListItem", view).len(), 3);
    for marked in ["Set", "set", "s", "é", "t"] {
        assert!(view.debug_bounds(marked).is_some(), "missing mark {marked}");
    }
    press("shift-tab down down enter", view);
    assert_eq!(value(view), "Contains");
    assert_eq!(nodes("ListItem", view).len(), 2);
    assert!(view.debug_bounds("é").is_none());
    assert!(view.debug_bounds("set").is_some());
    press("down end enter", view);
    assert_eq!(value(view), "Starts with");
    let rows = nodes("ListItem", view);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["label"], "Settings");
    assert!(view.debug_bounds("Set").is_some());
}

#[gpui::test]
fn keep_focus_checklist_follows_a_moved_task_only_when_enabled(cx: &mut TestAppContext) {
    let view = mount("behaviors/keep-focus", cx);
    for list in ["To do", "Done"] {
        assert!(nodes("List", view).iter().any(|node| node["label"] == list));
    }
    press("tab", view);
    assert_eq!(focused(view)["label"], "Keep focus on the task");
    assert_eq!(focused(view)["toggled"], "True");
    press("tab", view);
    assert_eq!(focused(view)["label"], "Write the intro");
    assert_eq!(focused(view)["toggled"], "False");
    press("enter", view);
    settle_recovery(view);
    assert_eq!(focused(view)["label"], "Write the intro");
    assert_eq!(focused(view)["toggled"], "True");
    press("enter", view);
    settle_recovery(view);
    assert_eq!(focused(view)["label"], "Write the intro");
    assert_eq!(focused(view)["toggled"], "False");

    click("Keep focus on the task", view);
    assert_eq!(focused(view)["toggled"], "False");
    click("Write the intro", view);
    settle_recovery(view);
    assert!(
        nodes("Button", view)
            .iter()
            .any(|node| node["label"] == "Write the intro" && node["toggled"] == "True")
    );
    assert!(view.update(|window, cx| {
        window
            .focused(cx)
            .is_none_or(|handle| !handle.is_rendered(window))
    }));
}

#[gpui::test]
fn keep_focus_todo_retains_the_checkbox_with_pointer_and_space(cx: &mut TestAppContext) {
    let view = mount("behaviors/keep-focus-todo", cx);
    assert_eq!(nodes("CheckBox", view).len(), 5);
    assert!(
        nodes("CheckBox", view)
            .iter()
            .any(|node| node["label"] == "Water the plants" && node["toggled"] == "True")
    );
    press("tab", view);
    assert_eq!(focused(view)["label"], "Book train tickets");
    assert_eq!(focused(view)["toggled"], "False");
    press("space", view);
    view.simulate_event(gpui::KeyUpEvent {
        keystroke: gpui::Keystroke::parse("space").unwrap(),
    });
    settle_recovery(view);
    assert_eq!(focused(view)["label"], "Book train tickets");
    assert_eq!(focused(view)["toggled"], "True");
    assert!(
        view.debug_bounds("Water the plants").unwrap().top()
            < view.debug_bounds("Book train tickets").unwrap().top()
    );
    press("space", view);
    view.simulate_event(gpui::KeyUpEvent {
        keystroke: gpui::Keystroke::parse("space").unwrap(),
    });
    settle_recovery(view);
    assert_eq!(focused(view)["label"], "Book train tickets");
    assert_eq!(focused(view)["toggled"], "False");
    click("Water the plants", view);
    settle_recovery(view);
    assert_eq!(focused(view)["label"], "Water the plants");
    assert_eq!(focused(view)["toggled"], "False");
}

#[gpui::test]
fn keep_focus_priorities_follows_reordering_and_switches_arrows_at_the_edge(
    cx: &mut TestAppContext,
) {
    let view = mount("behaviors/keep-focus-priorities", cx);
    let down = "Move Faster checkout down";
    let up = "Move Faster checkout up";
    let next = "Move Saved searches down";
    let last = "Move Invoice exports up";
    let row =
        |view: &mut VisualTestContext, selector| view.debug_bounds(selector).unwrap().center().y;
    assert!(row(view, down) < row(view, next));
    press("tab", view);
    assert_eq!(focused(view)["label"], down);
    click(down, view);
    settle_recovery(view);
    assert_eq!(focused(view)["label"], down);
    assert!(row(view, next) < row(view, down));
    wait(100, view);
    assert_eq!(
        nodes("Status", view)[0]["label"],
        "Faster checkout is now 2 of 5."
    );
    for target in [down, down, up] {
        press("enter", view);
        settle_recovery(view);
        assert_eq!(focused(view)["label"], target);
    }
    assert!(row(view, last) < row(view, up));
    press("enter", view);
    settle_recovery(view);
    assert_eq!(focused(view)["label"], up);
    assert!(row(view, up) < row(view, last));
}

#[gpui::test]
fn keep_focus_stages_follows_the_arrow_then_offer_card_and_resets(cx: &mut TestAppContext) {
    let view = mount("behaviors/keep-focus-stages", cx);
    for stage in ["Applied", "Interview", "Offer"] {
        assert!(
            nodes("List", view)
                .iter()
                .any(|node| node["label"] == stage)
        );
    }
    press("tab tab", view);
    assert_eq!(focused(view)["label"], "Move Amara to Interview");
    press("enter", view);
    settle_recovery(view);
    assert_eq!(focused(view)["label"], "Move Amara to Offer");
    click("Move Amara to Offer", view);
    settle_recovery(view);
    assert_eq!(focused(view)["role"], "ListItem");
    assert_eq!(focused(view)["label"], "Amara, Designer");
    wait(100, view);
    assert_eq!(nodes("Status", view)[0]["label"], "Amara moved to Offer.");
    assert!(view.debug_bounds("Move Amara to Offer").is_none());
    click("Start Over", view);
    settle_recovery(view);
    assert_eq!(focused(view)["label"], "Start Over");
    assert!(view.debug_bounds("Move Amara to Interview").is_some());
    assert!(view.debug_bounds("Move Amara to Offer").is_none());
}

// FocusRecovery waits until the removed element has left the rendered tree.
fn settle_recovery(view: &mut VisualTestContext) {
    next_frame(view);
    next_frame(view);
}

#[gpui::test]
fn focus_demo_recovers_to_the_next_task_when_a_row_is_removed(cx: &mut TestAppContext) {
    let view = mount("behaviors/focus-recovery", cx);
    press("tab", view);
    assert_eq!(focused(view)["label"], "Write the intro");
    press("delete", view);
    settle_recovery(view);
    assert_eq!(focused(view)["label"], "Add examples");
}

#[gpui::test]
fn focus_demos_mount_receivers_notifications_and_editor_tabs(cx: &mut TestAppContext) {
    for (name, role) in [
        ("focus-recovery-recipients", "Button"),
        ("focus-recovery-notifications", "Button"),
        ("focus-recovery-tabs", "Tab"),
    ] {
        let view = mount(&format!("behaviors/{name}"), cx);
        assert!(!nodes(role, view).is_empty(), "{name}");
    }
}

#[gpui::test]
fn focus_demo_roving_toolbar_moves_its_tab_stop(cx: &mut TestAppContext) {
    let view = mount("behaviors/roving-focus", cx);
    press("tab right", view);
    assert_eq!(focused(view)["label"], "Italic");
    press("right", view);
    assert_eq!(focused(view)["label"], "Underline");
}

#[gpui::test]
fn roving_memo_formats_and_clears_without_replacing_the_message(cx: &mut TestAppContext) {
    fn tool(name: &str, view: &mut VisualTestContext) -> Value {
        nodes("Button", view)
            .into_iter()
            .find(|node| node["label"] == name)
            .unwrap_or_else(|| panic!("missing {name}"))
    }

    let view = mount("behaviors/roving-focus-toolbar", cx);
    assert_eq!(nodes("Toolbar", view)[0]["label"], "Formatting");
    assert_eq!(tool("Align Left", view)["toggled"], "True");
    for name in ["Bold", "Italic", "Underline", "Align Center", "Align Right"] {
        assert_eq!(tool(name, view)["toggled"], "False", "{name}");
    }

    press("tab end", view);
    assert_eq!(focused(view)["label"], "Clear Formatting");
    press("enter space", view);
    assert_eq!(focused(view)["label"], "Clear Formatting");
    assert!(focused(view)["toggled"].is_null());
    assert_eq!(tool("Align Left", view)["toggled"], "True");
    press("tab", view);
    assert_eq!(focused(view)["label"], "Card message");
    view.simulate_input("Draft: ");
    view.run_until_parked();
    let message = focused(view)["value"].clone();
    let text = message.as_str().unwrap();
    assert!(text.contains("Draft: ") && text.contains("Happy birthday, Sam!"));

    click("Bold", view);
    assert_eq!(tool("Bold", view)["toggled"], "True");
    click("Bold", view);
    assert_eq!(tool("Bold", view)["toggled"], "False");
    click("Italic", view);
    assert_eq!(tool("Italic", view)["toggled"], "True");
    click("Align Center", view);
    assert_eq!(tool("Align Center", view)["toggled"], "True");
    assert_eq!(tool("Align Left", view)["toggled"], "False");
    press("right enter", view);
    assert_eq!(focused(view)["label"], "Align Right");
    assert_eq!(tool("Align Right", view)["toggled"], "True");
    assert_eq!(tool("Align Center", view)["toggled"], "False");
    assert_eq!(tool("Align Left", view)["toggled"], "False");

    press("right", view);
    assert_eq!(focused(view)["label"], "Clear Formatting");
    assert!(focused(view)["toggled"].is_null());
    press("enter", view);
    assert_eq!(focused(view)["label"], "Clear Formatting");
    assert!(focused(view)["toggled"].is_null());
    assert_eq!(tool("Align Left", view)["toggled"], "True");
    for name in ["Bold", "Italic", "Underline", "Align Center", "Align Right"] {
        assert_eq!(tool(name, view)["toggled"], "False", "{name}");
    }
    press("tab", view);
    assert_eq!(focused(view)["label"], "Card message");
    assert_eq!(focused(view)["value"], message);
}

#[gpui::test]
fn roving_notes_shortcuts_remember_underline_without_activating_it(cx: &mut TestAppContext) {
    let view = mount("behaviors/roving-focus-remember", cx);
    press("tab", view);
    assert_eq!(focused(view)["label"], "Bold");
    for shortcut in ["ctrl-u", "cmd-u"] {
        press("home tab", view);
        assert_eq!(focused(view)["label"], "Notes");
        let value = focused(view)["value"].clone();
        assert_eq!(value, "Press Control or Command with U, then Shift+Tab.");
        press(shortcut, view);
        assert_eq!(focused(view)["label"], "Notes");
        assert_eq!(focused(view)["value"], value);
        assert!(
            nodes("Button", view)
                .iter()
                .all(|node| node["toggled"].is_null())
        );
        press("shift-tab", view);
        assert_eq!(focused(view)["label"], "Underline", "{shortcut}");
    }
}

#[gpui::test]
fn focus_demos_mount_all_roving_examples(cx: &mut TestAppContext) {
    for name in [
        "disabled",
        "focusable",
        "items",
        "labels",
        "move",
        "reactions",
        "remember",
        "ring",
        "toolbar",
    ] {
        let view = mount(&format!("behaviors/roving-focus-{name}"), cx);
        assert!(!nodes("Button", view).is_empty(), "{name}");
    }
}

#[gpui::test]
fn roving_size_selection_follows_navigation_and_pointer(cx: &mut TestAppContext) {
    let view = mount("behaviors/roving-focus-selected", cx);
    assert_eq!(nodes("RadioGroup", view)[0]["label"], "Size");
    assert_eq!(nodes("RadioButton", view).len(), 4);
    press("tab", view);
    assert_eq!(focused(view)["label"], "M");
    assert_eq!(focused(view)["toggled"], "True");
    for (key, size) in [
        ("right", "L"),
        ("end", "XL"),
        ("right", "S"),
        ("left", "XL"),
    ] {
        press(key, view);
        assert_eq!(focused(view)["label"], size);
        assert_eq!(focused(view)["toggled"], "True");
        assert_eq!(
            nodes("RadioButton", view)
                .iter()
                .filter(|n| n["toggled"] == "True")
                .count(),
            1
        );
        assert_eq!(nodes("Status", view)[0]["label"], format!("Size: {size}"));
    }
    click("M", view);
    assert_eq!(focused(view)["label"], "M");
    assert_eq!(focused(view)["toggled"], "True");
    assert_eq!(nodes("Status", view)[0]["label"], "Size: M");
}

#[gpui::test]
fn roving_folders_skip_closed_labels_and_include_newly_opened_children(cx: &mut TestAppContext) {
    let view = mount("behaviors/roving-focus-focusable", cx);
    press("tab down down", view);
    assert_eq!(focused(view)["label"], "Labels");
    assert_eq!(nodes("Button", view).len(), 4);
    press("down", view);
    assert_eq!(focused(view)["label"], "Trash");
    press("up enter down", view);
    assert_eq!(focused(view)["label"], "Work");
    assert_eq!(nodes("Button", view).len(), 7);
    press("down down", view);
    assert_eq!(focused(view)["label"], "Travel");
    click("Labels", view);
    assert_eq!(focused(view)["label"], "Labels");
    press("down", view);
    assert_eq!(focused(view)["label"], "Trash");
    assert_eq!(nodes("Button", view).len(), 4);
}

#[gpui::test]
fn roving_toolbars_wrap_only_when_configured_and_leave_plain_actions_unpressed(
    cx: &mut TestAppContext,
) {
    let view = mount("behaviors/roving-focus-disabled", cx);
    press("tab", view);
    assert_eq!(focused(view)["label"], "Cut");
    press("up", view);
    assert_eq!(focused(view)["label"], "Redo");
    press("up up", view);
    assert_eq!(focused(view)["label"], "Paste");
    press("down", view);
    assert_eq!(focused(view)["label"], "Undo");
    assert!(focused(view)["toggled"].is_null());
    let view = mount("behaviors/roving-focus-ring", cx);
    assert_eq!(nodes("Toolbar", view)[0]["label"], "Message");
    press("tab left", view);
    assert_eq!(focused(view)["label"], "Label");
    press("right", view);
    assert_eq!(focused(view)["label"], "Reply");
    assert!(focused(view)["toggled"].is_null());
    let view = mount("behaviors/roving-focus", cx);
    press("tab left", view);
    assert_eq!(focused(view)["label"], "Bold");
    assert!(focused(view)["toggled"].is_null());
}

fn next_frame(view: &mut VisualTestContext) {
    view.update(|window, cx| {
        window.draw(cx).clear(cx);
        window.simulate_next_frame(cx);
    });
    view.run_until_parked();
}

#[gpui::test]
fn roving_tags_focus_inserted_and_reused_tags_without_activating_them(cx: &mut TestAppContext) {
    let view = mount("behaviors/roving-focus-items", cx);
    assert!(
        nodes("Group", view)
            .iter()
            .any(|node| node["label"] == "Tags")
    );
    assert_eq!(nodes("Button", view).len(), 2);
    for tag in ["design", "docs"] {
        assert!(
            nodes("Button", view)
                .iter()
                .any(|node| node["label"] == tag)
        );
    }
    next_frame(view);
    assert_eq!(LOGGED.take(), ["2 tags"]);

    press("tab", view);
    assert_eq!(focused(view)["label"], "New tag");
    assert_eq!(focused(view)["placeholder"], "Type a tag and press Enter");
    view.simulate_input("  release  ");
    press("enter", view);
    next_frame(view);
    assert_eq!(focused(view)["label"], "release");
    assert_eq!(nodes("Button", view).len(), 3);
    assert_eq!(LOGGED.take(), ["3 tags"]);

    press("enter space", view);
    assert_eq!(focused(view)["label"], "release");
    assert!(focused(view)["toggled"].is_null());
    assert_eq!(nodes("Button", view).len(), 3);
    press("left", view);
    assert_eq!(focused(view)["label"], "docs");
    press("shift-tab", view);
    assert_eq!(focused(view)["label"], "New tag");
    assert!(
        focused(view)["value"]
            .as_str()
            .unwrap_or_default()
            .is_empty()
    );

    view.simulate_input("design");
    press("enter", view);
    next_frame(view);
    assert_eq!(focused(view)["label"], "design");
    assert_eq!(nodes("Button", view).len(), 3);
    assert!(LOGGED.take().is_empty());
    press("shift-tab", view);
    assert_eq!(focused(view)["label"], "New tag");
    assert!(
        focused(view)["value"]
            .as_str()
            .unwrap_or_default()
            .is_empty()
    );
    view.simulate_input("   ");
    press("enter", view);
    next_frame(view);
    assert_eq!(focused(view)["label"], "New tag");
    assert_eq!(focused(view)["value"], "   ");
    assert!(LOGGED.take().is_empty());
    click("docs", view);
    assert_eq!(focused(view)["label"], "docs");
    press("shift-tab tab", view);
    assert_eq!(focused(view)["label"], "docs");
    assert_eq!(nodes("Button", view).len(), 3);
}

#[gpui::test]
fn roving_keypad_moves_by_index_and_leaves_unhandled_keys_alone(cx: &mut TestAppContext) {
    let view = mount("behaviors/roving-focus-move", cx);
    assert!(
        nodes("Group", view)
            .iter()
            .any(|node| node["label"] == "Keypad")
    );
    assert_eq!(nodes("Button", view).len(), 9);
    for (key, digit) in [
        ("tab", "1"),
        ("left", "1"),
        ("up", "1"),
        ("right", "2"),
        ("right", "3"),
        ("right", "4"),
        ("down", "7"),
        ("down", "7"),
        ("up", "4"),
        ("home", "4"),
        ("end", "4"),
        ("ctrl-right", "4"),
        ("cmd-down", "4"),
    ] {
        press(key, view);
        assert_eq!(focused(view)["label"], digit, "{key}");
    }
    click("9", view);
    assert_eq!(focused(view)["label"], "9");
    press("right enter space", view);
    assert_eq!(focused(view)["label"], "9");
    assert!(focused(view)["toggled"].is_null());
    assert!(nodes("Status", view).is_empty());
}

#[gpui::test]
fn roving_issue_labels_toggle_and_follow_wrapped_rows(cx: &mut TestAppContext) {
    const LABELS: [&str; 10] = [
        "Bug",
        "Feature",
        "Design",
        "Docs",
        "Accessibility",
        "Performance",
        "Question",
        "Help Wanted",
        "Good First Issue",
        "Blocked",
    ];

    fn applied(view: &mut VisualTestContext) -> Vec<String> {
        let mut labels: Vec<_> = nodes("Button", view)
            .into_iter()
            .filter(|node| node["toggled"] == "True")
            .map(|node| node["label"].as_str().unwrap().to_owned())
            .collect();
        labels.sort();
        labels
    }

    let view = mount("behaviors/roving-focus-labels", cx);
    assert!(
        nodes("Group", view)
            .iter()
            .any(|node| node["label"] == "Labels")
    );
    assert_eq!(nodes("Button", view).len(), LABELS.len());
    assert_eq!(applied(view), ["Bug", "Design"]);
    press("tab right", view);
    assert_eq!(focused(view)["label"], "Feature");
    click("Feature", view);
    assert_eq!(applied(view), ["Bug", "Design", "Feature"]);
    press("space", view);
    view.simulate_event(gpui::KeyUpEvent {
        keystroke: gpui::Keystroke::parse("space").unwrap(),
    });
    view.run_until_parked();
    assert_eq!(focused(view)["label"], "Feature");
    assert_eq!(applied(view), ["Bug", "Design"]);

    let positions = LABELS.map(|label| (label, view.debug_bounds(label).unwrap().center()));
    let nearest = |origin: &str, direction: f32| {
        let center = positions
            .iter()
            .find(|(label, _)| *label == origin)
            .unwrap()
            .1;
        positions
            .iter()
            .filter_map(|(label, point)| {
                let forward = f32::from(point.y - center.y) * direction;
                (forward > 0.5).then_some(((forward, f32::from(point.x - center.x).abs()), *label))
            })
            .min_by(|(a, _), (b, _)| a.partial_cmp(b).unwrap())
            .expect("the labels wrap onto an adjacent row")
            .1
    };
    let below = nearest("Feature", 1.);
    press("down", view);
    assert_eq!(focused(view)["label"], below);
    press("up", view);
    assert_eq!(focused(view)["label"], nearest(below, -1.));
    press("end down right", view);
    assert_eq!(focused(view)["label"], "Blocked");
    press("home up left", view);
    assert_eq!(focused(view)["label"], "Bug");
    assert_eq!(applied(view), ["Bug", "Design"]);
}

#[gpui::test]
fn roving_reactions_add_remove_and_dismiss_from_the_same_focus_group(cx: &mut TestAppContext) {
    fn picker_is_open(view: &mut VisualTestContext) -> bool {
        nodes("Group", view)
            .iter()
            .any(|node| node["label"] == "Pick a reaction")
    }

    let view = mount("behaviors/roving-focus-reactions", cx);
    assert_eq!(nodes("Toolbar", view)[0]["label"], "Reactions");
    assert_eq!(nodes("Button", view).len(), 3);
    press("tab", view);
    assert_eq!(focused(view)["label"], "Party, 4 reactions");
    assert_eq!(focused(view)["toggled"], "False");
    press("left", view);
    assert_eq!(focused(view)["label"], "Add Reaction");
    press("right right", view);
    assert_eq!(focused(view)["label"], "Heart, 2 reactions");
    assert_eq!(focused(view)["toggled"], "True");
    press("enter", view);
    assert_eq!(focused(view)["label"], "Heart, 1 reaction");
    assert_eq!(focused(view)["toggled"], "False");
    press("enter", view);
    assert_eq!(focused(view)["label"], "Heart, 2 reactions");
    assert_eq!(focused(view)["toggled"], "True");

    click("Add Reaction", view);
    next_frame(view);
    assert!(picker_is_open(view));
    assert_eq!(focused(view)["label"], "Thumbs Up");
    press("right", view);
    assert_eq!(focused(view)["label"], "Laugh");
    press("escape", view);
    next_frame(view);
    assert!(!picker_is_open(view));
    assert_eq!(focused(view)["label"], "Add Reaction");

    press("enter", view);
    next_frame(view);
    assert!(picker_is_open(view));
    click("Thumbs Up", view);
    next_frame(view);
    assert!(!picker_is_open(view));
    assert_eq!(nodes("Button", view).len(), 4);
    assert_eq!(focused(view)["label"], "Thumbs Up, 1 reaction");
    assert_eq!(focused(view)["toggled"], "True");
    press("enter", view);
    next_frame(view);
    assert_eq!(nodes("Button", view).len(), 3);
    assert_eq!(focused(view)["label"], "Add Reaction");
    // Once all reactions are shown, the final chip has no Add neighbor.
    for name in ["Thumbs Up", "Laugh", "Eyes", "Rocket"] {
        click("Add Reaction", view);
        next_frame(view);
        assert_eq!(focused(view)["label"], name);
        press("enter", view);
        next_frame(view);
        assert_eq!(focused(view)["label"], format!("{name}, 1 reaction"));
    }
    assert_eq!(nodes("Button", view).len(), 6);
    assert!(view.debug_bounds("Add Reaction").is_none());
    press("enter", view);
    next_frame(view);
    assert_eq!(focused(view)["label"], "Eyes, 1 reaction");
    click("Add Reaction", view);
    next_frame(view);
    assert!(picker_is_open(view));
    view.update(|window, cx| window.blur(cx));
    next_frame(view);
    assert!(!picker_is_open(view));
}

#[gpui::test]
fn focus_recovery_recipients_returns_to_the_previous_chip_or_to_field(cx: &mut TestAppContext) {
    let view = mount("behaviors/focus-recovery-recipients", cx);
    assert!(
        nodes("List", view)
            .iter()
            .any(|node| node["label"] == "Recipients")
    );
    assert_eq!(nodes("ListItem", view).len(), 5);
    press("tab right", view);
    assert_eq!(focused(view)["label"], "Ben");
    press("delete", view);
    settle_recovery(view);
    assert_eq!(focused(view)["label"], "Ana");
    assert_eq!(nodes("ListItem", view).len(), 4);
    click("Remove Chloe", view);
    settle_recovery(view);
    assert_eq!(focused(view)["label"], "Ana");
    for next in ["Deepa", "Emil", "To"] {
        press("backspace", view);
        settle_recovery(view);
        assert_eq!(focused(view)["label"], next);
    }
    assert!(nodes("ListItem", view).is_empty());
    assert_eq!(focused(view)["placeholder"], "Add a name");
    for draft in ["  Noor  ", "noor"] {
        view.simulate_input(draft);
        press("enter", view);
        settle_recovery(view);
        let field = focused(view);
        assert_eq!(field["label"], "To");
        assert!(field["value"].as_str().unwrap_or_default().is_empty());
        let recipients = nodes("ListItem", view);
        assert_eq!(recipients.len(), 1);
        assert_eq!(recipients[0]["label"], "Noor");
    }
    press("backspace", view);
    assert_eq!(focused(view)["label"], "Noor");
    press("tab tab", view);
    assert_eq!(focused(view)["label"], "Subject");
    assert_eq!(focused(view)["value"], "Picnic on Saturday");
    press("tab", view);
    assert_eq!(focused(view)["label"], "Message");
    assert_eq!(
        focused(view)["value"],
        "The picnic is on. Bring a blanket and something to share."
    );
}

#[gpui::test]
fn focus_recovery_tasks_prefers_the_next_then_previous_remaining_task(cx: &mut TestAppContext) {
    let view = mount("behaviors/focus-recovery", cx);
    assert!(
        nodes("List", view)
            .iter()
            .any(|node| node["label"] == "Tasks")
    );
    press("tab down", view);
    assert_eq!(focused(view)["label"], "Add examples");
    press("delete", view);
    settle_recovery(view);
    assert_eq!(focused(view)["label"], "Fix the links");
    assert_eq!(nodes("ListItem", view).len(), 3);
    press("end delete", view);
    settle_recovery(view);
    assert_eq!(focused(view)["label"], "Fix the links");
    click("Done Fix the links", view);
    settle_recovery(view);
    assert_eq!(focused(view)["label"], "Write the intro");
    press("delete", view);
    settle_recovery(view);
    assert!(nodes("ListItem", view).is_empty());
    assert!(nodes("Button", view).is_empty());
    assert!(view.debug_bounds("All done.").is_some());
}

#[gpui::test]
fn focus_recovery_notifications_restores_focus_through_dismiss_and_clear(cx: &mut TestAppContext) {
    let view = mount("behaviors/focus-recovery-notifications", cx);
    assert!(
        nodes("Group", view)
            .iter()
            .any(|node| node["label"] == "Notifications")
    );
    press("tab tab tab", view);
    assert_eq!(focused(view)["label"], "Dismiss Build finished");
    press("enter", view);
    settle_recovery(view);
    assert_eq!(focused(view)["label"], "Dismiss Team lunch on Friday");
    click("Dismiss Package delivered", view);
    settle_recovery(view);
    assert_eq!(focused(view)["label"], "Dismiss Storage is almost full");
    for target in [
        "Dismiss Team lunch on Friday",
        "Dismiss Maya asked for a review",
        "You're all caught up.",
    ] {
        press("enter", view);
        settle_recovery(view);
        assert_eq!(focused(view)["label"], target);
    }
    assert_eq!(nodes("Button", view).len(), 1);

    let view = mount("behaviors/focus-recovery-notifications", cx);
    press("tab enter", view);
    settle_recovery(view);
    assert_eq!(focused(view)["label"], "Clear All");
    assert_eq!(nodes("Button", view).len(), 1);
}

#[gpui::test]
fn focus_recovery_file_tabs_follows_the_active_file_and_restores_new_file(cx: &mut TestAppContext) {
    let view = mount("behaviors/focus-recovery-tabs", cx);
    assert!(
        nodes("TabList", view)
            .iter()
            .any(|node| node["label"] == "Open files")
    );
    press("tab", view);
    assert_eq!(focused(view)["label"], "notes.md");
    press("right", view);
    assert_eq!(focused(view)["label"], "budget.csv");
    next_frame(view);
    assert_eq!(nodes("TabPanel", view)[0]["label"], "budget.csv");

    press("delete", view);
    settle_recovery(view);
    assert_eq!(focused(view)["label"], "packing.txt");
    click("Close notes.md", view);
    settle_recovery(view);
    assert_eq!(focused(view)["label"], "packing.txt");
    assert_eq!(nodes("Tab", view).len(), 2);
    for target in ["route.txt", "New File"] {
        press("delete", view);
        settle_recovery(view);
        assert_eq!(focused(view)["label"], target);
    }
    assert!(nodes("Tab", view).is_empty());

    click("New File", view);
    settle_recovery(view);
    assert_eq!(focused(view)["label"], "untitled-1.txt");
    assert_eq!(nodes("TabPanel", view)[0]["label"], "untitled-1.txt");
    press("tab tab", view);
    assert_eq!(focused(view)["role"], "TabPanel");
    assert_eq!(focused(view)["label"], "untitled-1.txt");
    press("shift-tab", view);
    assert_eq!(focused(view)["label"], "New File");
    press("shift-tab", view);
    assert_eq!(focused(view)["label"], "untitled-1.txt");
    assert_eq!(focused(view)["role"], "Tab");
    for _ in 0..5 {
        press("tab", view);
        assert_eq!(focused(view)["label"], "New File");
        press("enter", view);
        settle_recovery(view);
    }
    assert_eq!(focused(view)["label"], "untitled-6.txt");
    let strip = view.debug_bounds("open-files").unwrap();
    assert!(strip.contains(&view.debug_bounds("Close untitled-6.txt").unwrap().center()));
    press("home", view);
    next_frame(view);
    assert_eq!(focused(view)["label"], "untitled-1.txt");
    assert!(strip.contains(&view.debug_bounds("untitled-1.txt").unwrap().center()));
}

#[gpui::test]
fn focus_demos_mount_all_grids(cx: &mut TestAppContext) {
    for suffix in [
        "",
        "-access",
        "-budget",
        "-disabled",
        "-month",
        "-range",
        "-reveal",
    ] {
        let view = mount(&format!("behaviors/grid-focus{suffix}"), cx);
        assert_eq!(nodes("Grid", view).len(), 1, "{suffix}");
        assert!(!nodes("Cell", view).is_empty(), "{suffix}");
    }
}

fn grid_pointer_press(
    view: &mut VisualTestContext,
    cell: &'static str,
    modifiers: Modifiers,
    expected_focus: &str,
) {
    let at = view
        .debug_bounds(cell)
        .unwrap_or_else(|| panic!("no {cell}"))
        .center();
    view.simulate_mouse_down(at, gpui::MouseButton::Left, modifiers);
    view.run_until_parked();
    let current = focused(view);
    assert_eq!(current["label"], expected_focus, "on pointer down");
    if !current["selected"].is_null() {
        assert_eq!(
            current["selected"], true,
            "selection must update before release"
        );
    }
    view.simulate_mouse_up(at, gpui::MouseButton::Left, modifiers);
    view.run_until_parked();
}

#[gpui::test]
fn grid_seats_navigates_rows_and_follows_pointer_down(cx: &mut TestAppContext) {
    let view = mount("behaviors/grid-focus", cx);
    assert_eq!(nodes("Grid", view)[0]["label"], "Seats");
    assert_eq!(nodes("Row", view).len(), 3);
    assert_eq!(nodes("Cell", view).len(), 18);
    for (key, seat) in [
        ("tab", "Seat A1"),
        ("down", "Seat B1"),
        ("end", "Seat B6"),
        ("home", "Seat B1"),
        ("ctrl-end", "Seat C6"),
        ("ctrl-home", "Seat A1"),
    ] {
        press(key, view);
        assert_eq!(focused(view)["label"], seat, "{key}");
    }
    grid_pointer_press(view, "grid-1-2", Modifiers::none(), "Seat B3");
    press("right", view);
    assert_eq!(focused(view)["label"], "Seat B4");
    assert!(
        nodes("Cell", view)
            .iter()
            .all(|cell| cell["selected"].is_null())
    );
}

#[gpui::test]
fn grid_theater_skips_taken_seats_on_key_and_pointer_down(cx: &mut TestAppContext) {
    let view = mount("behaviors/grid-focus-disabled", cx);
    assert_eq!(nodes("Grid", view)[0]["label"], "Theater");
    assert_eq!(nodes("Cell", view).len(), 18);
    let mut taken: Vec<_> = nodes("Cell", view)
        .into_iter()
        // GPUI's debug tree omits is_disabled. Check the labels here and actual
        // exclusion from pointer and keyboard navigation below.
        .filter(|cell| {
            cell["label"]
                .as_str()
                .is_some_and(|name| name.ends_with(", taken"))
        })
        .map(|cell| cell["label"].as_str().unwrap().to_owned())
        .collect();
    taken.sort();
    assert_eq!(
        taken,
        [
            "Seat A2, taken",
            "Seat A3, taken",
            "Seat B4, taken",
            "Seat C1, taken",
            "Seat C5, taken"
        ]
    );
    press("tab right", view);
    assert_eq!(focused(view)["label"], "Seat A4");
    grid_pointer_press(view, "grid-0-2", Modifiers::none(), "Seat A4");
    press("down", view);
    assert_eq!(focused(view)["label"], "Seat C4");
    press("home", view);
    assert_eq!(focused(view)["label"], "Seat C2");
    grid_pointer_press(view, "grid-1-4", Modifiers::none(), "Seat B5");
    assert!(
        nodes("Cell", view)
            .iter()
            .all(|cell| cell["selected"].is_null())
    );
}

#[gpui::test]
fn grid_sheet_extends_one_anchor_with_shift_pointer_and_keys(cx: &mut TestAppContext) {
    fn selected(view: &mut VisualTestContext) -> Vec<String> {
        let mut cells: Vec<_> = nodes("Cell", view)
            .into_iter()
            .filter(|cell| cell["selected"] == true)
            .map(|cell| cell["label"].as_str().unwrap().to_owned())
            .collect();
        cells.sort();
        cells
    }

    let view = mount("behaviors/grid-focus-range", cx);
    assert_eq!(nodes("Grid", view)[0]["label"], "Sheet");
    assert!(selected(view).is_empty());
    grid_pointer_press(view, "grid-1-1", Modifiers::none(), "B2");
    assert_eq!(selected(view), ["B2"]);
    grid_pointer_press(
        view,
        "grid-2-2",
        Modifiers {
            shift: true,
            ..Modifiers::none()
        },
        "C3",
    );
    assert_eq!(selected(view), ["B2", "B3", "C2", "C3"]);
    press("shift-right", view);
    assert_eq!(focused(view)["label"], "D3");
    assert_eq!(selected(view), ["B2", "B3", "C2", "C3", "D2", "D3"]);
    press("up", view);
    assert_eq!(focused(view)["label"], "D2");
    assert_eq!(selected(view), ["D2"]);
}

#[gpui::test]
fn grid_departures_mounts_six_rows_and_reveals_the_focused_page(cx: &mut TestAppContext) {
    let view = mount("behaviors/grid-focus-reveal", cx);
    assert_eq!(nodes("Grid", view)[0]["label"], "Departures");
    assert_eq!(nodes("Row", view).len(), 6);
    assert_eq!(nodes("Cell", view).len(), 18);
    assert!(view.debug_bounds("grid-6-0").is_none());
    press("tab", view);
    assert_eq!(focused(view)["label"], "06:00");
    press("pagedown", view);
    next_frame(view);
    assert_eq!(focused(view)["label"], "06:42");
    assert_eq!(nodes("Row", view).len(), 6);
    assert!(view.debug_bounds("grid-0-0").is_none());
    press("pageup", view);
    next_frame(view);
    assert_eq!(focused(view)["label"], "06:00");
    assert!(view.debug_bounds("grid-6-0").is_none());

    press("ctrl-end", view);
    next_frame(view);
    assert_eq!(focused(view)["label"], "Platform 4");
    assert!(view.debug_bounds("grid-99-2").is_some());
    press("ctrl-home", view);
    next_frame(view);
    assert_eq!(focused(view)["label"], "06:00");
    assert!(view.debug_bounds("grid-99-2").is_none());
    grid_pointer_press(view, "grid-2-1", Modifiers::none(), "Bath");
    assert!(
        nodes("Cell", view)
            .iter()
            .all(|cell| cell["selected"].is_null())
    );
}

#[gpui::test]
fn focus_demo_grid_access_toggles_the_initial_grant_on_space_release(cx: &mut TestAppContext) {
    let view = mount("behaviors/grid-focus-access", cx);
    let grids = nodes("Grid", view);
    assert_eq!(grids.len(), 1);
    assert_eq!(grids[0]["label"], "Permissions by role");
    assert_eq!(nodes("Row", view).len(), 7);
    assert_eq!(nodes("ColumnHeader", view).len(), 5);
    assert_eq!(nodes("RowHeader", view).len(), 6);
    assert_eq!(nodes("Cell", view).len(), 24);
    let grants = nodes("CheckBox", view);
    assert_eq!(grants.len(), 24);
    assert_eq!(
        grants
            .iter()
            .filter(|grant| grant["toggled"] == "True")
            .count(),
        15
    );

    press("tab", view);
    assert_eq!(focused(view)["label"], "Viewer, View");
    assert_eq!(focused(view)["toggled"], "True");
    press("enter", view);
    assert_eq!(focused(view)["toggled"], "True");
    press("space", view);
    assert_eq!(focused(view)["toggled"], "True");
    view.simulate_event(gpui::KeyUpEvent {
        keystroke: gpui::Keystroke::parse("space").unwrap(),
    });
    view.run_until_parked();
    assert_eq!(focused(view)["toggled"], "False");
}

#[gpui::test]
fn focus_demo_grid_access_reaches_locked_grants_and_navigates_after_a_click(
    cx: &mut TestAppContext,
) {
    let view = mount("behaviors/grid-focus-access", cx);
    press("tab right right right", view);
    assert_eq!(focused(view)["label"], "Owner, View");
    assert_eq!(focused(view)["toggled"], "True");

    press("space", view);
    view.simulate_event(gpui::KeyUpEvent {
        keystroke: gpui::Keystroke::parse("space").unwrap(),
    });
    view.run_until_parked();
    assert_eq!(focused(view)["toggled"], "True");
    click("Owner, View", view);
    assert_eq!(focused(view)["label"], "Owner, View");
    assert_eq!(focused(view)["toggled"], "True");

    click("Editor, Publish", view);
    assert_eq!(focused(view)["label"], "Editor, Publish");
    assert_eq!(focused(view)["toggled"], "True");
    press("left", view);
    assert_eq!(focused(view)["label"], "Viewer, Publish");
    assert_eq!(focused(view)["toggled"], "False");
}

#[gpui::test]
fn grid_month_moves_focus_between_months_without_changing_the_picked_day(cx: &mut TestAppContext) {
    fn picked(view: &mut VisualTestContext) -> Vec<String> {
        nodes("Cell", view)
            .into_iter()
            .filter(|day| day["selected"] == true)
            .map(|day| day["label"].as_str().unwrap().to_owned())
            .collect()
    }

    let view = mount("behaviors/grid-focus-month", cx);
    assert_eq!(nodes("Grid", view)[0]["label"], "June 2026");
    assert_eq!(nodes("Row", view).len(), 7);
    assert_eq!(nodes("Cell", view).len(), 42);
    let headers = nodes("ColumnHeader", view);
    assert_eq!(headers.len(), 7);
    for name in ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"] {
        assert!(headers.iter().any(|header| header["label"] == name));
    }
    assert_eq!(picked(view), ["Saturday, June 13, Picnic"]);
    press("tab tab tab", view);
    assert_eq!(focused(view)["label"], "Saturday, June 13, Picnic");
    press("right", view);
    assert_eq!(focused(view)["label"], "Sunday, June 14");
    assert_eq!(focused(view)["selected"], false);
    assert_eq!(picked(view), ["Saturday, June 13, Picnic"]);
    press("pagedown", view);
    settle_recovery(view);
    assert_eq!(nodes("Grid", view)[0]["label"], "July 2026");
    assert_eq!(focused(view)["label"], "Tuesday, July 14");
    assert_eq!(
        nodes("Status", view)[0]["label"],
        "Saturday, June 13, Picnic"
    );

    let at = view.debug_bounds("2026-07-15").unwrap().center();
    view.simulate_mouse_down(at, gpui::MouseButton::Left, Modifiers::none());
    view.run_until_parked();
    assert_eq!(focused(view)["label"], "Wednesday, July 15, Camping");
    assert_eq!(focused(view)["selected"], false);
    view.simulate_mouse_up(at, gpui::MouseButton::Left, Modifiers::none());
    settle_recovery(view);
    assert_eq!(picked(view), ["Wednesday, July 15, Camping"]);

    click("Previous month", view);
    settle_recovery(view);
    assert_eq!(focused(view)["label"], "Previous month");
    assert_eq!(nodes("Grid", view)[0]["label"], "June 2026");
    assert_eq!(
        nodes("Status", view)[0]["label"],
        "Wednesday, July 15, Camping"
    );
    press("tab tab", view);
    assert_eq!(focused(view)["label"], "Monday, June 15");
    press("enter", view);
    assert_eq!(picked(view), ["Monday, June 15"]);
    assert_eq!(
        nodes("Status", view)[0]["label"],
        "Monday, June 15, Nothing planned"
    );

    click("2026-07-04", view);
    settle_recovery(view);
    assert_eq!(nodes("Grid", view)[0]["label"], "July 2026");
    assert_eq!(focused(view)["label"], "Saturday, July 4, Fireworks");
    assert_eq!(picked(view), ["Saturday, July 4, Fireworks"]);
}

#[gpui::test]
fn grid_budget_commits_valid_edits_cancels_and_keeps_totals_read_only(cx: &mut TestAppContext) {
    let view = mount("behaviors/grid-focus-budget", cx);
    assert_eq!(nodes("Grid", view)[0]["label"], "Budget, in dollars");
    assert_eq!(nodes("Cell", view).len(), 28);
    assert_eq!(nodes("ColumnHeader", view).len(), 5);
    assert_eq!(nodes("RowHeader", view).len(), 7);
    press("tab", view);
    assert_eq!(focused(view)["label"], "Rent, Jan, $1,200");
    press("f2", view);
    next_frame(view);
    assert_eq!(focused(view)["label"], "Rent, Jan");
    assert_eq!(focused(view)["value"], "1200");
    view.simulate_input("$1,350.4");
    view.run_until_parked();
    assert_eq!(focused(view)["value"], "$1,350.4");
    press("tab", view);
    settle_recovery(view);
    assert_eq!(focused(view)["label"], "Rent, Feb, $1,200");

    press("enter", view);
    next_frame(view);
    assert_eq!(focused(view)["label"], "Rent, Feb");
    view.simulate_input("invalid");
    view.run_until_parked();
    assert_eq!(focused(view)["value"], "invalid");
    press("shift-tab", view);
    settle_recovery(view);
    assert_eq!(focused(view)["label"], "Rent, Jan, $1,350");

    press("7", view);
    next_frame(view);
    assert_eq!(focused(view)["value"], "7");
    press("escape", view);
    settle_recovery(view);
    assert_eq!(focused(view)["label"], "Rent, Jan, $1,350");

    press("down enter", view);
    next_frame(view);
    assert_eq!(focused(view)["label"], "Food, Jan");
    view.simulate_input("425");
    view.run_until_parked();
    press("shift-enter", view);
    settle_recovery(view);
    assert_eq!(focused(view)["label"], "Rent, Jan, $1,350");
    let cells = nodes("Cell", view);
    for label in [
        "Rent, Feb, $1,200",
        "Food, Jan, $425",
        "Rent, Total, $3,750",
        "Total, Jan, $2,455",
        "Total, Total, $7,132",
    ] {
        assert!(
            cells.iter().any(|cell| cell["label"] == label),
            "missing {label}"
        );
    }
    assert!(cells.iter().all(|cell| cell["selected"].is_null()));

    grid_pointer_press(view, "grid-0-3", Modifiers::none(), "Rent, Total, $3,750");
    press("enter f2 7", view);
    next_frame(view);
    assert_eq!(focused(view)["label"], "Rent, Total, $3,750");
    assert_eq!(focused(view)["role"], "Cell");
}

#[gpui::test]
fn grid_budget_double_click_edits_and_focus_out_saves_before_moving(cx: &mut TestAppContext) {
    let view = mount("behaviors/grid-focus-budget", cx);
    let at = view.debug_bounds("grid-5-2").unwrap().center();
    view.simulate_event(gpui::MouseDownEvent {
        button: gpui::MouseButton::Left,
        position: at,
        click_count: 2,
        ..Default::default()
    });
    view.simulate_mouse_up(at, gpui::MouseButton::Left, Modifiers::none());
    next_frame(view);
    assert_eq!(focused(view)["label"], "Savings, Mar");
    view.simulate_input("350");
    click("grid-0-2", view);
    settle_recovery(view);
    assert_eq!(focused(view)["label"], "Rent, Mar, $1,200");
    assert!(
        nodes("Cell", view)
            .iter()
            .any(|cell| cell["label"] == "Savings, Mar, $350")
    );
    press("9 tab", view);
    settle_recovery(view);
    assert_eq!(focused(view)["label"], "Rent, Total, $2,409");
    click("grid-5-2", view);
    press("5 enter", view);
    settle_recovery(view);
    assert_eq!(focused(view)["label"], "Total, Mar, $853");
}

#[gpui::test]
fn focus_demo_spatial_notes_follow_their_physical_positions(cx: &mut TestAppContext) {
    let view = mount("behaviors/spatial-focus", cx);
    let call = view.debug_bounds("Call Hollis").unwrap();
    let gym = view.debug_bounds("Gym").unwrap();
    assert!(
        call.size.width > gym.size.width,
        "note text must size each card"
    );
    press("tab", view);
    assert_eq!(focused(view)["label"], "Call Hollis");
    // System and web fonts put these two candidates within a few pixels
    // of a tie. Both are in the cone, and Ship docs wins an exact tie.
    let mut score = |name| {
        let delta = view.debug_bounds(name).unwrap().center() - call.center();
        assert!(delta.x >= delta.y.abs());
        delta.x + delta.y.abs() * 2.
    };
    let nearest = if score("Lunch") < score("Ship docs") {
        "Lunch"
    } else {
        "Ship docs"
    };
    press("right", view);
    assert_eq!(focused(view)["label"], nearest);
    view.simulate_resize(gpui::size(gpui::px(260.), gpui::px(410.)));
    view.run_until_parked();
    press("home right", view);
    assert_eq!(focused(view)["label"], "Ship docs");
    press("end", view);
    assert_eq!(focused(view)["label"], "Gym");
    click("Lunch", view);
    assert_eq!(focused(view)["label"], "Lunch");
    press("home", view);
    assert_eq!(focused(view)["label"], "Call Hollis");
    assert!(focused(view)["selected"].is_null());
}

#[gpui::test]
fn spatial_city_buttons_and_focused_map_use_the_same_coordinates(cx: &mut TestAppContext) {
    let view = mount("behaviors/nearest-city", cx);
    let map = |view: &mut VisualTestContext| nodes("Image", view)[0]["label"].clone();
    assert_eq!(map(view), "Map, Paris chosen");
    press("tab", view);
    assert_eq!(focused(view)["label"], "North");
    press("enter", view);
    assert_eq!(map(view), "Map, London chosen");
    click("South", view);
    assert_eq!(focused(view)["label"], "South");
    assert_eq!(map(view), "Map, Paris chosen");
    press("tab", view);
    assert_eq!(focused(view)["label"], "Map, Paris chosen");
    press("down", view);
    assert_eq!(focused(view)["label"], "Map, Lisbon chosen");
    press("up right", view);
    assert_eq!(focused(view)["label"], "Map, Vienna chosen");
    press("home end", view);
    assert_eq!(focused(view)["label"], "Map, Vienna chosen");
}

#[gpui::test]
fn focus_demos_mount_spatial_fixtures(cx: &mut TestAppContext) {
    for (name, count) in [
        ("nearest-city", 4),
        ("spatial-seats", 40),
        ("spatial-shelves", 24),
        ("spatial-tiles", 7),
    ] {
        let view = mount(&format!("behaviors/{name}"), cx);
        assert_eq!(nodes("Button", view).len(), count, "{name}");
    }
}

#[gpui::test]
fn spatial_shelves_keep_horizontal_navigation_local_and_reveal_posters(cx: &mut TestAppContext) {
    let view = mount("behaviors/spatial-shelves", cx);
    let bounds = |name: &'static str, view: &mut VisualTestContext| {
        view.debug_bounds(name)
            .unwrap_or_else(|| panic!("no {name}"))
    };

    press("tab left", view);
    assert_eq!(focused(view)["label"], "The Paper Kite");
    let center = bounds("The Paper Kite", view).center().x;
    let mut distance =
        |poster: &'static str| f32::from(bounds(poster, view).center().x - center).abs();
    let closest = [
        "Moth Season",
        "Tin Robot Summer",
        "The Slow Train North",
        "Glass Garden",
        "Pocket Atlas",
        "Small Hours",
        "Copper Moon",
        "Bright Static",
        "Winter Bees",
        "Third Floor Left",
    ]
    .into_iter()
    .min_by(|a, b| distance(a).total_cmp(&distance(b)))
    .unwrap();
    press("down", view);
    assert_eq!(focused(view)["label"], closest);
    press("home left", view);
    assert_eq!(focused(view)["label"], "Moth Season");
    assert!(bounds("Third Floor Left", view).right() > bounds("shelf-1", view).right());

    press("end", view);
    assert_eq!(focused(view)["label"], "Third Floor Left");
    assert!(bounds("Third Floor Left", view).right() <= bounds("shelf-1", view).right());
    press("right", view);
    assert_eq!(focused(view)["label"], "Third Floor Left");
    // The second shelf has scrolled, the third has not. Ignoring the
    // scroll offset would make Echo Room win regardless of viewport width.
    let center = bounds("Third Floor Left", view).center().x;
    let nearest = [
        "Kettle",
        "Two Umbrellas",
        "Night Bus Home",
        "Sandbox",
        "The Last Postcard",
        "Fold",
        "Paper Boats",
        "Echo Room",
    ]
    .into_iter()
    .min_by_key(|name| (bounds(name, view).center().x - center).abs())
    .unwrap();
    assert_ne!(nearest, "Echo Room");
    press("down", view);
    assert_eq!(focused(view)["label"], nearest);
    press("up", view);
    assert_eq!(focused(view)["label"], "Third Floor Left");
    press("home", view);
    assert_eq!(focused(view)["label"], "Moth Season");
    assert!(bounds("Moth Season", view).left() >= bounds("shelf-1", view).left());
}

#[gpui::test]
fn spatial_shelves_toggle_a_saved_poster_with_enter_and_click(cx: &mut TestAppContext) {
    let view = mount("behaviors/spatial-shelves", cx);
    press("tab right right", view);
    assert_eq!(focused(view)["label"], "Quiet Orbit");
    assert_eq!(focused(view)["toggled"], "True");

    press("enter", view);
    assert_eq!(focused(view)["label"], "Quiet Orbit");
    assert_eq!(focused(view)["toggled"], "False");
    wait(100, view);
    assert!(
        nodes("Status", view)
            .iter()
            .any(|node| node["label"] == "Quiet Orbit removed from My List.")
    );

    click("Quiet Orbit", view);
    assert_eq!(focused(view)["label"], "Quiet Orbit");
    assert_eq!(focused(view)["toggled"], "True");
    wait(100, view);
    assert!(
        nodes("Status", view)
            .iter()
            .any(|node| node["label"] == "Quiet Orbit added to My List.")
    );
    click("Salt and Cedar", view);
    assert_eq!(focused(view)["label"], "Salt and Cedar");
    assert_eq!(focused(view)["toggled"], "True");
    press("left", view);
    assert_eq!(focused(view)["label"], "The Paper Kite");
}

#[gpui::test]
fn spatial_seats_navigate_by_row_and_angle_including_taken_seats(cx: &mut TestAppContext) {
    let view = mount("behaviors/spatial-seats", cx);
    press("tab right", view);
    assert_eq!(focused(view)["label"], "Row A, seat 2, taken");
    assert!(focused(view)["toggled"].is_null());
    press("enter", view);
    assert_eq!(nodes("Status", view)[0]["label"], "C4, C5 · $36");

    press("right", view);
    assert_eq!(focused(view)["label"], "Row A, seat 3");
    assert_eq!(focused(view)["toggled"], "False");
    press("down", view);
    assert_eq!(focused(view)["label"], "Row B, seat 4, taken");
    assert!(focused(view)["toggled"].is_null());
    click("B4", view);
    assert_eq!(nodes("Status", view)[0]["label"], "C4, C5 · $36");
    press("up left", view);
    assert_eq!(focused(view)["label"], "Row A, seat 2, taken");

    // Screen centers alone would choose B2. The unrolled angle chooses B1.
    press("home down", view);
    assert_eq!(focused(view)["label"], "Row B, seat 1");
    for width in [320., 600.] {
        view.simulate_resize(gpui::size(gpui::px(width), gpui::px(410.)));
        view.run_until_parked();
        let edge = view.debug_bounds("E1").unwrap();
        let left = view.debug_bounds("E6").unwrap();
        let right = view.debug_bounds("E7").unwrap();
        let adjacent = view.debug_bounds("E8").unwrap();
        assert!(edge.left() >= gpui::px(0.));
        assert!(view.debug_bounds("E12").unwrap().right() <= gpui::px(width));
        assert!(edge.top() < left.top());
        assert!(right.left() - left.right() > adjacent.left() - right.right());
        assert_eq!(focused(view)["label"], "Row B, seat 1");
    }
}

#[gpui::test]
fn spatial_seats_keep_ticket_order_and_recalculate_the_total(cx: &mut TestAppContext) {
    let view = mount("behaviors/spatial-seats", cx);
    let total = |view: &mut VisualTestContext| nodes("Status", view)[0]["label"].clone();
    assert_eq!(total(view), "C4, C5 · $36");
    assert_eq!(
        nodes("Button", view)
            .iter()
            .find(|seat| seat["label"] == "Row C, seat 4")
            .unwrap()["toggled"],
        "True"
    );

    press("tab enter", view);
    assert_eq!(focused(view)["label"], "Row A, seat 1");
    assert_eq!(focused(view)["toggled"], "True");
    assert_eq!(total(view), "C4, C5, A1 · $54");

    click("C4", view);
    assert_eq!(focused(view)["toggled"], "False");
    assert_eq!(total(view), "C5, A1 · $36");
    click("D3", view);
    assert_eq!(total(view), "C5, A1, D3 · $48");
    click("C4", view);
    assert_eq!(total(view), "C5, A1, D3, C4 · $66");

    for seat in ["C5", "A1", "C4"] {
        click(seat, view);
    }
    assert_eq!(total(view), "D3 · $12");
    click("D3", view);
    assert_eq!(total(view), "No seats chosen");
}

#[gpui::test]
fn spatial_tiles_follow_the_responsive_grid_and_retain_state(cx: &mut TestAppContext) {
    let view = mount("behaviors/spatial-tiles", cx);
    let resize = |width: f32, view: &mut VisualTestContext| {
        view.simulate_resize(gpui::size(gpui::px(width), gpui::px(410.)));
        view.run_until_parked();
    };
    let check_focus = |label: &str, toggled: &str, view: &mut VisualTestContext| {
        let tile = focused(view);
        assert_eq!(tile["label"], label);
        assert_eq!(tile["toggled"], toggled);
    };

    resize(399., view);
    let thermostat = view.debug_bounds("thermostat").unwrap();
    let fan = view.debug_bounds("fan").unwrap();
    assert_eq!(thermostat.size.height, gpui::px(168.));
    assert_eq!(fan.top(), thermostat.bottom() + gpui::px(8.));
    assert!(view.debug_bounds("speaker").unwrap().bottom() > gpui::px(410.));
    press("tab right", view);
    check_focus("Thermostat Heating to 21°", "True", view);
    press("enter", view);
    check_focus("Thermostat Off", "False", view);

    resize(400., view);
    check_focus("Thermostat Off", "False", view);
    let thermostat = view.debug_bounds("thermostat").unwrap();
    let fan = view.debug_bounds("fan").unwrap();
    assert_eq!(fan.top(), thermostat.top());
    assert!(fan.left() >= thermostat.right());
    press("right", view);
    check_focus("Bedroom Fan Off", "False", view);
    click("fan", view);
    check_focus("Bedroom Fan Low", "True", view);

    press("end", view);
    check_focus("Speaker Paused", "False", view);
    resize(399., view);
    check_focus("Speaker Paused", "False", view);
    assert!(view.debug_bounds("speaker").unwrap().bottom() <= gpui::px(410.));
    // Speaker overlaps both the kitchen and living room horizontally.
    // The signed distance to the living room's lower edge is smaller.
    press("up", view);
    check_focus("Living Room Off", "False", view);
    press("up", view);
    check_focus("Bedroom Fan Low", "True", view);
    press("right", view);
    check_focus("Front Door Locked", "True", view);
    press("left", view);
    check_focus("Bedroom Fan Low", "True", view);
    press("home", view);
    assert!(view.debug_bounds("thermostat").unwrap().top() >= gpui::px(24.));
    check_focus("Thermostat Off", "False", view);
    assert!(
        nodes("Button", view)
            .iter()
            .any(|tile| tile["label"] == "Bedroom Fan Low" && tile["toggled"] == "True")
    );
}

#[gpui::test]
fn shortcut_demo_moves_and_archives_inbox_messages(cx: &mut TestAppContext) {
    let view = mount("shortcuts/inbox", cx);
    press("tab j", view);
    let selected = nodes("ListBoxOption", view)
        .into_iter()
        .find(|node| node["selected"] == true)
        .expect("selected message");
    assert_eq!(selected["label"], "Billing: Your March invoice is ready");
    press("s", view);
    assert!(
        nodes("ListBoxOption", view)
            .iter()
            .any(|node| node["selected"] == true
                && node["label"] == "Billing: Your March invoice is ready, Starred")
    );
    press("e", view);
    assert_eq!(nodes("ListBoxOption", view).len(), 3);
    press("e e e", view);
    assert!(nodes("ListBoxOption", view).is_empty());
}

#[gpui::test]
fn shortcut_demos_mount_six_native_registries(cx: &mut TestAppContext) {
    for name in ["basic", "inbox", "keys", "player", "quick-add", "scope"] {
        let view = mount(&format!("shortcuts/{name}"), cx);
        assert!(view.debug_bounds("shortcut-fixture").is_some(), "{name}");
    }
}

fn assert_reorder_options(label: &str, titles: &[&'static str], view: &mut VisualTestContext) {
    let lists = nodes("ListBox", view);
    assert_eq!(lists.len(), 1);
    assert_eq!(lists[0]["label"], label);
    let options = nodes("ListBoxOption", view);
    assert_eq!(options.len(), titles.len());
    for title in titles {
        assert!(options.iter().any(|option| option["label"] == *title));
        assert!(view.debug_bounds(title).is_some(), "{title}");
    }
}

fn assert_vertical_reorder_order(titles: &[&'static str], view: &mut VisualTestContext) {
    let positions: Vec<_> = titles
        .iter()
        .map(|title| view.debug_bounds(title).unwrap().top())
        .collect();
    assert!(
        positions.windows(2).all(|pair| pair[0] < pair[1]),
        "{titles:?}"
    );
}

#[gpui::test]
fn vertical_reorder_ranking_projects_cancels_and_drops(cx: &mut TestAppContext) {
    let view = mount("behaviors/reorder", cx);
    let initial = ["Spring", "Summer", "Autumn", "Winter"];
    let moved = ["Summer", "Spring", "Autumn", "Winter"];
    assert_reorder_options("Favorite seasons", &initial, view);
    assert_vertical_reorder_order(&initial, view);
    press("tab down", view);
    assert_eq!(focused(view)["label"], "Summer");
    assert_vertical_reorder_order(&initial, view);
    press("up space down", view);
    assert_vertical_reorder_order(&moved, view);
    assert_eq!(focused(view)["label"], "Spring");
    assert_eq!(focused(view)["selected"], true);
    press("escape", view);
    assert_vertical_reorder_order(&initial, view);
    assert_eq!(focused(view)["label"], "Spring");
    assert_eq!(focused(view)["selected"], false);
    press("space down space", view);
    assert_vertical_reorder_order(&moved, view);
    assert_eq!(focused(view)["label"], "Spring");
    assert_eq!(focused(view)["selected"], false);
    wait(100, view);
    assert!(nodes("Status", view).iter().any(|node| {
        node["label"]
            .as_str()
            .is_some_and(|label| label.contains("Spring") && label.contains('2'))
    }));
}

#[gpui::test]
fn vertical_reorder_ranking_pointer_drops_after_the_next_season(cx: &mut TestAppContext) {
    let view = mount("behaviors/reorder", cx);
    let start = view.debug_bounds("Spring").unwrap().center();
    let end =
        view.debug_bounds("Summer").unwrap().center() + gpui::point(gpui::px(0.), gpui::px(4.));
    let moved = ["Summer", "Spring", "Autumn", "Winter"];
    let mods = Modifiers::none();
    view.simulate_mouse_move(start, None, mods);
    view.simulate_mouse_down(start, gpui::MouseButton::Left, mods);
    view.simulate_mouse_move(end, gpui::MouseButton::Left, mods);
    view.update(|window, cx| window.simulate_next_frame(cx));
    gpui_ui_sdk::testing::settle(view);
    assert_eq!(focused(view)["label"], "Spring");
    assert_eq!(view.debug_bounds("Spring").unwrap().center().y, end.y);
    assert_eq!(focused(view)["selected"], true);
    view.simulate_mouse_up(end, gpui::MouseButton::Left, mods);
    view.run_until_parked();
    assert_vertical_reorder_order(&moved, view);
    assert_eq!(focused(view)["selected"], false);
}

#[gpui::test]
fn vertical_reorder_tracks_can_move_across_the_pinned_track(cx: &mut TestAppContext) {
    let view = mount("behaviors/reorder-messages", cx);
    let initial = ["Intro", "Tides", "Ember", "Static"];
    let moved = ["Tides", "Intro", "Ember", "Static"];
    assert_reorder_options("Tracks", &initial, view);
    assert_vertical_reorder_order(&initial, view);
    press("tab", view);
    assert_eq!(focused(view)["label"], "Intro");
    press("space down", view);
    assert_eq!(focused(view)["label"], "Tides");
    assert_eq!(focused(view)["selected"], false);
    assert_vertical_reorder_order(&initial, view);
    press("space up", view);
    assert_vertical_reorder_order(&moved, view);
    assert_eq!(focused(view)["label"], "Tides");
    assert_eq!(focused(view)["selected"], true);
    wait(100, view);
    assert!(
        nodes("Status", view)
            .iter()
            .any(|node| node["label"] == "Tides, track 1.")
    );
    press("escape", view);
    assert_vertical_reorder_order(&initial, view);
    assert_eq!(focused(view)["label"], "Tides");
    press("enter up enter", view);
    assert_vertical_reorder_order(&moved, view);
    assert_eq!(focused(view)["selected"], false);
}

#[gpui::test]
fn vertical_reorder_play_queue_announces_the_new_next_song(cx: &mut TestAppContext) {
    let view = mount("behaviors/reorder-queue", cx);
    let initial = [
        "Paper Boats",
        "Night Bus Home",
        "Salt and Honey",
        "Open Windows",
        "Kite Weather",
    ];
    let moved = [
        "Night Bus Home",
        "Paper Boats",
        "Salt and Honey",
        "Open Windows",
        "Kite Weather",
    ];
    assert_reorder_options("Next up", &initial, view);
    assert_vertical_reorder_order(&initial, view);
    for width in [480., 479., 320., 584.] {
        view.simulate_resize(gpui::size(gpui::px(width), gpui::px(460.)));
        gpui_ui_sdk::testing::settle(view);
        let now = view.debug_bounds("Now Playing").unwrap();
        let first = view.debug_bounds("Paper Boats").unwrap();
        let last = view.debug_bounds("Kite Weather").unwrap();
        if width >= 480. {
            assert!(first.left() >= now.right(), "{width} {first:?} {now:?}");
        } else {
            assert!(first.top() >= now.bottom(), "{width} {first:?} {now:?}");
        }
        assert!(
            last.bottom() <= gpui::px(460.) && last.right() <= gpui::px(width),
            "{width} {last:?}"
        );
    }
    press("tab", view);
    assert_eq!(focused(view)["label"], "Paper Boats");
    press("down", view);
    assert_eq!(focused(view)["label"], "Night Bus Home");
    assert_vertical_reorder_order(&initial, view);
    press("space up", view);
    assert_vertical_reorder_order(&moved, view);
    assert_eq!(focused(view)["label"], "Night Bus Home");
    assert_eq!(focused(view)["selected"], true);
    press("escape", view);
    assert_vertical_reorder_order(&initial, view);
    assert_eq!(focused(view)["label"], "Night Bus Home");
    press("space up space", view);
    assert_vertical_reorder_order(&moved, view);
    assert_eq!(focused(view)["selected"], false);
    wait(100, view);
    assert!(
        nodes("Status", view)
            .iter()
            .any(|node| node["label"] == "Night Bus Home plays next.")
    );
}

fn assert_grid_reorder_positions(
    titles: &[&'static str],
    columns: usize,
    view: &mut VisualTestContext,
) {
    let bounds: Vec<_> = titles
        .iter()
        .map(|title| {
            view.debug_bounds(title)
                .unwrap_or_else(|| panic!("no {title}"))
        })
        .collect();
    for (index, tile) in bounds.iter().enumerate() {
        let column = index % columns;
        let row_start = index - column;
        assert_eq!(tile.left(), bounds[column].left(), "{}", titles[index]);
        assert_eq!(tile.top(), bounds[row_start].top(), "{}", titles[index]);
        if column > 0 {
            assert!(
                tile.left() >= bounds[index - 1].right(),
                "{}",
                titles[index]
            );
        }
        if index >= columns {
            assert!(
                tile.top() >= bounds[index - columns].bottom(),
                "{}",
                titles[index]
            );
        }
    }
}

#[gpui::test]
fn grid_reorder_album_pointer_follows_both_axes_and_drops_on_harbor(cx: &mut TestAppContext) {
    let view = mount("behaviors/reorder-grid", cx);
    let start = view.debug_bounds("Dawn").unwrap().center();
    let end =
        view.debug_bounds("Harbor").unwrap().center() + gpui::point(gpui::px(4.), gpui::px(4.));
    let mods = Modifiers::none();
    view.simulate_mouse_move(start, None, mods);
    view.simulate_mouse_down(start, gpui::MouseButton::Left, mods);
    view.simulate_mouse_move(end, gpui::MouseButton::Left, mods);
    view.update(|window, cx| window.simulate_next_frame(cx));
    gpui_ui_sdk::testing::settle(view);
    assert_eq!(focused(view)["label"], "Dawn");
    assert_eq!(focused(view)["selected"], true);
    assert_eq!(view.debug_bounds("Dawn").unwrap().center(), end);
    view.simulate_mouse_up(end, gpui::MouseButton::Left, mods);
    view.run_until_parked();
    assert_grid_reorder_positions(
        &[
            "Dune", "Fern", "Fjord", "Glacier", "Harbor", "Dawn", "Mesa", "Reef",
        ],
        4,
        view,
    );
    assert_eq!(focused(view)["selected"], false);
}

#[gpui::test]
fn grid_reorder_album_uses_four_columns_for_idle_and_grabbed_arrows(cx: &mut TestAppContext) {
    let view = mount("behaviors/reorder-grid", cx);
    let initial = [
        "Dawn", "Dune", "Fern", "Fjord", "Glacier", "Harbor", "Mesa", "Reef",
    ];
    let down = [
        "Dune", "Fern", "Fjord", "Glacier", "Dawn", "Harbor", "Mesa", "Reef",
    ];
    let right = [
        "Dune", "Fern", "Fjord", "Glacier", "Harbor", "Dawn", "Mesa", "Reef",
    ];
    assert_reorder_options("Album", &initial, view);
    assert_grid_reorder_positions(&initial, 4, view);
    let tile = view.debug_bounds("Dawn").unwrap();
    assert_eq!(tile.size.width, tile.size.height);

    press("tab right down", view);
    assert_eq!(focused(view)["label"], "Harbor");
    assert_eq!(focused(view)["selected"], false);
    assert_grid_reorder_positions(&initial, 4, view);

    press("up left space down", view);
    assert_grid_reorder_positions(&down, 4, view);
    assert_eq!(focused(view)["label"], "Dawn");
    assert_eq!(focused(view)["selected"], true);
    press("down right", view);
    assert_grid_reorder_positions(&right, 4, view);
    press("escape", view);
    assert_grid_reorder_positions(&initial, 4, view);
    assert_eq!(focused(view)["label"], "Dawn");
    assert_eq!(focused(view)["selected"], false);

    press("enter down right enter", view);
    assert_grid_reorder_positions(&right, 4, view);
    assert_eq!(focused(view)["label"], "Dawn");
    assert_eq!(focused(view)["selected"], false);
}

#[gpui::test]
fn grid_reorder_apps_uses_the_resized_column_count_during_pickup(cx: &mut TestAppContext) {
    let view = mount("behaviors/reorder-apps", cx);
    let initial = [
        "Mail", "Calendar", "Photos", "Camera", "Maps", "Weather", "Clock", "Notes", "Music",
        "Messages", "Files", "Settings",
    ];
    let narrow_move = [
        "Calendar", "Photos", "Camera", "Mail", "Maps", "Weather", "Clock", "Notes", "Music",
        "Messages", "Files", "Settings",
    ];
    let wide_move = [
        "Calendar", "Photos", "Camera", "Maps", "Weather", "Clock", "Notes", "Mail", "Music",
        "Messages", "Files", "Settings",
    ];
    view.simulate_resize(gpui::size(gpui::px(423.), gpui::px(460.)));
    gpui_ui_sdk::testing::settle(view);
    assert_reorder_options("Apps", &initial, view);
    assert_grid_reorder_positions(&initial, 3, view);
    let mail = view.debug_bounds("Mail").unwrap();
    assert_eq!(mail.size, gpui::size(gpui::px(64.), gpui::px(72.)));
    assert_eq!(
        view.debug_bounds("Maps").unwrap().origin - mail.origin,
        gpui::point(gpui::px(80.), gpui::px(84.))
    );
    press("tab down", view);
    assert_eq!(focused(view)["label"], "Camera");
    assert_eq!(focused(view)["selected"], false);
    assert_grid_reorder_positions(&initial, 3, view);

    press("up space down", view);
    assert_grid_reorder_positions(&narrow_move, 3, view);
    assert_eq!(focused(view)["label"], "Mail");
    assert_eq!(focused(view)["selected"], true);
    view.simulate_resize(gpui::size(gpui::px(424.), gpui::px(460.)));
    gpui_ui_sdk::testing::settle(view);
    assert_grid_reorder_positions(&narrow_move, 4, view);
    assert_eq!(
        view.debug_bounds("Weather").unwrap().origin
            - view.debug_bounds("Calendar").unwrap().origin,
        gpui::point(gpui::px(104.), gpui::px(92.))
    );
    assert_eq!(focused(view)["label"], "Mail");
    assert_eq!(focused(view)["selected"], true);

    press("down", view);
    assert_grid_reorder_positions(&wide_move, 4, view);
    press("escape", view);
    assert_grid_reorder_positions(&initial, 4, view);
    assert_eq!(focused(view)["label"], "Mail");
    assert_eq!(focused(view)["selected"], false);
    press("down", view);
    assert_eq!(focused(view)["label"], "Maps");
    press("up space down down space", view);
    assert_grid_reorder_positions(
        &[
            "Calendar", "Photos", "Camera", "Maps", "Weather", "Clock", "Notes", "Music", "Mail",
            "Messages", "Files", "Settings",
        ],
        4,
        view,
    );
    assert_eq!(focused(view)["label"], "Mail");
    assert_eq!(focused(view)["selected"], false);
}

#[gpui::test]
fn grouped_reorder_drag_gathers_tasks_in_list_order_from_the_second_check(cx: &mut TestAppContext) {
    let view = mount("behaviors/reorder-group", cx);
    click("Select Dark mode", view);
    click("Select Login page", view);
    let start = view.debug_bounds("Dark mode").unwrap().center();
    let end =
        view.debug_bounds("Onboarding").unwrap().center() + gpui::point(gpui::px(0.), gpui::px(6.));
    let mods = Modifiers::none();
    view.simulate_mouse_move(start, None, mods);
    view.simulate_mouse_down(start, gpui::MouseButton::Left, mods);
    view.simulate_mouse_move(end, gpui::MouseButton::Left, mods);
    view.update(|window, cx| window.simulate_next_frame(cx));
    gpui_ui_sdk::testing::settle(view);
    let moved = [
        "Search",
        "Exports",
        "Billing",
        "Onboarding",
        "Login page",
        "Dark mode",
    ];
    assert_vertical_reorder_order(&moved, view);
    view.simulate_mouse_up(end, gpui::MouseButton::Left, mods);
    view.run_until_parked();
    assert_vertical_reorder_order(&moved, view);
    assert_eq!(focused(view)["label"], "Dark mode");
    assert_eq!(
        nodes("CheckBox", view)
            .iter()
            .filter(|tick| tick["toggled"] == "True")
            .count(),
        2
    );
}

#[gpui::test]
fn recipe_reorder_pick_up_defaults_to_the_first_step_before_row_focus(cx: &mut TestAppContext) {
    let view = mount("behaviors/reorder-buttons", cx);
    click("Pick Up", view);
    click("Move down", view);
    click("Drop", view);
    assert_vertical_reorder_order(
        &[
            "Add pasta",
            "Boil water",
            "Make the sauce",
            "Drain",
            "Serve",
        ],
        view,
    );
    // No step has received focus yet, so the first item in the new order gets Tab.
    press("tab tab", view);
    assert_eq!(focused(view)["label"], "Add pasta");
}

#[gpui::test]
fn grouped_reorder_backlog_moves_checked_tasks_as_one_block(cx: &mut TestAppContext) {
    let view = mount("behaviors/reorder-group", cx);
    let initial = [
        "Login page",
        "Search",
        "Dark mode",
        "Exports",
        "Billing",
        "Onboarding",
    ];
    let lists = nodes("List", view);
    assert_eq!(lists.len(), 1);
    assert_eq!(lists[0]["label"], "Backlog");
    assert_eq!(nodes("ListItem", view).len(), initial.len());
    let assert_ticks = |selected: &[&str], view: &mut VisualTestContext| {
        let ticks = nodes("CheckBox", view);
        assert_eq!(ticks.len(), initial.len());
        for task in initial {
            let label = format!("Select {task}");
            let tick = ticks.iter().find(|tick| tick["label"] == label).unwrap();
            assert_eq!(
                tick["toggled"],
                if selected.contains(&task) {
                    "True"
                } else {
                    "False"
                },
                "{label}"
            );
        }
    };

    assert_vertical_reorder_order(&initial, view);
    assert_ticks(&[], view);
    click("Select Login page", view);
    click("Select Dark mode", view);
    assert_ticks(&["Login page", "Dark mode"], view);
    assert_vertical_reorder_order(&initial, view);

    press("tab", view);
    assert_eq!(focused(view)["label"], "Login page");
    press("space end", view);
    assert_vertical_reorder_order(
        &[
            "Search",
            "Exports",
            "Billing",
            "Onboarding",
            "Login page",
            "Dark mode",
        ],
        view,
    );
    press("escape", view);
    assert_vertical_reorder_order(&initial, view);
    assert_eq!(focused(view)["label"], "Login page");
    assert_ticks(&["Login page", "Dark mode"], view);

    press("down", view);
    assert_eq!(focused(view)["label"], "Search");
    press("space end space", view);
    assert_vertical_reorder_order(
        &[
            "Login page",
            "Dark mode",
            "Exports",
            "Billing",
            "Onboarding",
            "Search",
        ],
        view,
    );
    assert_eq!(focused(view)["label"], "Search");
    assert_ticks(&["Login page", "Dark mode"], view);
}

#[gpui::test]
fn recipe_reorder_controls_pick_up_move_cancel_drop_and_send_to_top(cx: &mut TestAppContext) {
    let view = mount("behaviors/reorder-buttons", cx);
    let initial = [
        "Boil water",
        "Add pasta",
        "Make the sauce",
        "Drain",
        "Serve",
    ];
    let moved = [
        "Boil water",
        "Make the sauce",
        "Add pasta",
        "Drain",
        "Serve",
    ];
    assert_reorder_options("Recipe", &initial, view);
    assert_vertical_reorder_order(&initial, view);
    for label in ["Pick Up", "Move up", "Move down", "Drop", "Cancel"] {
        assert!(
            nodes("Button", view)
                .iter()
                .any(|button| button["label"] == label),
            "{label}"
        );
    }

    press("tab", view);
    assert_eq!(focused(view)["label"], "Pick Up");
    press("tab", view);
    assert_eq!(focused(view)["label"], "Boil water");
    press("down", view);
    assert_eq!(focused(view)["label"], "Add pasta");
    for action in ["Move up", "Move down", "Drop", "Cancel"] {
        click(action, view);
    }
    assert_vertical_reorder_order(&initial, view);
    assert_eq!(focused(view)["label"], "Add pasta");
    assert_eq!(focused(view)["selected"], false);

    click("Pick Up", view);
    assert_eq!(focused(view)["selected"], true);
    click("Move down", view);
    assert_vertical_reorder_order(&moved, view);
    click("Pick Up", view);
    assert_vertical_reorder_order(&moved, view);
    assert_eq!(focused(view)["selected"], true);
    click("Move up", view);
    assert_vertical_reorder_order(&initial, view);
    click("Move down", view);
    click("Cancel", view);
    assert_vertical_reorder_order(&initial, view);
    assert_eq!(focused(view)["selected"], false);

    for action in ["Pick Up", "Move down", "Drop"] {
        click(action, view);
    }
    assert_vertical_reorder_order(&moved, view);
    assert_eq!(focused(view)["label"], "Add pasta");
    assert_eq!(focused(view)["selected"], false);
    click("Move Serve to top", view);
    assert_vertical_reorder_order(
        &[
            "Serve",
            "Boil water",
            "Make the sauce",
            "Add pasta",
            "Drain",
        ],
        view,
    );
}

const FORM_REORDER_FIELDS: [&str; 5] = ["Full name", "Email", "Phone", "Preferred date", "Notes"];
const FORM_REORDER_MOVED: [&str; 5] = ["Email", "Phone", "Full name", "Preferred date", "Notes"];

fn assert_form_reorder_required(required: [&str; 2], view: &mut VisualTestContext) {
    let switches = nodes("Switch", view);
    assert_eq!(switches.len(), FORM_REORDER_FIELDS.len());
    for field in FORM_REORDER_FIELDS {
        let label = format!("{field} is required");
        let switch = switches
            .iter()
            .find(|switch| switch["label"] == label)
            .unwrap();
        assert_eq!(
            switch["toggled"],
            if required.contains(&field) {
                "True"
            } else {
                "False"
            },
            "{label}"
        );
    }
}

#[gpui::test]
fn form_reorder_keyboard_preserves_required_state_through_cancel_and_drop(cx: &mut TestAppContext) {
    let view = mount("behaviors/reorder-form", cx);
    let lists = nodes("List", view);
    assert_eq!(lists.len(), 1);
    assert_eq!(lists[0]["label"], "Fields");
    assert_eq!(nodes("Heading", view)[0]["label"], "Booking Request");
    assert_eq!(nodes("ListItem", view).len(), FORM_REORDER_FIELDS.len());
    assert_vertical_reorder_order(&FORM_REORDER_FIELDS, view);
    assert_form_reorder_required(["Full name", "Email"], view);

    press("tab", view);
    assert_eq!(focused(view)["label"], "Reorder Full name");
    press("tab", view);
    assert_eq!(focused(view)["label"], "Full name is required");
    press("space", view);
    assert_eq!(focused(view)["toggled"], "True");
    view.simulate_event(gpui::KeyUpEvent {
        keystroke: gpui::Keystroke::parse("space").unwrap(),
    });
    view.run_until_parked();
    assert_eq!(focused(view)["toggled"], "False");
    assert_vertical_reorder_order(&FORM_REORDER_FIELDS, view);
    click("Phone is required", view);
    assert_form_reorder_required(["Email", "Phone"], view);

    click("Reorder Full name", view);
    assert_eq!(focused(view)["label"], "Reorder Full name");
    press("space down down", view);
    assert_vertical_reorder_order(&FORM_REORDER_MOVED, view);
    assert_eq!(focused(view)["label"], "Reorder Full name");
    assert_form_reorder_required(["Email", "Phone"], view);
    press("escape", view);
    assert_vertical_reorder_order(&FORM_REORDER_FIELDS, view);
    assert_eq!(focused(view)["label"], "Reorder Full name");
    assert_form_reorder_required(["Email", "Phone"], view);

    press("space down down space", view);
    assert_vertical_reorder_order(&FORM_REORDER_MOVED, view);
    assert_eq!(focused(view)["label"], "Reorder Full name");
    press("tab", view);
    assert_eq!(focused(view)["label"], "Full name is required");
    assert_form_reorder_required(["Email", "Phone"], view);
}

#[gpui::test]
fn form_reorder_pointer_uses_the_grip_and_measures_the_destination_field(cx: &mut TestAppContext) {
    let view = mount("behaviors/reorder-form", cx);
    let end =
        view.debug_bounds("Phone").unwrap().center() + gpui::point(gpui::px(0.), gpui::px(6.));
    let drag = |selector: &'static str, order: &[&'static str], view: &mut VisualTestContext| {
        let start = view.debug_bounds(selector).unwrap().center();
        let mods = Modifiers::none();
        view.simulate_mouse_move(start, None, mods);
        view.simulate_mouse_down(start, gpui::MouseButton::Left, mods);
        view.simulate_mouse_move(end, gpui::MouseButton::Left, mods);
        view.update(|window, cx| window.simulate_next_frame(cx));
        gpui_ui_sdk::testing::settle(view);
        view.simulate_mouse_up(end, gpui::MouseButton::Left, mods);
        view.run_until_parked();
        assert_vertical_reorder_order(order, view);
    };
    drag("Full name", &FORM_REORDER_FIELDS, view);
    drag("Reorder Full name", &FORM_REORDER_MOVED, view);
    assert_eq!(focused(view)["label"], "Reorder Full name");
    assert_form_reorder_required(["Full name", "Email"], view);
}

fn preview_group_value(label: &str, view: &mut VisualTestContext) -> Value {
    nodes("Group", view)
        .into_iter()
        .find(|node| node["label"] == label)
        .unwrap_or_else(|| panic!("missing {label} group"))["value"]
        .clone()
}

fn drag_preview_source(
    source: &'static str,
    toward_target: bool,
    cancel: bool,
    view: &mut VisualTestContext,
) {
    let from = view.debug_bounds(source).unwrap().center();
    let target = view.debug_bounds("preview-target-0").unwrap().center();
    let mods = Modifiers::none();
    let to = if toward_target {
        target
    } else {
        from + gpui::point(gpui::px(2.), gpui::px(0.))
    };
    view.simulate_mouse_move(from, None, mods);
    view.simulate_mouse_down(from, gpui::MouseButton::Left, mods);
    view.simulate_mouse_move(to, gpui::MouseButton::Left, mods);
    view.update(|window, cx| window.simulate_next_frame(cx));
    gpui_ui_sdk::testing::settle(view);
    if cancel {
        press("escape", view);
    }
    view.simulate_mouse_up(target, gpui::MouseButton::Left, mods);
    view.run_until_parked();
}

fn file_preview_folder_count(folder: &str, view: &mut VisualTestContext) -> Value {
    nodes("Button", view)
        .into_iter()
        .find(|node| node["label"] == folder)
        .unwrap_or_else(|| panic!("missing {folder} folder"))["value"]
        .clone()
}

#[gpui::test]
fn file_preview_keyboard_wraps_destinations_and_restores_focus(cx: &mut TestAppContext) {
    let view = mount("behaviors/drag-preview-files", cx);
    click("preview-target-0", view);
    press("tab tab tab tab", view);
    assert_eq!(focused(view)["label"], "Budget.csv");
    press("down enter", view);
    assert_eq!(focused(view)["label"], "Beach.jpg");
    assert_eq!(focused(view)["selected"], true);
    press("left space", view);
    assert_eq!(focused(view)["label"], "Agenda.txt");
    assert_eq!(focused(view)["selected"], false);
    assert_eq!(file_preview_folder_count("Downloads", view), "4");
    assert_eq!(file_preview_folder_count("Work", view), "1");
    assert_eq!(file_preview_folder_count("Music", view), "1");

    click("preview-target-3", view);
    assert_eq!(nodes("ListBox", view)[0]["label"], "Files in Music");
    press("tab space right enter", view);
    assert_eq!(focused(view)["label"], "Music");
    assert!(nodes("ListBoxOption", view).is_empty());
    assert_eq!(file_preview_folder_count("Music", view), "0");
    assert_eq!(file_preview_folder_count("Work", view), "2");

    click("preview-target-1", view);
    press("tab tab tab", view);
    assert_eq!(focused(view)["label"], "Roadmap.txt");
    press("down enter enter", view);
    assert_eq!(focused(view)["label"], "Roadmap.txt");
    assert_eq!(file_preview_folder_count("Downloads", view), "5");
}

#[gpui::test]
fn file_preview_escape_and_focus_departure_clear_keyboard_pickup(cx: &mut TestAppContext) {
    let view = mount("behaviors/drag-preview-files", cx);
    click("preview-target-0", view);
    press("tab tab tab tab enter right escape", view);
    assert_eq!(focused(view)["label"], "Budget.csv");
    assert_eq!(focused(view)["selected"], false);
    assert_eq!(file_preview_folder_count("Downloads", view), "5");

    press("space shift-tab", view);
    assert_eq!(focused(view)["label"], "Music");
    press("tab", view);
    assert_eq!(focused(view)["label"], "Budget.csv");
    assert_eq!(focused(view)["selected"], false);
    press("enter enter", view);
    assert_eq!(focused(view)["label"], "Beach.jpg");
    assert_eq!(file_preview_folder_count("Work", view), "2");
}

#[gpui::test]
fn file_preview_folders_stack_below_440_and_label_excludes_size(cx: &mut TestAppContext) {
    let view = mount("behaviors/drag-preview-files", cx);
    for width in [440., 439., 320., 600.] {
        view.simulate_resize(gpui::size(gpui::px(width), gpui::px(450.)));
        gpui_ui_sdk::testing::settle(view);
        let first = view.debug_bounds("preview-target-0").unwrap();
        let second = view.debug_bounds("preview-target-1").unwrap();
        let last = view.debug_bounds("preview-target-3").unwrap();
        let row = view.debug_bounds("preview-source-0").unwrap();
        let label = view.debug_bounds("file-label-0").unwrap();
        assert!(label.size.width > gpui::px(16.) && label.size.width < row.size.width);
        assert_eq!(row.size.height, gpui::px(36.));
        if width < 440. {
            assert!(first.right() <= second.left());
            assert!(last.bottom() <= row.top());
        } else {
            assert!(first.bottom() <= second.top());
            assert!(last.right() <= row.left());
        }
        assert!(view.debug_bounds("preview-source-4").unwrap().bottom() <= gpui::px(450.));
    }
}

#[gpui::test]
fn file_preview_pointer_excludes_open_folder_and_appends_file(cx: &mut TestAppContext) {
    let view = mount("behaviors/drag-preview-files", cx);
    let drag = |target, cancel, view: &mut VisualTestContext| {
        let from = view.debug_bounds("file-label-0").unwrap().center();
        let to = view.debug_bounds(target).unwrap().center();
        let mods = Modifiers::none();
        view.simulate_mouse_move(from, None, mods);
        view.simulate_mouse_down(from, gpui::MouseButton::Left, mods);
        view.simulate_mouse_move(to, gpui::MouseButton::Left, mods);
        view.update(|window, cx| window.simulate_next_frame(cx));
        gpui_ui_sdk::testing::settle(view);
        if cancel {
            press("escape", view);
        }
        view.simulate_mouse_up(to, gpui::MouseButton::Left, mods);
        view.run_until_parked();
    };
    drag("preview-target-0", false, view);
    assert_eq!(file_preview_folder_count("Downloads", view), "5");
    assert!(
        view.debug_bounds("preview-source-0").unwrap().top()
            < view.debug_bounds("preview-source-1").unwrap().top()
    );

    drag("preview-target-1", true, view);
    assert_eq!(file_preview_folder_count("Work", view), "1");
    drag("preview-target-1", false, view);
    assert!(view.debug_bounds("preview-source-0").is_none());
    assert_eq!(focused(view)["label"], "Beach.jpg");
    click("preview-target-1", view);
    assert!(
        view.debug_bounds("preview-source-5").unwrap().top()
            < view.debug_bounds("preview-source-0").unwrap().top()
    );
}

#[gpui::test]
fn tag_preview_enter_and_valid_drop_add_unique_tags(cx: &mut TestAppContext) {
    let view = mount("behaviors/drag-preview", cx);
    let assert_note = |value, view: &mut VisualTestContext| {
        assert_eq!(preview_group_value("Note", view), value);
    };
    assert_note("Drag a tag here.", view);
    press("tab", view);
    assert_eq!(focused(view)["label"], "Urgent");
    press("space", view);
    view.simulate_event(gpui::KeyUpEvent {
        keystroke: gpui::Keystroke::parse("space").unwrap(),
    });
    view.run_until_parked();
    click("preview-source-0", view);
    assert_note("Drag a tag here.", view);

    press("enter enter", view);
    assert_note("Urgent", view);
    press("tab", view);
    assert_eq!(focused(view)["label"], "Design");
    drag_preview_source("preview-source-1", false, false, view);
    assert_note("Urgent", view);
    drag_preview_source("preview-source-1", true, true, view);
    assert_note("Urgent", view);
    drag_preview_source("preview-source-1", true, false, view);
    drag_preview_source("preview-source-1", true, false, view);
    assert_note("Urgent, Design", view);

    press("tab", view);
    assert_eq!(focused(view)["label"], "Later");
    press("enter", view);
    assert_note("Urgent, Design, Later", view);
}

#[gpui::test]
fn cart_preview_stacks_at_mobile_width_and_keeps_every_product_in_reach(cx: &mut TestAppContext) {
    let view = mount("behaviors/drag-preview-cart", cx);
    for width in [500., 499., 320., 600.] {
        view.simulate_resize(gpui::size(gpui::px(width), gpui::px(620.)));
        gpui_ui_sdk::testing::settle(view);
        let cart = view.debug_bounds("preview-target-0").unwrap();
        let first = view.debug_bounds("preview-source-0").unwrap();
        let second = view.debug_bounds("preview-source-1").unwrap();
        let last = view.debug_bounds("Add Coffee to Cart").unwrap();
        assert!(first.right() <= second.left());
        assert_eq!(first.top(), second.top());
        assert!(first.size.height >= gpui::px(80.), "{width}: {first:?}");
        assert!(cart.right() <= gpui::px(width));
        assert!(cart.bottom() <= gpui::px(620.), "{width}: {cart:?}");
        if width < 500. {
            assert!(cart.top() >= last.bottom(), "{width}: {cart:?} {last:?}");
            assert!(cart.size.height >= gpui::px(200.));
        } else {
            assert!(cart.left() >= last.right());
            assert_eq!(cart.size.width, gpui::px(208.));
        }
    }
}

#[gpui::test]
fn cart_preview_add_drop_and_clear_share_cart_quantities(cx: &mut TestAppContext) {
    let view = mount("behaviors/drag-preview-cart", cx);
    assert!(
        nodes("List", view)
            .iter()
            .any(|node| node["label"] == "Bakery")
    );
    assert_eq!(preview_group_value("Cart", view), "Total $0.00");
    click("Clear", view);
    assert_eq!(preview_group_value("Cart", view), "Total $0.00");

    click("Add Cookie to Cart", view);
    assert_eq!(preview_group_value("Cart", view), "Total $2.00");
    drag_preview_source("preview-source-1", false, false, view);
    assert_eq!(preview_group_value("Cart", view), "Total $2.00");
    drag_preview_source("preview-source-1", true, true, view);
    assert_eq!(preview_group_value("Cart", view), "Total $2.00");

    drag_preview_source("preview-source-1", true, false, view);
    assert!(
        nodes("ListItem", view)
            .iter()
            .any(|node| node["label"] == "Cookie × 2 $4.00")
    );
    assert_eq!(preview_group_value("Cart", view), "Total $4.00");
    wait(100, view);
    assert!(
        nodes("Status", view)
            .iter()
            .any(|node| node["label"] == "Cookie added. 2 in the cart.")
    );

    click("Clear", view);
    assert_eq!(preview_group_value("Cart", view), "Total $0.00");
    assert!(
        !nodes("ListItem", view)
            .iter()
            .any(|node| node["label"] == "Cookie × 2 $4.00")
    );
    wait(100, view);
    assert!(
        nodes("Status", view)
            .iter()
            .any(|node| node["label"] == "Cart cleared.")
    );

    press("shift-tab shift-tab shift-tab", view);
    assert_eq!(focused(view)["label"], "Add Cookie to Cart");
    press("space", view);
    view.simulate_event(gpui::KeyUpEvent {
        keystroke: gpui::Keystroke::parse("space").unwrap(),
    });
    view.run_until_parked();
    assert_eq!(preview_group_value("Cart", view), "Total $2.00");
}

#[gpui::test]
fn drag_demos_mount_pointer_preview_list_and_tree_views(cx: &mut TestAppContext) {
    for (name, selector) in [
        ("bind-drag", "drag-handle"),
        ("bind-drag-collapse", "drag-handle"),
        ("bind-drag-compare", "drag-handle"),
        ("bind-drag-dial", "drag-handle"),
        ("bind-drag-scrub", "drag-handle"),
        ("bind-drag-split", "drag-handle"),
        ("drag-preview", "preview-source-0"),
        ("drag-preview-album", "preview-source-0"),
        ("drag-preview-cart", "preview-source-0"),
        ("drag-preview-files", "preview-source-0"),
        ("reorder-preview", "Track 01"),
        ("auto-scroll", "drag-movement"),
        ("auto-scroll-board", "drag-movement"),
        ("auto-scroll-day", "drag-movement"),
        ("auto-scroll-queue", "drag-movement"),
        ("reorder-apps", "drag-movement"),
        ("reorder-buttons", "drag-movement"),
        ("reorder-form", "drag-movement"),
        ("reorder-grid", "drag-movement"),
        ("reorder-group", "drag-movement"),
        ("reorder-messages", "drag-movement"),
        ("reorder-queue", "drag-movement"),
        ("transfer", "drag-movement"),
        ("transfer-board", "drag-movement"),
        ("transfer-columns", "drag-movement"),
        ("transfer-meals", "drag-movement"),
        ("transfer-teams", "drag-movement"),
        ("tree-reorder", "drag-tree"),
        ("tree-reorder-folders", "drag-tree"),
        ("tree-reorder-layers", "drag-tree"),
        ("tree-reorder-limits", "drag-tree"),
        ("tree-reorder-outline", "drag-tree"),
    ] {
        let view = mount(&format!("behaviors/{name}"), cx);
        assert!(view.debug_bounds(selector).is_some(), "{name}");
    }
}

#[gpui::test]
fn drag_demo_book_changes_one_visible_bookmark_and_logs_only_changes(cx: &mut TestAppContext) {
    let view = mount("behaviors/auto-scroll", cx);
    let mods = Modifiers::none();
    let drag = |view: &mut VisualTestContext, selector: &'static str, cancel: bool| {
        let from = view.debug_bounds("preview-source-0").unwrap().center();
        let to = view.debug_bounds(selector).unwrap().center();
        view.simulate_mouse_move(from, None, mods);
        view.simulate_mouse_down(from, gpui::MouseButton::Left, mods);
        view.simulate_mouse_move(to, gpui::MouseButton::Left, mods);
        view.update(|window, cx| window.simulate_next_frame(cx));
        if cancel {
            press("escape", view);
        }
        view.simulate_mouse_up(to, gpui::MouseButton::Left, mods);
        view.run_until_parked();
    };
    drag(view, "preview-target-1", false);
    assert_eq!(LOGGED.take(), ["Bookmarked Chapter 2"]);
    assert_eq!(nodes("List", view)[0]["label"], "Chapters");
    assert_eq!(nodes("ListItem", view).len(), 24);
    drag(view, "preview-target-1", false);
    drag(view, "preview-target-2", true);
    drag(view, "preview-target-8", false);
    assert!(LOGGED.take().is_empty());
    drag(view, "preview-target-2", false);
    assert_eq!(LOGGED.take(), ["Bookmarked Chapter 3"]);
    let marked: Vec<_> = nodes("ListItem", view)
        .into_iter()
        .filter(|row| row["description"] == "Bookmarked")
        .map(|row| row["label"].clone())
        .collect();
    assert_eq!(marked, ["Chapter 3"]);
}

#[gpui::test]
fn drag_demo_day_moves_to_free_hours_and_retains_roving_focus(cx: &mut TestAppContext) {
    let view = mount("behaviors/auto-scroll-day", cx);
    press("tab", view);
    assert_eq!(focused(view)["label"], "Morning run, 7 AM");
    assert_eq!(focused(view)["role_description"], "event");
    assert_eq!(
        focused(view)["keyboard_shortcut"],
        "Alt+ArrowUp Alt+ArrowDown"
    );
    assert_eq!(nodes("List", view)[0]["label"], "Thursday, by the hour");
    assert_eq!(nodes("ListItem", view).len(), 14);
    press("alt-up alt-down alt-down", view);
    assert_eq!(focused(view)["label"], "Morning run, 11 AM");
    wait(100, view);
    assert!(
        nodes("Status", view)
            .iter()
            .any(|n| n["label"] == "Morning run moved to 11 AM.")
    );
    press("up", view);
    assert_eq!(focused(view)["label"], "Design review, 10 AM");
    press("end", view);
    assert_eq!(focused(view)["label"], "Dinner at home, 7 PM");
    let viewport = view.debug_bounds("drag-movement").unwrap();
    let event = view.debug_bounds("day-event-6").unwrap();
    assert!(viewport.contains(&event.center()));
    press("alt-down alt-down", view);
    assert_eq!(focused(view)["label"], "Dinner at home, 8 PM");
}

#[gpui::test]
fn drag_demo_book_rechecks_the_visible_chapter_on_each_scroll_tick(cx: &mut TestAppContext) {
    let view = mount("behaviors/auto-scroll", cx);
    let button = view.debug_bounds("preview-source-0").unwrap().center();
    let list = view.debug_bounds("chapters").unwrap();
    let end = gpui::point(list.center().x, list.bottom() - gpui::px(7.));
    let mods = Modifiers::none();
    view.simulate_mouse_move(button, None, mods);
    view.simulate_mouse_down(button, gpui::MouseButton::Left, mods);
    view.simulate_mouse_move(end, gpui::MouseButton::Left, mods);
    let mut last = 0;
    for frame in 0..14 {
        view.update(|window, cx| {
            window.simulate_next_frame(cx);
            window.draw(cx).clear(cx);
        });
        let first = view.debug_bounds("preview-target-0").unwrap();
        let index = ((end.y - first.top()) / first.size.height).floor() as usize;
        assert!(index >= last);
        let over = view.debug_bounds("chapter-over").unwrap();
        assert!(over.contains(&end), "frame {frame}: {end:?} vs {over:?}");
        last = index;
    }
    assert!(last >= 9);
    view.simulate_mouse_up(end, gpui::MouseButton::Left, mods);
    view.run_until_parked();
    assert!(view.debug_bounds("chapter-over").is_none());
    assert_eq!(LOGGED.take(), [format!("Bookmarked Chapter {}", last + 1)]);
}

#[gpui::test]
fn drag_demo_day_rejects_occupied_clipped_and_canceled_drops(cx: &mut TestAppContext) {
    let view = mount("behaviors/auto-scroll-day", cx);
    let mods = Modifiers::none();
    for (row, cancel, label) in [
        ("day-hour-2", false, "Morning run, 7 AM"),
        ("day-hour-9", false, "Morning run, 7 AM"),
        ("day-hour-4", true, "Morning run, 7 AM"),
        ("day-hour-4", false, "Morning run, 11 AM"),
    ] {
        let from = view.debug_bounds("day-event-0").unwrap().center();
        let to = view.debug_bounds(row).unwrap().center();
        view.simulate_mouse_move(from, None, mods);
        view.simulate_mouse_down(from, gpui::MouseButton::Left, mods);
        view.simulate_mouse_move(to, gpui::MouseButton::Left, mods);
        view.update(|window, cx| window.simulate_next_frame(cx));
        if cancel {
            press("escape", view);
        }
        view.simulate_mouse_up(to, gpui::MouseButton::Left, mods);
        view.run_until_parked();
        assert_eq!(focused(view)["label"], label, "{row}, cancel {cancel}");
    }
}

#[gpui::test]
fn drag_demo_day_drops_when_a_free_evening_hour_scrolls_under_the_pointer(cx: &mut TestAppContext) {
    let view = mount("behaviors/auto-scroll-day", cx);
    let start = view.debug_bounds("day-event-0").unwrap().center();
    let list = view.debug_bounds("drag-movement").unwrap();
    let end = gpui::point(start.x, list.bottom() - gpui::px(4.));
    let mods = Modifiers::none();
    view.simulate_mouse_move(start, None, mods);
    view.simulate_mouse_down(start, gpui::MouseButton::Left, mods);
    view.simulate_mouse_move(end, gpui::MouseButton::Left, mods);
    let evening = |view: &mut VisualTestContext| view.debug_bounds("day-hour-11").unwrap();
    assert!(evening(view).top() > list.bottom());
    for _ in 0..80 {
        view.update(|window, cx| {
            window.simulate_next_frame(cx);
            window.draw(cx).clear(cx);
        });
        if evening(view).contains(&end) {
            break;
        }
    }
    assert!(evening(view).contains(&end));
    view.simulate_mouse_up(end, gpui::MouseButton::Left, mods);
    view.run_until_parked();
    assert_eq!(focused(view)["label"], "Morning run, 6 PM");
}

#[gpui::test]
fn drag_demo_divider_starts_at_half_and_steps_only_horizontally(cx: &mut TestAppContext) {
    let view = mount("behaviors/bind-drag", cx);
    press("tab", view);
    assert_eq!(focused(view)["numeric_value"], 50.);
    assert_eq!(focused(view)["min_numeric_value"], 20.);
    assert_eq!(focused(view)["max_numeric_value"], 80.);
    for (keys, value) in [
        ("up down home end", 50.),
        ("left", 45.),
        ("left left left left left left", 20.),
        ("right", 25.),
        (
            "right right right right right right right right right right right right",
            80.,
        ),
    ] {
        press(keys, view);
        assert_eq!(focused(view)["numeric_value"], value);
    }
}

fn begin_handle_drag(view: &mut VisualTestContext) {
    let start = view.debug_bounds("drag-handle").unwrap().center();
    let mods = Modifiers::none();
    view.simulate_mouse_move(start, None, mods);
    view.simulate_mouse_down(start, gpui::MouseButton::Left, mods);
}

fn move_divider_drag(
    view: &mut VisualTestContext,
    offset: gpui::Pixels,
) -> gpui::Point<gpui::Pixels> {
    let root = view.debug_bounds("drag-root").unwrap();
    let position = gpui::point(root.left() + offset, root.center().y);
    view.simulate_mouse_move(position, gpui::MouseButton::Left, Modifiers::none());
    view.update(|window, cx| window.simulate_next_frame(cx));
    view.run_until_parked();
    position
}

#[gpui::test]
fn drag_demo_divider_tracks_the_measured_root_and_discards_canceled_drafts(
    cx: &mut TestAppContext,
) {
    let view = mount("behaviors/bind-drag", cx);
    press("tab", view);
    begin_handle_drag(view);
    let root = view.debug_bounds("drag-root").unwrap();
    assert_eq!(root.size.width, gpui::px(448.));
    assert_eq!(root.size.height, gpui::px(160.));
    let offset = view.debug_bounds("drag-handle").unwrap().center().x - root.left();
    move_divider_drag(view, offset + gpui::px(2.));
    assert_eq!(focused(view)["numeric_value"], 50.);
    move_divider_drag(view, offset + gpui::px(3.));
    assert_eq!(focused(view)["numeric_value"], 51.);
    move_divider_drag(view, root.size.width * 0.7);
    assert_eq!(focused(view)["numeric_value"], 70.);
    view.simulate_resize(gpui::size(gpui::px(300.), gpui::px(300.)));
    gpui_ui_sdk::testing::settle(view);
    let narrow = view.debug_bounds("drag-root").unwrap();
    assert!(narrow.size.width < root.size.width);
    assert_eq!(
        view.debug_bounds("drag-handle").unwrap().size.width,
        gpui::px(25.)
    );
    let end = move_divider_drag(view, narrow.size.width * 0.31);
    assert_eq!(focused(view)["numeric_value"], 31.);
    press("escape", view);
    view.simulate_mouse_up(end, gpui::MouseButton::Left, Modifiers::none());
    view.run_until_parked();
    assert_eq!(focused(view)["numeric_value"], 50.);

    begin_handle_drag(view);
    let end = move_divider_drag(view, narrow.size.width * 0.9);
    view.simulate_mouse_up(end, gpui::MouseButton::Left, Modifiers::none());
    view.run_until_parked();
    assert_eq!(focused(view)["numeric_value"], 80.);
}

#[gpui::test]
fn drag_demo_collapse_remembers_open_width_and_exposes_range(cx: &mut TestAppContext) {
    let view = mount("behaviors/bind-drag-collapse", cx);
    press("tab", view);
    assert_eq!(focused(view)["numeric_value"], 160.);
    assert_eq!(focused(view)["min_numeric_value"], 0.);
    assert_eq!(focused(view)["max_numeric_value"], 280.);
    for (keys, value) in [
        ("space up down home end", 160.),
        ("right", 176.),
        ("enter", 0.),
        ("enter", 176.),
        ("left", 160.),
        ("left", 0.),
        ("right", 160.),
    ] {
        press(keys, view);
        assert_eq!(focused(view)["numeric_value"], value);
        assert_eq!(
            focused(view)["value"],
            if value == 0. {
                "Collapsed".into()
            } else {
                format!("{value} pixels")
            }
        );
    }
}

#[gpui::test]
fn drag_demo_collapse_previews_easing_and_snaps_only_on_release(cx: &mut TestAppContext) {
    let view = mount("behaviors/bind-drag-collapse", cx);
    press("tab", view);
    begin_handle_drag(view);
    let end = move_divider_drag(view, gpui::px(60.));
    let draft = focused(view)["numeric_value"].as_f64().unwrap();
    assert_eq!(draft, 45.);
    press("escape", view);
    view.simulate_mouse_up(end, gpui::MouseButton::Left, Modifiers::none());
    view.run_until_parked();
    assert_eq!(focused(view)["numeric_value"], 160.);

    begin_handle_drag(view);
    let end = move_divider_drag(view, gpui::px(60.));
    view.simulate_mouse_up(end, gpui::MouseButton::Left, Modifiers::none());
    view.run_until_parked();
    assert_eq!(focused(view)["numeric_value"], 0.);
    assert_eq!(focused(view)["value"], "Collapsed");
    press("enter", view);
    assert_eq!(focused(view)["numeric_value"], 160.);

    begin_handle_drag(view);
    let end = move_divider_drag(view, gpui::px(120.));
    let draft = focused(view)["numeric_value"].as_f64().unwrap();
    assert_eq!(draft, 140.);
    view.simulate_mouse_up(end, gpui::MouseButton::Left, Modifiers::none());
    view.run_until_parked();
    assert_eq!(focused(view)["numeric_value"], 160.);
}

#[gpui::test]
fn drag_demo_workspace_keeps_folder_buttons_usable_in_the_rail(cx: &mut TestAppContext) {
    let view = mount("behaviors/bind-drag-split", cx);
    let buttons = [
        ("Inbox", "4"),
        ("Drafts", "1"),
        ("Sent", "2"),
        ("Archive", "3"),
    ];
    for (name, count) in buttons {
        press("tab", view);
        assert_eq!(focused(view)["label"], name);
        assert_eq!(focused(view)["value"], count);
    }
    assert_eq!(nodes("List", view)[0]["label"], "Inbox");
    assert!(
        nodes("ListItem", view)
            .iter()
            .any(|node| node["label"] == "Maya, Lunch on Friday?")
    );
    press("tab", view);
    assert_eq!(focused(view)["label"], "Resize sidebar");
    assert_eq!(focused(view)["numeric_value"], 160.);
    assert_eq!(focused(view)["min_numeric_value"], 48.);
    assert_eq!(focused(view)["max_numeric_value"], 280.);
    press("tab", view);
    assert_eq!(focused(view)["label"], "Sidebar");
    press("enter", view);
    assert_eq!(
        view.debug_bounds("workspace-sidebar").unwrap().size.width,
        gpui::px(48.)
    );

    view.simulate_event(gpui::KeyUpEvent {
        keystroke: gpui::Keystroke::parse("enter").unwrap(),
    });
    view.run_until_parked();
    assert_eq!(focused(view)["expanded"], false);
    press("shift-tab shift-tab enter", view);
    assert_eq!(focused(view)["label"], "Archive");
    assert_eq!(nodes("List", view)[0]["label"], "Archive");
    assert_eq!(nodes("ListItem", view).len(), 3);
    assert!(
        nodes("ListItem", view)
            .iter()
            .any(|node| node["label"] == "Kai, Concert tickets")
    );
    click("workspace-folder-1", view);
    assert_eq!(nodes("List", view)[0]["label"], "Drafts");
    assert_eq!(nodes("ListItem", view)[0]["label"], "Ivy, Birthday plans");
    assert_eq!(
        view.debug_bounds("workspace-sidebar").unwrap().size.width,
        gpui::px(48.)
    );
}

#[gpui::test]
fn drag_demo_workspace_reopens_at_the_remembered_width_clamped_to_current_root(
    cx: &mut TestAppContext,
) {
    let view = mount("behaviors/bind-drag-split", cx);
    press("tab tab tab tab tab", view);
    for (key, value) in [
        ("home", 128.),
        ("left", 48.),
        ("right", 128.),
        ("end", 280.),
        ("enter", 48.),
        ("enter", 280.),
    ] {
        press(key, view);
        assert_eq!(focused(view)["numeric_value"], value);
    }
    click("workspace-toggle", view);
    view.simulate_resize(gpui::size(gpui::px(240.), gpui::px(380.)));
    gpui_ui_sdk::testing::settle(view);
    let root = view.debug_bounds("drag-root").unwrap();
    assert_eq!(root.size.width, gpui::px(240.));
    click("workspace-toggle", view);
    assert_eq!(
        view.debug_bounds("workspace-sidebar").unwrap().size.width,
        root.size.width - gpui::px(96.)
    );
    press("shift-tab", view);
    assert_eq!(focused(view)["numeric_value"], 144.);
    press("right", view);
    assert_eq!(focused(view)["numeric_value"], 144.);
}

#[gpui::test]
fn drag_demo_workspace_keeps_the_grab_offset_and_cancels_the_live_draft(cx: &mut TestAppContext) {
    let view = mount("behaviors/bind-drag-split", cx);
    press("tab tab tab tab tab", view);
    let start = view.debug_bounds("drag-handle").unwrap().center()
        + gpui::point(gpui::px(2.), gpui::px(0.));
    let root = view.debug_bounds("drag-root").unwrap();
    let offset = start.x - root.left();
    let mods = Modifiers::none();
    view.simulate_mouse_move(start, None, mods);
    view.simulate_mouse_down(start, gpui::MouseButton::Left, mods);
    move_divider_drag(view, offset + gpui::px(2.));
    assert_eq!(focused(view)["numeric_value"], 160.);
    move_divider_drag(view, offset + gpui::px(30.));
    assert_eq!(focused(view)["numeric_value"], 190.);
    let end = move_divider_drag(view, offset - gpui::px(80.));
    assert_eq!(focused(view)["numeric_value"], 48.);
    assert_eq!(focused(view)["value"], "Collapsed");
    press("escape", view);
    view.simulate_mouse_up(end, gpui::MouseButton::Left, mods);
    view.run_until_parked();
    assert_eq!(focused(view)["numeric_value"], 160.);

    begin_handle_drag(view);
    let drag_center = view.debug_bounds("drag-handle").unwrap().center();
    let end = move_divider_drag(view, drag_center.x - root.left() - gpui::px(80.));
    view.simulate_mouse_up(end, gpui::MouseButton::Left, mods);
    view.run_until_parked();
    assert_eq!(focused(view)["numeric_value"], 48.);
    press("enter", view);
    assert_eq!(focused(view)["numeric_value"], 160.);
}

#[gpui::test]
fn drag_demo_dial_supports_single_steps_pages_and_endpoints(cx: &mut TestAppContext) {
    let view = mount("behaviors/bind-drag-dial", cx);
    press("tab", view);
    assert_eq!(focused(view)["label"], "Volume");
    assert_eq!(focused(view)["min_numeric_value"], 0.);
    assert_eq!(focused(view)["max_numeric_value"], 100.);
    assert_eq!(focused(view)["numeric_value"], 40.);
    for (key, value) in [
        ("left", 39.),
        ("down", 38.),
        ("right", 39.),
        ("up", 40.),
        ("pageup", 50.),
        ("pagedown", 40.),
        ("home", 0.),
        ("left", 0.),
        ("end", 100.),
        ("up", 100.),
    ] {
        press(key, view);
        assert_eq!(focused(view)["numeric_value"], value);
    }
}

#[gpui::test]
fn drag_demo_dial_uses_shortest_arcs_resets_at_the_center_and_restores_on_escape(
    cx: &mut TestAppContext,
) {
    let view = mount("behaviors/bind-drag-dial", cx);
    press("tab", view);
    let knob = view.debug_bounds("drag-handle").unwrap();
    assert_eq!(knob.size, gpui::size(gpui::px(136.), gpui::px(136.)));
    let center = knob.center();
    let at = |x, y| center + gpui::point(gpui::px(x), gpui::px(y));
    let mods = Modifiers::none();
    let start = at(-48., 2.);
    view.simulate_mouse_move(start, None, mods);
    view.simulate_mouse_down(start, gpui::MouseButton::Left, mods);

    for (position, level) in [
        (at(-48., -2.), 42.),
        (at(5., 0.), 42.),
        (at(0., 48.), 42.),
        (at(-48., 0.), 75.),
    ] {
        view.simulate_mouse_move(position, gpui::MouseButton::Left, mods);
        view.update(|window, cx| window.simulate_next_frame(cx));
        view.run_until_parked();
        assert_eq!(focused(view)["numeric_value"], level, "{position:?}");
    }
    press("escape", view);
    view.simulate_mouse_up(at(-48., 0.), gpui::MouseButton::Left, mods);
    view.run_until_parked();
    assert_eq!(focused(view)["numeric_value"], 40.);
}

#[gpui::test]
fn drag_demo_scrub_applies_half_of_each_sample_and_keeps_work_after_escape(
    cx: &mut TestAppContext,
) {
    let view = mount("behaviors/bind-drag-scrub", cx);
    press("tab tab", view);
    assert_eq!(focused(view)["label"], "Opacity");
    assert_eq!(focused(view)["min_numeric_value"], 0.);
    assert_eq!(focused(view)["max_numeric_value"], 100.);
    assert_eq!(focused(view)["numeric_value"], 50.);
    let start = view.debug_bounds("drag-handle").unwrap().center();
    let mods = Modifiers::none();
    begin_handle_drag(view);
    for (dx, value) in [(2., 50.), (7., 54.), (8., 55.), (7., 55.)] {
        let position = start + gpui::point(gpui::px(dx), gpui::px(0.));
        view.simulate_mouse_move(position, gpui::MouseButton::Left, mods);
        view.update(|window, cx| window.simulate_next_frame(cx));
        view.run_until_parked();
        assert_eq!(focused(view)["numeric_value"], value, "{dx}");
    }
    press("escape", view);
    view.simulate_mouse_up(
        start + gpui::point(gpui::px(7.), gpui::px(0.)),
        gpui::MouseButton::Left,
        mods,
    );
    view.run_until_parked();
    assert_eq!(focused(view)["numeric_value"], 55.);
}

#[gpui::test]
fn drag_demo_scrub_lock_vetoes_pointer_motion_and_preserves_keyboard_steps(
    cx: &mut TestAppContext,
) {
    let view = mount("behaviors/bind-drag-scrub", cx);
    press("tab", view);
    assert_eq!(focused(view)["label"], "Locked");
    assert_eq!(nodes("CheckBox", view).len(), 1);
    press("space", view);
    view.simulate_event(gpui::KeyUpEvent {
        keystroke: gpui::Keystroke::parse("space").unwrap(),
    });
    view.run_until_parked();
    assert_eq!(focused(view)["toggled"], "True");
    press("tab", view);
    assert_eq!(focused(view)["label"], "Opacity");

    for (key, value) in [
        ("left", 49.),
        ("down", 48.),
        ("right", 49.),
        ("up", 50.),
        ("home end pageup pagedown", 50.),
    ] {
        press(key, view);
        assert_eq!(focused(view)["numeric_value"], value);
    }
    let start = view.debug_bounds("drag-handle").unwrap().center();
    let end = start + gpui::point(gpui::px(42.), gpui::px(0.));
    let mods = Modifiers::none();
    begin_handle_drag(view);
    view.simulate_mouse_move(end, gpui::MouseButton::Left, mods);
    view.update(|window, cx| window.simulate_next_frame(cx));
    view.simulate_mouse_up(end, gpui::MouseButton::Left, mods);
    view.run_until_parked();
    assert_eq!(focused(view)["numeric_value"], 50.);
}

#[gpui::test]
fn drag_demo_compare_moves_immediately_then_tracks_the_current_width(cx: &mut TestAppContext) {
    let view = mount("behaviors/bind-drag-compare", cx);
    let handle = |view: &mut VisualTestContext| view.debug_bounds("drag-handle").unwrap();
    let mods = Modifiers::none();
    let bounds = handle(view);
    let at = |bounds: gpui::Bounds<gpui::Pixels>, x: f32| {
        gpui::point(bounds.left() + bounds.size.width * x, bounds.center().y)
    };
    let start = at(bounds, 0.256);
    view.simulate_mouse_move(start, None, mods);
    view.simulate_mouse_down(start, gpui::MouseButton::Left, mods);
    view.run_until_parked();
    assert_eq!(nodes("Slider", view)[0]["value"], "26%");
    // A new primary press replaces capture even if the prior release was lost.
    view.simulate_mouse_down(at(bounds, 0.4), gpui::MouseButton::Left, mods);
    view.run_until_parked();
    assert_eq!(nodes("Slider", view)[0]["value"], "40%");
    view.simulate_resize(gpui::size(gpui::px(290.), gpui::px(300.)));
    gpui_ui_sdk::testing::settle(view);
    let narrow = handle(view);
    assert!(narrow.size.width < bounds.size.width);
    for (x, value) in [(-0.1, 0.), (1.1, 100.)] {
        view.simulate_mouse_move(at(narrow, x), gpui::MouseButton::Left, mods);
        view.update(|window, cx| window.simulate_next_frame(cx));
        view.run_until_parked();
        assert_eq!(focused(view)["numeric_value"], value);
    }
    let end = at(narrow, 0.75);
    view.simulate_mouse_move(end, gpui::MouseButton::Left, mods);
    view.update(|window, cx| window.simulate_next_frame(cx));
    view.simulate_mouse_up(end, gpui::MouseButton::Left, mods);
    view.run_until_parked();
    assert_eq!(focused(view)["numeric_value"], 75.);
    view.simulate_mouse_down(at(narrow, 0.3), gpui::MouseButton::Right, mods);
    view.simulate_mouse_up(at(narrow, 0.3), gpui::MouseButton::Right, mods);
    view.run_until_parked();
    assert_eq!(nodes("Slider", view)[0]["value"], "75%");
}

#[gpui::test]
fn drag_demo_compare_exposes_both_looks_and_five_point_keyboard_steps(cx: &mut TestAppContext) {
    let view = mount("behaviors/bind-drag-compare", cx);
    press("tab", view);
    assert_eq!(focused(view)["label"], "Original shown");
    assert_eq!(focused(view)["min_numeric_value"], 0.);
    assert_eq!(focused(view)["max_numeric_value"], 100.);
    for (key, value) in [
        ("left", 45),
        ("down", 40),
        ("right", 45),
        ("up", 50),
        ("home", 0),
        ("left", 0),
        ("end", 100),
        ("up", 100),
    ] {
        press(key, view);
        assert_eq!(focused(view)["numeric_value"], value as f64);
        assert_eq!(focused(view)["value"], format!("{value}%"));
    }
    let images = nodes("Image", view);
    assert!(
        images.iter().any(|image| image["label"]
            == "Original photo: a sailboat below two hills on a gray morning")
    );
    assert!(images.iter().any(
        |image| image["label"] == "Edited photo: the same sailboat and hills in a warm sunrise"
    ));
}

fn transfer_item_is_in(
    view: &mut VisualTestContext,
    card: &'static str,
    column: &'static str,
) -> bool {
    let card = view.debug_bounds(card).unwrap();
    view.debug_bounds(column).unwrap().contains(&card.center())
}

#[gpui::test]
fn drag_demo_board_keyboard_moves_respect_capacity_and_cancel(cx: &mut TestAppContext) {
    let view = mount("behaviors/transfer-board", cx);
    press("tab", view);
    assert_eq!(focused(view)["label"], "Search");
    assert!(transfer_item_is_in(view, "Search", "To do"));
    press("space right", view);
    assert!(transfer_item_is_in(view, "Search", "Doing"));
    assert_eq!(focused(view)["selected"], true);
    press("escape", view);
    assert!(transfer_item_is_in(view, "Search", "To do"));
    assert_eq!(focused(view)["selected"], false);
    press("space right space", view);
    assert!(transfer_item_is_in(view, "Search", "Doing"));
    assert_eq!(focused(view)["label"], "Search");
    assert_eq!(focused(view)["selected"], false);

    click("Login", view);
    assert_eq!(focused(view)["label"], "Login");
    press("space right space", view);
    assert!(transfer_item_is_in(view, "Login", "Done"));
    assert!(transfer_item_is_in(view, "Docs", "Doing"));
    assert!(transfer_item_is_in(view, "Search", "Doing"));
}

#[gpui::test]
fn drag_demo_board_billing_can_receive_focus_but_cannot_move(cx: &mut TestAppContext) {
    let view = mount("behaviors/transfer-board", cx);
    press("tab down", view);
    assert_eq!(focused(view)["label"], "Billing");
    press("space", view);
    assert_eq!(focused(view)["label"], "Billing");
    assert_eq!(focused(view)["selected"], false);
    assert!(transfer_item_is_in(view, "Billing", "To do"));
    assert!(view.debug_bounds("Move Billing to Done").is_none());
}

#[gpui::test]
fn drag_demo_board_pointer_uses_live_columns_and_ignores_locked_cards(cx: &mut TestAppContext) {
    let view = mount("behaviors/transfer-board", cx);
    let mods = Modifiers::none();
    for (card, cancel, expected) in [
        ("Billing", false, "To do"),
        ("Search", true, "To do"),
        ("Search", false, "Doing"),
        ("Login", false, "To do"),
    ] {
        let start = view.debug_bounds(card).unwrap().center();
        let target = view.debug_bounds("Doing").unwrap().center();
        view.simulate_mouse_move(start, None, mods);
        view.simulate_mouse_down(start, gpui::MouseButton::Left, mods);
        view.simulate_mouse_move(target, gpui::MouseButton::Left, mods);
        view.update(|window, cx| window.simulate_next_frame(cx));
        view.run_until_parked();
        if card == "Search" {
            assert!(transfer_item_is_in(view, card, "Doing"));
            assert_eq!(focused(view)["selected"], true);
        }
        if cancel {
            press("escape", view);
        }
        view.simulate_mouse_up(target, gpui::MouseButton::Left, mods);
        view.run_until_parked();
        assert!(
            transfer_item_is_in(view, card, expected),
            "{card} should be in {expected}"
        );
    }
}

#[gpui::test]
fn drag_demo_board_finish_button_moves_the_card_and_announces_its_column(cx: &mut TestAppContext) {
    let view = mount("behaviors/transfer-board", cx);
    press("tab", view);
    click("Move Search to Done", view);
    assert!(transfer_item_is_in(view, "Search", "Done"));
    assert!(view.debug_bounds("Move Search to Done").is_none());
    assert!(view.debug_bounds("Search").unwrap().top() < view.debug_bounds("Icons").unwrap().top());
    assert_eq!(focused(view)["label"], "Search");
    wait(100, view);
    assert!(
        nodes("Status", view)
            .iter()
            .any(|node| node["label"] == "Search is in Done now.")
    );
}

#[gpui::test]
fn drag_demo_packing_moves_one_item_between_named_lists(cx: &mut TestAppContext) {
    let view = mount("behaviors/transfer", cx);
    let lists = nodes("ListBox", view);
    for name in ["Closet", "Bag"] {
        assert!(lists.iter().any(|list| list["label"] == name));
    }

    press("tab", view);
    assert_eq!(focused(view)["label"], "Jacket");
    press("right", view);
    assert_eq!(focused(view)["label"], "Passport");
    press("left space right", view);
    assert_eq!(focused(view)["label"], "Jacket");
    assert_eq!(focused(view)["selected"], true);
    assert!(transfer_item_is_in(view, "Jacket", "Bag"));
    press("escape", view);
    assert!(transfer_item_is_in(view, "Jacket", "Closet"));
    assert_eq!(focused(view)["selected"], false);

    press("space right space", view);
    assert!(transfer_item_is_in(view, "Jacket", "Bag"));
    assert!(transfer_item_is_in(view, "Boots", "Closet"));
    assert_eq!(focused(view)["label"], "Jacket");
    assert_eq!(focused(view)["selected"], false);
    wait(100, view);
    assert!(
        nodes("Status", view)
            .iter()
            .any(|node| node["label"] == "Dropped Jacket in bag, position 1 of 3.")
    );
}

#[gpui::test]
fn drag_demo_teams_names_columns_and_navigates_between_people(cx: &mut TestAppContext) {
    let view = mount("behaviors/transfer-teams", cx);
    assert!(
        nodes("Group", view)
            .iter()
            .any(|group| group["label"] == "Team assignments")
    );
    let lists = nodes("ListBox", view);
    for name in ["Unassigned", "Design", "Support"] {
        assert!(lists.iter().any(|list| list["label"] == name));
    }
    let unassigned = view.debug_bounds("Unassigned").unwrap();
    let design = view.debug_bounds("Design").unwrap();
    let support = view.debug_bounds("Support").unwrap();
    assert!(unassigned.right() <= design.left() && unassigned.right() <= support.left());
    assert!(design.bottom() <= support.top());

    press("tab", view);
    assert_eq!(focused(view)["label"], "Ana Designer");
    press("right", view);
    assert_eq!(focused(view)["label"], "Chloe Designer");
    press("down", view);
    assert_eq!(focused(view)["label"], "Dev Analyst");
    press("down", view);
    assert_eq!(focused(view)["label"], "Gus Manager");
}

#[gpui::test]
fn drag_demo_teams_drop_and_cancel_change_only_the_picked_person(cx: &mut TestAppContext) {
    let view = mount("behaviors/transfer-teams", cx);
    press("tab space right", view);
    assert!(transfer_item_is_in(view, "Ana", "Design"));
    assert!(transfer_item_is_in(view, "Ben", "Unassigned"));
    assert_eq!(
        nodes("ListBoxOption", view)
            .iter()
            .filter(|person| person["selected"] == true)
            .count(),
        1
    );
    press("escape", view);
    assert!(transfer_item_is_in(view, "Ana", "Unassigned"));
    assert_eq!(focused(view)["label"], "Ana Designer");
    assert_eq!(focused(view)["selected"], false);

    press("space right space", view);
    assert!(transfer_item_is_in(view, "Ana", "Design"));
    assert_eq!(focused(view)["selected"], false);
    wait(100, view);
    assert!(
        nodes("Status", view)
            .iter()
            .any(|node| node["label"] == "Ana joined Design.")
    );

    press("space left space", view);
    assert!(transfer_item_is_in(view, "Ana", "Unassigned"));
    assert_eq!(focused(view)["label"], "Ana Designer");
    wait(100, view);
    assert!(
        nodes("Status", view)
            .iter()
            .any(|node| node["label"] == "Ana is unassigned.")
    );
}

#[gpui::test]
fn drag_demo_teams_shift_clicks_do_not_form_a_multi_person_drag(cx: &mut TestAppContext) {
    let view = mount("behaviors/transfer-teams", cx);
    let mods = Modifiers::none();
    let ana = view.debug_bounds("Ana").unwrap().center();
    let ben = view.debug_bounds("Ben").unwrap().center();
    for person in [ana, ben] {
        view.simulate_click(
            person,
            Modifiers {
                shift: true,
                ..mods
            },
        );
        view.run_until_parked();
    }
    let gus = view.debug_bounds("Gus").unwrap().center();
    view.simulate_mouse_move(ana, None, mods);
    view.simulate_mouse_down(ana, gpui::MouseButton::Left, mods);
    view.simulate_mouse_move(gus, gpui::MouseButton::Left, mods);
    view.update(|window, cx| window.simulate_next_frame(cx));
    view.simulate_mouse_up(gus, gpui::MouseButton::Left, mods);
    view.run_until_parked();
    assert!(transfer_item_is_in(view, "Ana", "Support"));
    assert!(transfer_item_is_in(view, "Ben", "Unassigned"));
    wait(100, view);
    assert!(
        nodes("Status", view)
            .iter()
            .any(|node| node["label"] == "Ana joined Support.")
    );
}

#[gpui::test]
fn drag_demo_meals_carries_past_a_full_day_and_cancels(cx: &mut TestAppContext) {
    let view = mount("behaviors/transfer-meals", cx);
    let days = nodes("ListBox", view);
    for day in ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday"] {
        assert!(days.iter().any(|list| list["label"] == day));
    }
    let soup = |view: &mut VisualTestContext| view.debug_bounds("Tomato soup").unwrap();
    let salad = |view: &mut VisualTestContext| view.debug_bounds("Greek salad").unwrap();
    press("tab", view);
    assert_eq!(focused(view)["label"], "Tomato soup 25 min");
    assert!(soup(view).top() < salad(view).top());

    press("space down", view);
    assert!(transfer_item_is_in(view, "Tomato soup", "Monday"));
    assert!(soup(view).top() > salad(view).top());
    press("down", view);
    assert!(transfer_item_is_in(view, "Tomato soup", "Tuesday"));
    assert!(soup(view).top() < view.debug_bounds("Bean tacos").unwrap().top());
    press("down down", view);
    assert!(transfer_item_is_in(view, "Tomato soup", "Wednesday"));
    press("down", view);
    assert!(transfer_item_is_in(view, "Tomato soup", "Friday"));
    assert_eq!(focused(view)["selected"], true);

    press("escape", view);
    assert!(transfer_item_is_in(view, "Tomato soup", "Monday"));
    assert!(soup(view).top() < salad(view).top());
    assert_eq!(focused(view)["selected"], false);
    press("space down down down down down space", view);
    assert!(transfer_item_is_in(view, "Tomato soup", "Friday"));
    assert!(transfer_item_is_in(view, "Veggie curry", "Thursday"));
    assert!(transfer_item_is_in(view, "Lemon pasta", "Thursday"));
    assert_eq!(focused(view)["selected"], false);
}

#[gpui::test]
fn drag_demo_columns_updates_the_preview_using_the_picked_column(cx: &mut TestAppContext) {
    let view = mount("behaviors/transfer-columns", cx);
    let has_label = |role: &str, label: &str, view: &mut VisualTestContext| {
        nodes(role, view).iter().any(|node| node["label"] == label)
    };
    assert!(has_label("Region", "Preview", view));
    assert!(has_label("Table", "Members", view));
    assert!(has_label("ColumnHeader", "Role", view));
    assert!(has_label("Cell", "Designer", view));
    assert!(!has_label("Cell", "Lisbon", view));

    press("tab", view);
    gpui_ui_sdk::testing::settle(view);
    assert_eq!(focused(view)["label"], "City");
    assert_eq!(focused(view)["selected"], true);
    click("Show Column", view);
    assert!(transfer_item_is_in(view, "City", "Shown columns"));
    assert!(has_label("ColumnHeader", "City", view));
    for city in ["Lisbon", "Oslo", "Lima"] {
        assert!(has_label("Cell", city, view));
    }
    let picked = nodes("ListBoxOption", view)
        .into_iter()
        .find(|option| option["selected"] == true)
        .unwrap();
    assert_eq!(picked["label"], "Joined");

    click("Role", view);
    gpui_ui_sdk::testing::settle(view);
    assert_eq!(focused(view)["label"], "Role");
    assert_eq!(focused(view)["selected"], true);
    click("Hide Column", view);
    assert!(transfer_item_is_in(view, "Role", "Hidden columns"));
    assert!(!has_label("ColumnHeader", "Role", view));
    assert!(!has_label("Cell", "Designer", view));
    assert!(has_label("Cell", "Lisbon", view));
}

#[gpui::test]
fn drag_demo_columns_name_can_reorder_but_cannot_be_hidden(cx: &mut TestAppContext) {
    let view = mount("behaviors/transfer-columns", cx);
    click("Name", view);
    assert_eq!(focused(view)["label"], "Name");
    assert_eq!(focused(view)["selected"], true);
    click("Hide Column", view);
    assert!(transfer_item_is_in(view, "Name", "Shown columns"));

    click("Name", view);
    press("space left", view);
    assert!(transfer_item_is_in(view, "Name", "Shown columns"));
    press("down", view);
    let heading = |view: &mut VisualTestContext, name| view.debug_bounds(name).unwrap().left();
    assert!(heading(view, "Heading Name") > heading(view, "Heading Role"));
    press("escape", view);
    assert!(heading(view, "Heading Name") < heading(view, "Heading Role"));
    press("space down space", view);
    let name = view.debug_bounds("Name").unwrap();
    let role = view.debug_bounds("Role").unwrap();
    assert!(name.top() > role.top());
    assert!(transfer_item_is_in(view, "Name", "Shown columns"));
    assert!(
        nodes("ColumnHeader", view)
            .iter()
            .any(|header| header["label"] == "Name")
    );
}

#[gpui::test]
fn drag_demo_columns_keeps_keyboard_actions_and_preview_reachable(cx: &mut TestAppContext) {
    let view = mount("behaviors/transfer-columns", cx);
    press("tab tab", view);
    assert_eq!(focused(view)["label"], "Show Column");
    for label in ["City", "Joined"] {
        press("enter", view);
        view.simulate_event(gpui::KeyUpEvent {
            keystroke: gpui::Keystroke::parse("enter").unwrap(),
        });
        view.run_until_parked();
        assert!(transfer_item_is_in(view, label, "Shown columns"));
        assert_eq!(focused(view)["label"], "Show Column");
    }
    press("tab", view);
    assert_eq!(focused(view)["label"], "Hide Column");
    // City is now in Shown, which follows the action buttons in Tab order.
    press("tab", view);
    assert_eq!(focused(view)["label"], "City");
    press("tab", view);
    assert_eq!(focused(view)["label"], "Preview");
    let last = |view: &mut VisualTestContext| view.debug_bounds("Heading Joined").unwrap().right();
    let start = last(view);
    press("end", view);
    assert!(last(view) < start);
    assert!(last(view) <= view.debug_bounds("Preview").unwrap().right());
    press("home", view);
    assert_eq!(last(view), start);
}

#[gpui::test]
fn drag_demo_queue_shows_a_keyboard_draft_then_cancels_or_drops(cx: &mut TestAppContext) {
    let view = mount("behaviors/reorder-preview", cx);
    let first = |view: &mut VisualTestContext| view.debug_bounds("Track 01").unwrap().top();
    let second = |view: &mut VisualTestContext| view.debug_bounds("Track 02").unwrap().top();
    assert!(first(view) < second(view));
    press("tab space down", view);
    assert!(first(view) > second(view));
    assert_eq!(focused(view)["label"], "Track 01");
    assert_eq!(focused(view)["selected"], true);
    wait(100, view);
    assert_eq!(
        nodes("Status", view)[0]["label"],
        "Track 01, position 2 of 16."
    );
    press("escape", view);
    assert!(first(view) < second(view));
    assert_eq!(focused(view)["selected"], false);
    press("enter down enter", view);
    assert!(first(view) > second(view));
    assert_eq!(focused(view)["selected"], false);
    press("up", view);
    assert_eq!(focused(view)["label"], "Track 02");
    press("end", view);
    assert_eq!(focused(view)["label"], "Track 16");
    let queue = view.debug_bounds("queue").unwrap();
    let last = view.debug_bounds("Track 16").unwrap();
    assert!(last.bottom() <= queue.bottom() && last.top() >= queue.top());
}

#[gpui::test]
fn drag_demo_queue_projects_before_release_and_restores_on_escape(cx: &mut TestAppContext) {
    let view = mount("behaviors/reorder-preview", cx);
    let first = |view: &mut VisualTestContext| view.debug_bounds("Track 01").unwrap();
    let second = |view: &mut VisualTestContext| view.debug_bounds("Track 02").unwrap();
    let start = first(view).center();
    let end = second(view).center() + gpui::point(gpui::px(0.), gpui::px(4.));
    for cancel in [true, false] {
        let mods = Modifiers::none();
        view.simulate_mouse_move(start, None, mods);
        view.simulate_mouse_down(start, gpui::MouseButton::Left, mods);
        view.simulate_mouse_move(end, gpui::MouseButton::Left, mods);
        view.update(|window, cx| window.simulate_next_frame(cx));
        gpui_ui_sdk::testing::settle(view);
        assert!(first(view).top() > second(view).top());
        assert_eq!(focused(view)["selected"], true);
        if cancel {
            press("escape", view);
        }
        view.simulate_mouse_up(end, gpui::MouseButton::Left, mods);
        view.run_until_parked();
        assert_eq!(first(view).top() < second(view).top(), cancel);
        assert_eq!(focused(view)["selected"], false);
    }
}

#[gpui::test]
fn drag_demo_queue_tracks_a_stationary_pointer_while_scrolling(cx: &mut TestAppContext) {
    let view = mount("behaviors/reorder-preview", cx);
    let start = view.debug_bounds("Track 01").unwrap().center();
    let queue = view.debug_bounds("queue").unwrap();
    let end = gpui::point(start.x, queue.bottom() - gpui::px(5.));
    let mods = Modifiers::none();
    view.simulate_mouse_move(start, None, mods);
    view.simulate_mouse_down(start, gpui::MouseButton::Left, mods);
    view.simulate_mouse_move(end, gpui::MouseButton::Left, mods);
    for frame in 0..14 {
        view.update(|window, cx| {
            window.simulate_next_frame(cx);
            window.draw(cx).clear(cx);
        });
        let held = view.debug_bounds("Track 01").unwrap();
        for track in [
            "Track 02", "Track 03", "Track 04", "Track 05", "Track 06", "Track 07", "Track 08",
            "Track 09", "Track 10", "Track 11", "Track 12", "Track 13", "Track 14", "Track 15",
            "Track 16",
        ] {
            let row = view.debug_bounds(track).unwrap();
            assert_eq!(
                row.center().y < end.y,
                row.top() < held.top(),
                "frame {frame} {track} {row:?} {held:?} {end:?}"
            );
        }
    }
    let after = view.debug_bounds("Track 01").unwrap();
    let other = view.debug_bounds("Track 06").unwrap();
    assert!(other.bottom() < after.top(), "{other:?} {after:?}");
    assert!(
        after.top() <= end.y && after.bottom() + gpui::px(4.) >= end.y,
        "{after:?} {end:?}"
    );
    view.simulate_mouse_up(end, gpui::MouseButton::Left, mods);
    view.run_until_parked();
    assert_eq!(view.debug_bounds("Track 01").unwrap(), after);
    assert_eq!(focused(view)["selected"], false);
}

#[gpui::test]
fn up_next_reveals_focused_episodes_and_preserves_keyboard_drops(cx: &mut TestAppContext) {
    let view = mount("behaviors/auto-scroll-queue", cx);
    let bread =
        |view: &mut VisualTestContext| view.debug_bounds("Bread for Beginners").unwrap().top();
    let maps = |view: &mut VisualTestContext| view.debug_bounds("How Maps Get Made").unwrap().top();
    let clouds =
        |view: &mut VisualTestContext| view.debug_bounds("A Field Guide to Clouds").unwrap();
    let queue = view.debug_bounds("queue").unwrap();
    let first_top = bread(view);
    assert!(clouds(view).top() >= queue.bottom());
    press("tab end", view);
    assert_eq!(focused(view)["label"], "A Field Guide to Clouds, 35 min");
    let last = clouds(view);
    assert!(last.top() >= queue.top() && last.bottom() <= queue.bottom());
    press("home", view);
    assert_eq!(focused(view)["label"], "Bread for Beginners, 42 min");
    assert_eq!(bread(view), first_top);
    assert!(bread(view) < maps(view));

    press("space down", view);
    assert!(bread(view) > maps(view));
    wait(100, view);
    assert_eq!(
        nodes("Status", view)[0]["label"],
        "Bread for Beginners, position 2 of 16."
    );
    assert_eq!(focused(view)["selected"], true);
    press("escape", view);
    assert!(bread(view) < maps(view));
    assert_eq!(focused(view)["selected"], false);
    press("enter down enter", view);
    assert!(bread(view) > maps(view));
    assert_eq!(focused(view)["label"], "Bread for Beginners, 42 min");
    assert_eq!(focused(view)["selected"], false);
}

#[gpui::test]
fn up_next_scrolls_and_reorders_only_while_dragging_the_grip(cx: &mut TestAppContext) {
    let mods = Modifiers::none();
    let bread = |view: &mut VisualTestContext| view.debug_bounds("Bread for Beginners").unwrap();
    let maps = |view: &mut VisualTestContext| view.debug_bounds("How Maps Get Made").unwrap();
    let clouds =
        |view: &mut VisualTestContext| view.debug_bounds("A Field Guide to Clouds").unwrap().top();
    let frames = |view: &mut VisualTestContext| {
        for _ in 0..14 {
            view.update(|window, cx| {
                window.simulate_next_frame(cx);
                window.draw(cx).clear(cx);
            });
        }
    };
    let hold = |view: &mut VisualTestContext, start: gpui::Point<gpui::Pixels>| {
        let queue = view.debug_bounds("queue").unwrap();
        let end = gpui::point(start.x, queue.bottom() - gpui::px(5.));
        view.simulate_mouse_move(start, None, mods);
        view.simulate_mouse_down(start, gpui::MouseButton::Left, mods);
        view.simulate_mouse_move(end, gpui::MouseButton::Left, mods);
        frames(view);
        end
    };

    let view = mount("behaviors/auto-scroll-queue", cx);
    press("tab", view);
    let initial_offset = clouds(view);
    let title = bread(view).center();
    let end = hold(view, title);
    view.simulate_mouse_up(end, gpui::MouseButton::Left, mods);
    view.run_until_parked();
    assert_eq!(clouds(view), initial_offset);
    assert!(bread(view).top() < maps(view).top());

    for cancel in [true, false] {
        press("home", view);
        let initial_offset = clouds(view);
        let first = bread(view);
        let grip = gpui::point(first.left() + gpui::px(12.), first.center().y);
        let end = hold(view, grip);
        assert!(clouds(view) < initial_offset);
        assert!(bread(view).top() > maps(view).top());
        assert_eq!(focused(view)["selected"], true);
        if cancel {
            press("escape", view);
        }
        view.simulate_mouse_up(end, gpui::MouseButton::Left, mods);
        view.run_until_parked();
        let stopped_offset = clouds(view);
        frames(view);
        assert_eq!(clouds(view), stopped_offset);
        assert_eq!(bread(view).top() < maps(view).top(), cancel);
        assert_eq!(focused(view)["selected"], false);
    }
}

#[gpui::test]
fn week_plan_projects_keyboard_transfers_and_reveals_sunday(cx: &mut TestAppContext) {
    let view = mount("behaviors/auto-scroll-board", cx);
    let days = [
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
        "Sunday",
    ];
    let lists = nodes("ListBox", view);
    assert_eq!(lists.len(), days.len());
    for day in days {
        assert!(lists.iter().any(|list| list["label"] == day), "{day}");
    }
    assert!(
        nodes("ListBoxOption", view)
            .iter()
            .any(|task| task["label"] == "Team standup, Work")
    );

    let plants = |view: &mut VisualTestContext| view.debug_bounds("Water the plants").unwrap();
    let in_day = |view: &mut VisualTestContext, day| {
        let task = plants(view);
        let list = view.debug_bounds(day).unwrap();
        task.left() >= list.left() && task.right() <= list.right()
    };
    let board = view.debug_bounds("drag-movement").unwrap();
    assert!(view.debug_bounds("Sunday").unwrap().left() >= board.right());
    press("tab tab", view);
    assert_eq!(focused(view)["label"], "Water the plants, Home");
    assert!(in_day(view, "Monday"));
    press("space right", view);
    assert!(in_day(view, "Tuesday"));
    wait(100, view);
    assert_eq!(
        nodes("Status", view)[0]["label"],
        "Water the plants, Tuesday, position 1 of 3."
    );
    assert_eq!(focused(view)["label"], "Water the plants, Home");
    assert_eq!(focused(view)["selected"], true);
    press("escape", view);
    assert!(in_day(view, "Monday"));
    assert_eq!(focused(view)["selected"], false);
    press("enter right enter", view);
    assert!(in_day(view, "Tuesday"));
    assert_eq!(focused(view)["selected"], false);

    press("right right right right right", view);
    assert_eq!(focused(view)["label"], "Meal prep, Home");
    let sunday_task = view.debug_bounds("Meal prep").unwrap();
    assert!(sunday_task.left() >= board.left() && sunday_task.right() <= board.right());
}

#[gpui::test]
fn week_plan_scrolls_monday_under_a_stationary_pointer_and_cancels(cx: &mut TestAppContext) {
    let view = mount("behaviors/auto-scroll-board", cx);
    let plants = |view: &mut VisualTestContext| view.debug_bounds("Water the plants").unwrap();
    let standup = |view: &mut VisualTestContext| view.debug_bounds("Team standup").unwrap();
    let monday = view.debug_bounds("Monday").unwrap();
    let start = plants(view).center();
    let end = gpui::point(start.x, monday.bottom() - gpui::px(5.));
    let mods = Modifiers::none();
    view.simulate_mouse_move(start, None, mods);
    view.simulate_mouse_down(start, gpui::MouseButton::Left, mods);
    view.simulate_mouse_move(end, gpui::MouseButton::Left, mods);
    week_plan_frames(1, view);
    let initial_standup = standup(view).top();
    let initial_report = view.debug_bounds("Send the report").unwrap();
    assert!(plants(view).top() < initial_report.top());

    for _ in 0..32 {
        week_plan_frames(1, view);
        if plants(view).top() > view.debug_bounds("Send the report").unwrap().top() {
            break;
        }
    }
    assert!(standup(view).top() < initial_standup);
    assert!(plants(view).top() > view.debug_bounds("Send the report").unwrap().top());
    assert_eq!(focused(view)["selected"], true);
    press("escape", view);
    view.simulate_mouse_up(end, gpui::MouseButton::Left, mods);
    view.run_until_parked();
    assert!(plants(view).top() < standup(view).top());
    assert_eq!(focused(view)["selected"], false);
    let stopped = standup(view);
    week_plan_frames(3, view);
    assert_eq!(standup(view), stopped);
}

#[gpui::test]
fn week_plan_scrolls_the_board_under_a_stationary_pointer_and_drops(cx: &mut TestAppContext) {
    let view = mount("behaviors/auto-scroll-board", cx);
    let plants = |view: &mut VisualTestContext| view.debug_bounds("Water the plants").unwrap();
    let board = view.debug_bounds("drag-movement").unwrap();
    let start = plants(view).center();
    let end = gpui::point(board.right() - gpui::px(5.), start.y);
    let mods = Modifiers::none();
    view.simulate_mouse_move(start, None, mods);
    view.simulate_mouse_down(start, gpui::MouseButton::Left, mods);
    view.simulate_mouse_move(end, gpui::MouseButton::Left, mods);
    week_plan_frames(1, view);
    let sunday = view.debug_bounds("Sunday").unwrap();
    let placement = plants(view).left() - sunday.left();

    for frame in 0..60 {
        week_plan_frames(1, view);
        for day in [
            "Monday",
            "Tuesday",
            "Wednesday",
            "Thursday",
            "Friday",
            "Saturday",
            "Sunday",
        ] {
            let list = view.debug_bounds(day).unwrap();
            if list.contains(&end) {
                let task = plants(view);
                assert!(
                    task.left() >= list.left() && task.right() <= list.right(),
                    "frame {frame} {day} {list:?} {task:?} {end:?}"
                );
            }
        }
    }
    let scrolled_sunday = view.debug_bounds("Sunday").unwrap();
    assert!(scrolled_sunday.left() < sunday.left());
    let draft = plants(view);
    assert!(draft.left() - scrolled_sunday.left() > placement);
    assert!(draft.left() >= scrolled_sunday.left() && draft.right() <= scrolled_sunday.right());
    assert_eq!(focused(view)["selected"], true);
    view.simulate_mouse_up(end, gpui::MouseButton::Left, mods);
    view.run_until_parked();
    let stopped = view.debug_bounds("Sunday").unwrap();
    assert_eq!(
        plants(view).left() - stopped.left(),
        draft.left() - scrolled_sunday.left()
    );
    assert_eq!(focused(view)["selected"], false);
    week_plan_frames(3, view);
    assert_eq!(view.debug_bounds("Sunday").unwrap(), stopped);
}

fn week_plan_frames(count: usize, view: &mut VisualTestContext) {
    for _ in 0..count {
        view.update(|window, cx| {
            window.simulate_next_frame(cx);
            window.draw(cx).clear(cx);
        });
    }
}

#[gpui::test]
fn drag_demo_album_respects_endpoints_and_modified_navigation(cx: &mut TestAppContext) {
    let view = mount("behaviors/drag-preview-album", cx);
    press("tab end space home ctrl-right space", view);
    let selected = nodes("ListBoxOption", view)
        .into_iter()
        .filter(|option| option["selected"] == true)
        .map(|option| option["label"].as_str().unwrap().to_owned())
        .collect::<Vec<_>>();
    assert_eq!(selected, ["Morning fog", "City rooftops"]);
}

#[gpui::test]
fn drag_demo_album_keeps_photos_and_folders_separate_and_reachable(cx: &mut TestAppContext) {
    use gpui::{px, size};
    let view = mount("behaviors/drag-preview-album", cx);
    for width in [320., 375., 439., 440., 600.] {
        view.simulate_resize(size(px(width), px(570.)));
        gpui_ui_sdk::testing::settle(view);
        let first = view.debug_bounds("preview-source-0").unwrap();
        let photo = view.debug_bounds("preview-source-11").unwrap();
        let album = view.debug_bounds("preview-target-0").unwrap();
        let last = view.debug_bounds("preview-target-2").unwrap();
        if width < 440. {
            assert!(
                first.left() <= px(1.) && photo.right() >= px(width - 1.),
                "{width} {first:?} {photo:?}"
            );
            assert!(album.left() <= px(1.) && album.right() >= px(width - 1.));
            assert!(photo.bottom() < album.top());
        } else {
            assert_eq!(album.size.width, px(176.));
            assert!(photo.right() < album.left());
        }
        assert!((first.size.width - first.size.height).abs() <= px(1.));
        assert!(
            first.size.width >= px(40.) && photo.size.width >= px(40.),
            "{width} {first:?} {photo:?}"
        );
        assert!(
            photo.right() <= album.left() || photo.bottom() <= album.top(),
            "{width} {photo:?} {album:?}"
        );
        assert!(
            first.left() >= px(0.)
                && last.right() <= px(width)
                && last.bottom() <= px(570.)
                && photo.bottom() <= px(570.),
            "{width} {first:?} {photo:?} {last:?}"
        );
    }
}

#[gpui::test]
fn drag_demo_album_cancellation_keeps_the_picked_selection(cx: &mut TestAppContext) {
    let view = mount("behaviors/drag-preview-album", cx);
    click("preview-source-0", view);
    let start = view.debug_bounds("preview-source-0").unwrap().center();
    let target = view.debug_bounds("preview-target-2").unwrap().center();
    let mods = Modifiers::none();
    view.simulate_mouse_move(start, None, mods);
    view.simulate_mouse_down(start, gpui::MouseButton::Left, mods);
    view.simulate_mouse_move(target, gpui::MouseButton::Left, mods);
    view.update(|window, cx| window.simulate_next_frame(cx));
    press("escape", view);
    view.simulate_mouse_up(target, gpui::MouseButton::Left, mods);
    view.run_until_parked();
    assert!(
        nodes("Button", view)
            .iter()
            .any(|album| album["label"] == "Add 1 photo to Family")
    );
    press("escape", view);
    assert!(
        nodes("Button", view)
            .iter()
            .any(|album| album["label"] == "Family, 0 photos")
    );
}

#[gpui::test]
fn drag_demo_album_carries_the_selection_at_press_and_leaves_later_choices(
    cx: &mut TestAppContext,
) {
    let view = mount("behaviors/drag-preview-album", cx);
    press("tab space right space", view);
    let start = view.debug_bounds("preview-source-1").unwrap().center();
    let target = view.debug_bounds("preview-target-1").unwrap().center();
    assert!(view.debug_bounds("preview-source-1").unwrap().size.width > gpui::px(40.));
    let mods = Modifiers::none();
    view.simulate_mouse_move(start, None, mods);
    view.simulate_mouse_down(start, gpui::MouseButton::Left, mods);
    press("right space", view);
    let selected = |view: &mut VisualTestContext| {
        nodes("ListBoxOption", view)
            .into_iter()
            .filter(|option| option["selected"] == true)
            .map(|option| option["label"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(selected(view).len(), 3);
    view.simulate_mouse_move(target, gpui::MouseButton::Left, mods);
    view.update(|window, cx| window.simulate_next_frame(cx));
    view.simulate_mouse_up(target, gpui::MouseButton::Left, mods);
    view.run_until_parked();
    assert_eq!(selected(view), ["Tide pools"]);
    press("escape", view);
    assert!(selected(view).is_empty());
    let albums = nodes("Button", view);
    for label in [
        "Favorites, 1 photo",
        "Road trip, 2 photos",
        "Family, 0 photos",
    ] {
        assert!(
            albums.iter().any(|album| album["label"] == label),
            "{label}: {albums:?}"
        );
    }
}

#[gpui::test]
fn drag_demo_album_moves_two_selected_photos_to_favorites(cx: &mut TestAppContext) {
    let view = mount("behaviors/drag-preview-album", cx);
    press("tab space right space", view);
    assert_eq!(
        nodes("ListBoxOption", view)
            .iter()
            .filter(|option| option["selected"] == true)
            .count(),
        2
    );
    press("tab", view);
    assert_eq!(focused(view)["label"], "Add 2 photos to Favorites");
    press("enter", view);
    view.simulate_event(gpui::KeyUpEvent {
        keystroke: gpui::Keystroke::parse("enter").unwrap(),
    });
    view.run_until_parked();
    wait(100, view);
    assert_eq!(
        nodes("Status", view)[0]["label"],
        "1 photo added to Favorites."
    );
    assert_eq!(focused(view)["label"], "Favorites, 2 photos");
    assert!(
        !nodes("ListBoxOption", view)
            .iter()
            .any(|option| option["selected"] == true)
    );
}

#[gpui::test]
fn drag_demo_pages_has_one_roving_stop_and_no_selection_or_disclosure(cx: &mut TestAppContext) {
    let view = mount("behaviors/tree-reorder", cx);
    assert_eq!(nodes("Tree", view)[0]["label"], "Pages");
    let rows = nodes("TreeItem", view);
    assert_eq!(rows.len(), 6);
    assert!(
        rows.iter()
            .all(|row| row["selected"].is_null() && row["expanded"].is_null())
    );

    press("tab", view);
    assert_eq!(focused(view)["label"], "Guides");
    for (keys, label) in [
        ("down", "Install"),
        ("down", "Forms"),
        ("tab shift-tab", "Forms"),
        ("up", "Install"),
        ("end", "Changelog"),
        ("home", "Guides"),
    ] {
        press(keys, view);
        assert_eq!(focused(view)["label"], label);
    }
}

#[gpui::test]
fn drag_demo_pages_projects_depth_cancels_then_navigates_the_dropped_order(
    cx: &mut TestAppContext,
) {
    let view = mount("behaviors/tree-reorder", cx);
    press("tab down down", view);
    assert_eq!(focused(view)["label"], "Forms");
    assert_eq!(focused(view)["level"], 2);
    let original = view.debug_bounds("Forms").unwrap();

    press("space left", view);
    assert_eq!(focused(view)["level"], 1);
    press("end", view);
    assert_eq!(focused(view)["label"], "Forms");
    assert!(
        view.debug_bounds("Forms").unwrap().top() > view.debug_bounds("Changelog").unwrap().top()
    );
    press("escape", view);
    assert_eq!(focused(view)["label"], "Forms");
    assert_eq!(focused(view)["level"], 2);
    assert_eq!(view.debug_bounds("Forms").unwrap(), original);

    press("enter left end enter", view);
    assert_eq!(focused(view)["label"], "Forms");
    assert_eq!(focused(view)["level"], 1);
    assert!(
        view.debug_bounds("Forms").unwrap().top() > view.debug_bounds("Changelog").unwrap().top()
    );
    press("up", view);
    assert_eq!(focused(view)["label"], "Changelog");
    press("down", view);
    assert_eq!(focused(view)["label"], "Forms");
    press("home down down", view);
    assert_eq!(focused(view)["label"], "Reference");
    press("end", view);
    assert_eq!(focused(view)["label"], "Forms");
}

#[gpui::test]
fn drag_demo_pages_pointer_uses_twenty_pixel_indent_and_cancels(cx: &mut TestAppContext) {
    let view = mount("behaviors/tree-reorder", cx);
    let bounds = view.debug_bounds("Forms").unwrap();
    let guide = view.debug_bounds("Guides").unwrap();
    assert_eq!(bounds.left() - guide.left(), gpui::px(20.));
    let start = bounds.center();
    let mods = Modifiers::none();
    view.simulate_mouse_move(start, None, mods);
    view.simulate_mouse_down(start, gpui::MouseButton::Left, mods);
    let shift = |dx| start - gpui::point(gpui::px(dx), gpui::px(0.));
    for (dx, level) in [(9., 2), (11., 1)] {
        view.simulate_mouse_move(shift(dx), gpui::MouseButton::Left, mods);
        view.update(|window, cx| window.simulate_next_frame(cx));
        gpui_ui_sdk::testing::settle(view);
        assert_eq!(focused(view)["label"], "Forms");
        assert_eq!(focused(view)["level"], level);
    }
    assert_eq!(view.debug_bounds("Forms").unwrap().left(), guide.left());
    press("escape", view);
    view.simulate_mouse_up(shift(11.), gpui::MouseButton::Left, mods);
    view.run_until_parked();
    assert_eq!(view.debug_bounds("Forms").unwrap(), bounds);
    assert_eq!(focused(view)["level"], 2);
    wait(100, view);
    assert_eq!(
        nodes("Status", view)[0]["label"],
        "Moved Forms back to level 2 in Guides, position 2 of 2."
    );
}

#[gpui::test]
fn drag_demo_handbook_renumbers_whole_sections_during_draft_and_drop(cx: &mut TestAppContext) {
    let view = mount("behaviors/tree-reorder-outline", cx);
    assert_eq!(nodes("Tree", view)[0]["label"], "Team Handbook outline");
    let sections = |view: &mut VisualTestContext| {
        let rows = nodes("TreeItem", view);
        ["Meetings", "Weekly Planning", "Working Hours"].map(|title| {
            rows.iter()
                .find_map(|row| row["label"].as_str().filter(|label| label.contains(title)))
                .unwrap()
                .to_owned()
        })
    };
    let initial = [
        "2.2 Meetings, 5 min",
        "2.2.1 Weekly Planning, 2 min",
        "2.1 Working Hours, 4 min",
    ];
    let moved = [
        "2.1 Meetings, 5 min",
        "2.1.1 Weekly Planning, 2 min",
        "2.2 Working Hours, 4 min",
    ];
    assert_eq!(sections(view), initial);
    click("Meetings", view);
    press("space up", view);
    assert_eq!(sections(view), moved);
    press("escape", view);
    assert_eq!(sections(view), initial);
    press("space up space", view);
    assert_eq!(sections(view), moved);
    assert_eq!(focused(view)["label"], moved[0]);
    press("down", view);
    assert_eq!(focused(view)["label"], moved[1]);
}

#[gpui::test]
fn drag_demo_handbook_hides_minutes_at_narrow_width_and_preserves_focus(cx: &mut TestAppContext) {
    let view = mount("behaviors/tree-reorder-outline", cx);
    click("Meetings", view);
    for (width, expected) in [
        (352., "2.2 Meetings, 5 min"),
        (351., "2.2 Meetings"),
        (320., "2.2 Meetings"),
        (400., "2.2 Meetings, 5 min"),
    ] {
        view.simulate_resize(gpui::size(gpui::px(width), gpui::px(480.)));
        gpui_ui_sdk::testing::settle(view);
        assert_eq!(focused(view)["label"], expected);
        assert!(view.debug_bounds("Meetings").unwrap().right() <= gpui::px(width));
    }
}

#[gpui::test]
fn drag_demo_limits_vetoes_inbox_pickup_and_preserves_subtree_depth(cx: &mut TestAppContext) {
    let view = mount("behaviors/tree-reorder-limits", cx);
    assert_eq!(nodes("Tree", view)[0]["label"], "Folders");
    press("tab", view);
    assert_eq!(focused(view)["label"], "Inbox");
    assert_eq!(focused(view)["value"], "12");
    press("space down", view);
    assert_eq!(focused(view)["label"], "Work");
    assert!(view.debug_bounds("Inbox").unwrap().top() < view.debug_bounds("Work").unwrap().top());

    press("space right", view);
    assert_eq!(focused(view)["level"], 1);
    let level = |name, view: &mut VisualTestContext| {
        nodes("TreeItem", view)
            .into_iter()
            .find(|row| row["label"] == name)
            .unwrap()["level"]
            .clone()
    };
    assert_eq!(level("Reports", view), 2);
    assert_eq!(level("Drafts", view), 2);
    press("escape", view);
    click("Indent Work", view);
    assert_eq!(focused(view)["label"], "Work");
    assert_eq!(focused(view)["level"], 1);
    assert_eq!(level("Drafts", view), 2);
}

#[gpui::test]
fn drag_demo_limits_buttons_preserve_row_focus_and_keyboard_drop_announces_level(
    cx: &mut TestAppContext,
) {
    let view = mount("behaviors/tree-reorder-limits", cx);
    click("Drafts", view);
    assert_eq!(focused(view)["level"], 2);
    click("Indent Drafts", view);
    assert_eq!(focused(view)["label"], "Drafts");
    assert_eq!(focused(view)["level"], 2);
    click("Outdent Drafts", view);
    assert_eq!(focused(view)["label"], "Drafts");
    assert_eq!(focused(view)["level"], 1);
    press("space right space", view);
    assert_eq!(focused(view)["label"], "Drafts");
    assert_eq!(focused(view)["level"], 2);
    wait(100, view);
    assert!(
        nodes("Status", view)
            .iter()
            .any(|node| node["label"] == "Drafts moved, level 2.")
    );
}

#[gpui::test]
fn drag_demo_folders_disclosure_and_focus_do_not_change_the_open_pane(cx: &mut TestAppContext) {
    let view = mount("behaviors/tree-reorder-folders", cx);
    assert_eq!(nodes("Tree", view)[0]["label"], "Folders");
    assert_eq!(nodes("Region", view)[0]["label"], "Open folder");
    for selector in [
        "folder-path-Projects",
        "folder-title-Website",
        "home.md",
        "pricing.md",
        "about.md",
    ] {
        assert!(view.debug_bounds(selector).is_some(), "{selector}");
    }
    assert!(view.debug_bounds("Soups").is_none());
    press("tab right", view);
    assert_eq!(focused(view)["label"], "Website");
    assert_eq!(focused(view)["value"], "3");
    press("right left left", view);
    assert_eq!(focused(view)["label"], "Website");
    assert_eq!(focused(view)["expanded"], false);
    assert!(view.debug_bounds("Drafts").is_none());
    assert!(view.debug_bounds("folder-title-Website").is_some());

    click("Toggle Website", view);
    assert_eq!(focused(view)["label"], "Website");
    assert_eq!(focused(view)["expanded"], true);
    press("right enter", view);
    assert_eq!(focused(view)["label"], "Drafts");
    assert!(
        view.debug_bounds("folder-path-Projects / Website")
            .is_some()
    );
    assert!(view.debug_bounds("new-menu.md").is_some());

    press("end enter", view);
    assert_eq!(focused(view)["label"], "Archive");
    assert!(view.debug_bounds("folder-path-All folders").is_some());
    assert!(view.debug_bounds("No files yet.").is_some());
}

#[gpui::test]
fn drag_demo_folders_breadcrumb_uses_committed_parents_and_drop_opens_new_parent(
    cx: &mut TestAppContext,
) {
    let view = mount("behaviors/tree-reorder-folders", cx);
    press("tab right right enter", view);
    assert_eq!(focused(view)["label"], "Drafts");
    press("space left", view);
    assert_eq!(focused(view)["level"], 2);
    assert!(
        view.debug_bounds("folder-path-Projects / Website")
            .is_some()
    );
    press("escape", view);
    assert_eq!(focused(view)["level"], 3);
    assert!(
        view.debug_bounds("folder-path-Projects / Website")
            .is_some()
    );
    press("space left space", view);
    assert_eq!(focused(view)["level"], 2);
    assert!(view.debug_bounds("folder-path-Projects").is_some());
    assert!(view.debug_bounds("new-menu.md").is_some());

    press("end up enter", view);
    assert_eq!(focused(view)["label"], "Travel");
    assert!(view.debug_bounds("Soups").is_none());
    press("space right space", view);
    assert_eq!(focused(view)["label"], "Travel");
    assert_eq!(focused(view)["level"], 2);
    assert!(view.debug_bounds("folder-path-Recipes").is_some());
    assert!(view.debug_bounds("Soups").is_some());
    assert!(view.debug_bounds("Baking").is_some());
}

#[gpui::test]
fn drag_demo_folders_pointer_drop_keeps_the_open_folder_until_click(cx: &mut TestAppContext) {
    let view = mount("behaviors/tree-reorder-folders", cx);
    let start = view.debug_bounds("Launch").unwrap().center();
    let end = start - gpui::point(gpui::px(16.), gpui::px(0.));
    let mods = Modifiers::none();
    view.simulate_mouse_move(start, None, mods);
    view.simulate_mouse_down(start, gpui::MouseButton::Left, mods);
    assert_eq!(focused(view)["level"], 2);
    view.simulate_mouse_move(end, gpui::MouseButton::Left, mods);
    view.update(|window, cx| window.simulate_next_frame(cx));
    gpui_ui_sdk::testing::settle(view);
    view.simulate_mouse_up(end, gpui::MouseButton::Left, mods);
    view.run_until_parked();
    assert_eq!(focused(view)["label"], "Launch");
    assert_eq!(focused(view)["level"], 1);
    assert!(view.debug_bounds("folder-title-Website").is_some());
    click("Launch", view);
    assert!(view.debug_bounds("checklist.md").is_some());
    assert!(view.debug_bounds("folder-path-All folders").is_some());
}

#[gpui::test]
fn drag_demo_folders_stack_the_file_pane_below_416(cx: &mut TestAppContext) {
    let view = mount("behaviors/tree-reorder-folders", cx);
    click("Toggle Recipes", view);
    for width in [416., 415., 320., 480.] {
        view.simulate_resize(gpui::size(gpui::px(width), gpui::px(570.)));
        gpui_ui_sdk::testing::settle(view);
        let tree = view.debug_bounds("drag-tree").unwrap();
        let pane = view.debug_bounds("folder-pane").unwrap();
        assert!(view.debug_bounds("about.md").unwrap().bottom() <= gpui::px(570.));
        if width < 416. {
            assert!(tree.bottom() <= pane.top(), "{tree:?} {pane:?}");
        } else {
            assert!(tree.right() <= pane.left(), "{tree:?} {pane:?}");
        }
        assert!(pane.right() <= gpui::px(width));
        assert!(view.debug_bounds("folder-title-Website").is_some());
    }
}

#[gpui::test]
fn drag_demo_layers_buttons_move_sibling_branches_and_lock_vetoes_pickup(cx: &mut TestAppContext) {
    let view = mount("behaviors/tree-reorder-layers", cx);
    assert_eq!(nodes("Tree", view)[0]["label"], "Layers");
    assert_eq!(nodes("Image", view)[0]["label"], "Page layout");
    assert!(
        nodes("TreeItem", view)
            .iter()
            .any(|row| row["label"] == "Sign Up" && row["selected"] == true)
    );
    for label in ["Move Up", "Move Down", "Lock", "Header Locked"] {
        press("tab", view);
        assert_eq!(focused(view)["label"], label);
    }
    gpui_ui_sdk::testing::settle(view);
    assert_eq!(focused(view)["selected"], true);
    press("space down", view);
    assert_eq!(focused(view)["label"], "Logo");
    let logo = view.debug_bounds("Logo").unwrap();
    click("Move Up", view);
    assert_eq!(view.debug_bounds("Logo").unwrap(), logo);
    click("Move Down", view);
    assert!(view.debug_bounds("Menu").unwrap().top() < view.debug_bounds("Logo").unwrap().top());
    assert!(view.debug_bounds("Header").unwrap().top() < view.debug_bounds("Menu").unwrap().top());

    click("Hero", view);
    click("Move Up", view);
    assert!(view.debug_bounds("Hero").unwrap().top() < view.debug_bounds("Heading").unwrap().top());
    assert!(
        view.debug_bounds("Sign Up").unwrap().top() < view.debug_bounds("Header").unwrap().top()
    );
    click("Lock", view);
    assert_eq!(focused(view)["toggled"], "True");
    let start = view.debug_bounds("Hero").unwrap().center();
    let end = view.debug_bounds("Footer").unwrap().center();
    let mods = Modifiers::none();
    view.simulate_mouse_down(start, gpui::MouseButton::Left, mods);
    view.simulate_mouse_move(end, gpui::MouseButton::Left, mods);
    view.simulate_mouse_up(end, gpui::MouseButton::Left, mods);
    gpui_ui_sdk::testing::settle(view);
    assert_eq!(view.debug_bounds("Hero").unwrap().center(), start);
    assert_eq!(focused(view)["label"], "Hero Locked");
    press("space down", view);
    assert_eq!(focused(view)["label"], "Heading");
    click("Hero", view);
    click("Lock", view);
    click("Hero", view);
    press("space down", view);
    assert_eq!(focused(view)["label"], "Hero");
    press("escape", view);
}

#[gpui::test]
fn drag_demo_layers_canvas_follows_projected_depth_and_committed_drop(cx: &mut TestAppContext) {
    let view = mount("behaviors/tree-reorder-layers", cx);
    click("Gallery", view);
    let gallery = |view: &mut VisualTestContext| view.debug_bounds("frame-Gallery").unwrap();
    let initial = gallery(view);
    press("space right", view);
    assert_eq!(focused(view)["level"], 2);
    let hero = view.debug_bounds("frame-Hero").unwrap();
    let nested = gallery(view);
    assert!(hero.top() < nested.top() && nested.bottom() <= hero.bottom());
    assert!(hero.left() < nested.left() && nested.right() <= hero.right());
    press("escape", view);
    assert_eq!(focused(view)["level"], 1);
    assert_eq!(gallery(view), initial);

    press("space right space", view);
    assert_eq!(focused(view)["label"], "Gallery");
    assert_eq!(focused(view)["level"], 2);
    assert_eq!(gallery(view), nested);
    wait(100, view);
    assert!(
        nodes("Status", view)
            .iter()
            .any(|node| node["label"] == "Gallery is now 3 of 3 in Hero.")
    );
}

#[gpui::test]
fn drag_demo_layers_stacks_the_canvas_and_tree_below_416(cx: &mut TestAppContext) {
    let view = mount("behaviors/tree-reorder-layers", cx);
    for width in [416., 415., 320., 500.] {
        view.simulate_resize(gpui::size(gpui::px(width), gpui::px(680.)));
        gpui_ui_sdk::testing::settle(view);
        let canvas = view.debug_bounds("layer-canvas").unwrap();
        let tree = view.debug_bounds("drag-tree").unwrap();
        if width < 416. {
            assert!(canvas.bottom() <= tree.top(), "{canvas:?} {tree:?}");
        } else {
            assert!(canvas.right() <= tree.left(), "{canvas:?} {tree:?}");
        }
        assert!(tree.right() <= gpui::px(width));
        assert!(view.debug_bounds("Footer").unwrap().bottom() <= gpui::px(680.));
    }
}

#[gpui::test]
fn drag_demo_tree_moves_an_entire_section(cx: &mut TestAppContext) {
    let view = mount("behaviors/tree-reorder", cx);
    let row_order = |view: &mut VisualTestContext| {
        let tree = view.update(|window, _| window.debug_a11y_tree_json().unwrap());
        let tree: Value = serde_json::from_str(&tree).unwrap();
        let nodes = tree["nodes"].as_object().unwrap();
        let outline = nodes
            .values()
            .find(|node| node["aria"]["label"] == "Pages" && node["aria"]["role"] == "Tree")
            .expect("mounted tree");
        outline["children"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|id| {
                let child = &nodes[id.as_str().unwrap()];
                (child["aria"]["role"] == "TreeItem")
                    .then(|| child["aria"]["label"].as_str().unwrap().to_owned())
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(
        row_order(view),
        [
            "Guides",
            "Install",
            "Forms",
            "Reference",
            "Hooks",
            "Changelog"
        ]
    );
    press("tab space down space", view);
    assert_eq!(
        row_order(view),
        [
            "Reference",
            "Guides",
            "Install",
            "Forms",
            "Hooks",
            "Changelog"
        ]
    );
}

#[gpui::test]
fn canvas_demo_connects_prompt_to_a_target_using_the_keyboard(cx: &mut TestAppContext) {
    let view = mount("behaviors/connect", cx);
    press("tab c right enter", view);
    wait(110, view);
    assert!(nodes("Alert", view).iter().any(|node| {
        node["label"]
            .as_str()
            .is_some_and(|label| label.starts_with("Connected Prompt to "))
    }));
}

#[gpui::test]
fn canvas_demo_zooms_a_focused_viewport(cx: &mut TestAppContext) {
    let view = mount("behaviors/viewport", cx);
    press("tab =", view);
    assert!(
        nodes("Status", view)
            .iter()
            .any(|node| node["label"] == "Zoom 125%")
    );
    press("0", view);
    assert!(
        nodes("Status", view)
            .iter()
            .any(|node| node["label"] == "Zoom 100%")
    );
}

#[gpui::test]
fn canvas_demos_mount_all_viewports_and_networks(cx: &mut TestAppContext) {
    for path in [
        "",
        "-find",
        "-fit",
        "-org-chart",
        "-pan",
        "-photo",
        "-points",
        "-whiteboard",
    ] {
        let view = mount(&format!("behaviors/viewport{path}"), cx);
        assert!(view.debug_bounds("viewport-frame").is_some(), "{path}");
    }
    for path in ["", "-automation", "-match", "-patch", "-schema"] {
        let view = mount(&format!("behaviors/connect{path}"), cx);
        assert!(view.debug_bounds("connect-frame").is_some(), "{path}");
    }
}

fn focus_carousel_viewport(view: &mut VisualTestContext) {
    press("tab", view);
    // The Previous control is positioned before the viewport in side layouts.
    if focused(view)["label"] == "Previous slide" {
        press("tab", view);
    }
    assert_eq!(focused(view)["label"], "Slides");
}

#[gpui::test]
fn carousel_demo_advances_the_focused_viewport(cx: &mut TestAppContext) {
    let view = mount("carousel/basic", cx);
    view.update(|_, cx| cx.set_reduce_motion(true));
    let visible = |view: &mut VisualTestContext, item| {
        let viewport = view.debug_bounds("carousel-viewport").unwrap();
        let slide = view.debug_bounds(item).unwrap();
        viewport.contains(&slide.center())
    };
    assert!(visible(view, "carousel-item-1"));
    focus_carousel_viewport(view);
    press("right", view);
    assert!(visible(view, "carousel-item-2"));
    press("left", view);
    assert!(visible(view, "carousel-item-1"));
}

#[gpui::test]
fn carousel_controller_pages_to_the_last_slide(cx: &mut TestAppContext) {
    let view = mount("carousel/controller", cx);
    view.update(|_, cx| cx.set_reduce_motion(true));
    click("carousel-last-slide", view);
    let viewport = view.debug_bounds("carousel-viewport").unwrap();
    let last = view.debug_bounds("carousel-item-5").unwrap();
    assert!(viewport.contains(&last.center()));
}

#[gpui::test]
fn carousel_progress_reports_the_page_at_rest(cx: &mut TestAppContext) {
    let view = mount("carousel/progress", cx);
    view.update(|_, cx| cx.set_reduce_motion(true));
    focus_carousel_viewport(view);
    press("right", view);
    assert!(LOGGED.take().iter().any(|line| line == "Rested on slide 2"));
    assert_eq!(nodes("ProgressIndicator", view)[0]["numeric_value"], 25.);
}

#[gpui::test]
fn carousel_thumbnails_follow_gallery_selection_and_drive_it(cx: &mut TestAppContext) {
    let view = mount("carousel/thumbnails", cx);
    view.update(|_, cx| cx.set_reduce_motion(true));
    focus_carousel_viewport(view);
    let is_pressed = |view: &mut VisualTestContext, label: &str| {
        nodes("Button", view)
            .iter()
            .any(|node| node["label"] == label && node["toggled"] == "True")
    };
    assert!(is_pressed(view, "Dunes"));
    press("end", view);
    let strip = view.debug_bounds("carousel-thumbnails-viewport").unwrap();
    let last = view.debug_bounds("carousel-thumbnail-6").unwrap();
    assert!(strip.contains(&last.center()));
    assert!(is_pressed(view, "Harbor"));
    click("carousel-thumbnail-3", view);
    assert!(is_pressed(view, "Glacier"));
    let gallery = view.debug_bounds("carousel-gallery-viewport").unwrap();
    let glacier = view.debug_bounds("carousel-item-Glacier").unwrap();
    assert!(gallery.contains(&glacier.center()));
}

#[gpui::test]
fn carousel_render_keeps_focus_when_next_becomes_a_link(cx: &mut TestAppContext) {
    let view = mount("carousel/render", cx);
    view.update(|_, cx| cx.set_reduce_motion(true));
    focus_carousel_viewport(view);
    press("right right right right tab tab", view);
    assert_eq!(focused(view)["label"], "Next");
    complete_key("enter", view);
    assert_eq!(focused(view)["label"], "See all photos");
    assert!(
        nodes("Link", view)
            .iter()
            .any(|node| node["label"] == "See all photos")
    );
}

#[gpui::test]
fn carousel_demos_mount_all_linked_examples(cx: &mut TestAppContext) {
    for name in [
        "align",
        "autoplay",
        "basic",
        "controlled",
        "controller",
        "default-page",
        "indicators",
        "loop",
        "pages",
        "progress",
        "render",
        "thumbnails",
        "vertical",
    ] {
        let view = mount(&format!("carousel/{name}"), cx);
        assert!(view.debug_bounds("carousel-viewport").is_some(), "{name}");
    }
}

#[gpui::test]
fn kernel_demos_mount_native_recipe_views(cx: &mut TestAppContext) {
    for name in [
        "autosize",
        "confirm-button",
        "confirm-button-details",
        "copy-button",
        "disclosure",
        "filter-list",
        "first-empty-field",
        "icon-picker",
        "input-source",
        "mute-button-controlled",
        "notes-history",
        "notice",
        "search-field",
        "seats",
        "timer-controller",
        "volume",
    ] {
        let view = mount(&format!("core/{name}"), cx);
        assert!(view.debug_bounds("kernel-recipe").is_some(), "{name}");
    }
    for name in ["dispatch", "undo-stack"] {
        let view = mount(&format!("behaviors/{name}"), cx);
        assert!(view.debug_bounds("kernel-recipe").is_some(), "{name}");
    }
}

#[gpui::test]
fn kernel_demos_mount_rating_progression(cx: &mut TestAppContext) {
    for name in [
        "rating-state",
        "rating-star",
        "rating-stars",
        "rating-focus",
        "rating",
        "rating-keys",
    ] {
        let view = mount(&format!("core/{name}"), cx);
        assert!(view.debug_bounds("rating-recipe").is_some(), "{name}");
    }
}

#[gpui::test]
fn number_demos_show_native_locale_and_log_scale_results(cx: &mut TestAppContext) {
    let parsed = mount("behaviors/number-parse", cx);
    assert!(
        nodes("Status", parsed)
            .iter()
            .any(|node| node["label"] == "Parsed: 1234.5")
    );
    let scale = mount("behaviors/number-scale", cx);
    assert!(
        nodes("Status", scale)
            .iter()
            .any(|node| node["label"] == "45° · 73% along")
    );
}

#[gpui::test]
fn number_step_demo_snaps_drafts_on_enter_and_blur(cx: &mut TestAppContext) {
    let view = mount("behaviors/number-steps", cx);
    press("tab", view);
    assert_eq!(focused(view)["value"], "2.5");
    press("ctrl-a 3 . 2 enter", view);
    assert_eq!(focused(view)["value"], "3");
    let role = focused(view)["role"].as_str().unwrap().to_owned();
    press("ctrl-a 4 . 8", view);
    view.update(|window, cx| window.blur(cx));
    view.run_until_parked();
    assert_eq!(nodes(&role, view)[0]["value"], "5");
}

#[gpui::test]
fn number_and_color_demos_mount_all_native_utility_views(cx: &mut TestAppContext) {
    for name in ["format", "parse", "scale", "scrub", "steps"] {
        let view = mount(&format!("behaviors/number-{name}"), cx);
        assert!(view.debug_bounds("number-example").is_some(), "{name}");
    }
    for name in ["contrast", "formats", "mix"] {
        let view = mount(&format!("behaviors/color-{name}"), cx);
        assert!(view.debug_bounds("color-demo").is_some(), "{name}");
        assert!(!nodes("Status", view).is_empty(), "{name}");
    }
}

#[gpui::test]
fn image_utility_demo_renders_the_encoded_crop(cx: &mut TestAppContext) {
    let view = mount("behaviors/image-crop", cx);
    view.simulate_resize(gpui::size(gpui::px(326.), gpui::px(540.)));
    view.run_until_parked();
    press("tab tab enter", view);
    click("crop-utility-action", view);
    let result = view
        .debug_bounds("crop-utility-output")
        .expect("cropped output");
    assert_eq!(f32::from(result.size.height), 96.);
    assert!(f32::from(result.bottom()) <= 540.);
    assert!(f32::from(result.right()) <= 326.);
    assert!(nodes("Status", view).iter().any(|node| {
        node["label"]
            .as_str()
            .is_some_and(|label| label.contains("image/png") && label.contains("96 × 96"))
    }));
}

#[gpui::test]
fn mobile_demos_mount_native_surfaces(cx: &mut TestAppContext) {
    for name in ["viewport-bind", "viewport-avoid-keyboard", "pointer-kind"] {
        let view = mount(&format!("behaviors/{name}"), cx);
        assert!(view.debug_bounds("mobile-example").is_some(), "{name}");
    }
}

#[gpui::test]
fn stick_output_holds_earlier_lines_then_resumes_through_completion(cx: &mut TestAppContext) {
    fn advance(view: &mut VisualTestContext, ms: u64) {
        wait(ms, view);
        view.update(|window, cx| window.simulate_next_frame(cx));
        view.run_until_parked();
    }

    fn visible(view: &mut VisualTestContext, row: &'static str) -> bool {
        let viewport = view.debug_bounds("stick-output").unwrap();
        view.debug_bounds(row)
            .is_some_and(|row| row.top() >= viewport.top() && row.bottom() <= viewport.bottom())
    }

    fn can_jump(view: &mut VisualTestContext) -> bool {
        nodes("Button", view)
            .iter()
            .any(|node| node["label"] == "Jump to latest")
    }

    let view = mount("behaviors/stick-to-bottom", cx);
    assert!(!visible(view, "stick-output-line-0"));
    advance(view, 250);
    assert!(visible(view, "stick-output-line-0"));
    assert!(view.debug_bounds("stick-output-line-1").is_none());
    for _ in 1..12 {
        advance(view, 250);
    }
    assert_eq!(
        view.debug_bounds("stick-output").unwrap().size.width,
        gpui::px(320.)
    );
    assert!(visible(view, "stick-output-line-11"));
    assert!(!visible(view, "stick-output-line-0"));
    assert!(!can_jump(view));

    press("tab pageup", view);
    assert_eq!(focused(view)["label"], "Build output");
    assert!(visible(view, "stick-output-line-0"));
    let held = view.debug_bounds("stick-output-line-0").unwrap();
    assert!(can_jump(view));
    for _ in 0..4 {
        advance(view, 250);
    }
    assert_eq!(view.debug_bounds("stick-output-line-0"), Some(held));
    assert!(!visible(view, "stick-output-line-15"));
    assert!(can_jump(view));

    press("tab", view);
    assert_eq!(focused(view)["label"], "Jump to latest");
    complete_key("enter", view);
    assert_eq!(focused(view)["label"], "Build output");
    advance(view, 200);
    assert!(visible(view, "stick-output-line-15"));
    assert!(!visible(view, "stick-output-line-0"));
    assert!(!can_jump(view));

    advance(view, 250);
    assert!(visible(view, "stick-output-line-16"));
    for _ in 0..80 {
        if visible(view, "stick-output-line-80") {
            break;
        }
        advance(view, 250);
    }
    assert!(visible(view, "stick-output-line-80"));
    advance(view, 500);
    assert!(visible(view, "stick-output-line-80"));
    assert!(view.debug_bounds("stick-output-line-81").is_none());
    assert!(!can_jump(view));
}

#[gpui::test]
fn collection_demos_mount_secondary_wheels_streams_and_trees(cx: &mut TestAppContext) {
    for name in ["alarm", "birthday", "pages", "timer"] {
        let view = mount(&format!("behaviors/scroll-picker-{name}"), cx);
        assert!(view.debug_bounds("scroll-wheel-demo").is_some(), "{name}");
    }
    for name in ["assistant", "build", "chat", "comments"] {
        let view = mount(&format!("behaviors/stick-{name}"), cx);
        assert!(view.debug_bounds("stick-stream").is_some(), "{name}");
    }
    for name in [
        "check-access",
        "check-backup",
        "check-filters",
        "check-strategies",
        "expand",
        "explorer",
        "flat",
        "nav",
        "outline",
        "paths",
        "replies",
    ] {
        let view = mount(&format!("behaviors/tree-{name}"), cx);
        assert!(view.debug_bounds("tree-behavior-demo").is_some(), "{name}");
        let role = match name {
            "nav" | "flat" => "Link",
            "check-access" | "check-filters" | "check-strategies" => "CheckBox",
            "replies" => "Article",
            "expand" => "Button",
            "outline" | "paths" => "Label",
            _ => "TreeItem",
        };
        assert!(!nodes(role, view).is_empty(), "{name}");
    }
}

#[gpui::test]
fn stick_chat_preserves_the_reader_and_redraws_when_following(cx: &mut TestAppContext) {
    let view = mount("behaviors/stick-chat", cx);
    let visible = |view: &mut VisualTestContext, row: &'static str| {
        let log = view.debug_bounds("stick-log").unwrap();
        let item = view
            .debug_bounds(row)
            .unwrap_or_else(|| panic!("missing {row}"));
        log.contains(&item.center())
    };
    assert!(visible(view, "thread-Message 1"));
    assert!(!visible(view, "thread-Message 12"));
    press("tab", view);
    assert_eq!(focused(view)["label"], "Send");
    complete_key("enter", view);
    assert!(visible(view, "thread-Message 1"));
    assert!(!visible(view, "thread-Message 13"));
    press("tab", view);
    assert_eq!(focused(view)["label"], "Load Older");
    let top = view.debug_bounds("thread-Message 1").unwrap().top();
    for _ in 0..2 {
        complete_key("enter", view);
        assert_eq!(view.debug_bounds("thread-Message 1").unwrap().top(), top);
    }
    press("tab tab home", view);
    assert!(visible(view, "thread-Older 10"));
    press("end", view);
    assert!(visible(view, "thread-Message 13"));
    press("shift-tab shift-tab shift-tab", view);
    assert_eq!(focused(view)["label"], "Send");
    complete_key("enter", view);
    assert!(visible(view, "thread-Message 14"));
}

#[gpui::test]
fn collection_demo_page_wheel_moves_sideways(cx: &mut TestAppContext) {
    let view = mount("behaviors/scroll-picker-pages", cx);
    press("tab right", view);
    assert!(
        nodes("Status", view)
            .iter()
            .any(|node| node["label"] == "Page 2")
    );
}

fn assert_wheel_summary(view: &mut VisualTestContext, expected: &str) {
    gpui_ui_sdk::testing::settle(view);
    let output = nodes("Status", view);
    assert!(
        output.iter().any(|node| node["label"] == expected),
        "expected wheel summary {expected:?}, found {output:?}",
    );
}

#[gpui::test]
fn collection_demo_alarm_names_the_time_and_keeps_repeat_days(cx: &mut TestAppContext) {
    let view = mount("behaviors/scroll-picker-alarm", cx);
    assert_wheel_summary(view, "7:30 AM");
    for label in ["Hour", "Minute", "AM or PM"] {
        assert!(
            nodes("ListBox", view)
                .iter()
                .any(|node| node["label"] == label)
        );
    }
    for label in ["Time", "Repeat"] {
        assert!(
            nodes("Group", view)
                .iter()
                .any(|node| node["label"] == label)
        );
    }
    press("tab tab tab tab end left", view);
    assert_eq!(focused(view)["label"], "Saturday");
    press("enter", view);
    assert!(
        nodes("Button", view)
            .iter()
            .any(|node| node["label"] == "Saturday" && node["toggled"] == "True")
    );
}

#[gpui::test]
fn collection_demo_birthday_clamps_february_and_restores_the_requested_day(
    cx: &mut TestAppContext,
) {
    let view = mount("behaviors/scroll-picker-birthday", cx);
    assert_wheel_summary(view, "March 31, 1992");
    for (keys, expected) in [
        ("tab up", "February 29, 1992"),
        ("tab down", "February 29, 1992"),
        ("shift-tab down", "March 31, 1992"),
        ("up", "February 29, 1992"),
        ("tab up", "February 28, 1992"),
        ("shift-tab down", "March 28, 1992"),
    ] {
        press(keys, view);
        assert_wheel_summary(view, expected);
    }
}

#[gpui::test]
fn collection_demo_timer_expires_typeahead_before_accepting_a_fresh_digit(cx: &mut TestAppContext) {
    let view = mount("behaviors/scroll-picker-timer", cx);
    assert_wheel_summary(view, "18 min");
    assert!(
        nodes("Button", view)
            .iter()
            .any(|node| node["label"] == "Rice" && node["toggled"] == "True")
    );
    press("tab home", view);
    assert_wheel_summary(view, "1 min");
    press("2", view);
    assert_wheel_summary(view, "2 min");
    wait(1000, view);
    press("3", view);
    assert_wheel_summary(view, "3 min");
    press("1", view);
    assert_wheel_summary(view, "31 min");
}

#[gpui::test]
fn invoice_find_marks_only_the_current_match_outside_the_initial_view(cx: &mut TestAppContext) {
    let view = mount("behaviors/virtualizer-find", cx);
    let matches = |view: &mut VisualTestContext| {
        nodes("ListItem", view)
            .into_iter()
            .filter(|row| row["description"] == "Current match")
            .map(|row| row["label"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    let initial = nodes("ListItem", view);
    assert!(initial.iter().any(|row| row["label"] == "INV-00001 Acme"));
    assert!(initial.iter().all(|row| row["label"] != "INV-09000 Tyrell"));
    assert!(matches(view).is_empty());
    press("tab ctrl-f", view);
    gpui_ui_sdk::testing::settle(view);
    view.simulate_input("INV-09000");
    gpui_ui_sdk::testing::settle(view);
    assert_eq!(matches(view), ["INV-09000 Tyrell"]);
    press("escape", view);
    assert!(matches(view).is_empty());
}

#[gpui::test]
fn collection_demos_mount_virtual_contacts_logs_and_filmstrip(cx: &mut TestAppContext) {
    for (name, row_role) in [
        ("contacts", "ListBoxOption"),
        ("logs", "ListItem"),
        ("frames", "ListBoxOption"),
    ] {
        let view = mount(&format!("behaviors/virtualizer-{name}"), cx);
        let viewport = view
            .debug_bounds("virtual-workbench")
            .expect("list viewport");
        assert!(viewport.size.width >= gpui::px(300.), "{name} {viewport:?}");
        assert!(!nodes(row_role, view).is_empty(), "{name}");
    }
}

#[gpui::test]
fn tree_find_demo_reveals_a_previously_collapsed_moon(cx: &mut TestAppContext) {
    let view = mount("tree/find-in-page", cx);
    assert!(
        !nodes("TreeItem", view)
            .iter()
            .any(|item| item["label"] == "Phobos")
    );
    press("tab ctrl-f", view);
    view.update(|window, cx| {
        window.simulate_next_frame(cx);
    });
    view.run_until_parked();
    view.simulate_input("Phobos");
    press("enter", view);
    assert!(
        nodes("TreeItem", view)
            .iter()
            .any(|item| item["label"] == "Phobos")
    );
}

#[gpui::test]
fn tree_rtl_demo_mirrors_branch_navigation(cx: &mut TestAppContext) {
    let view = mount("tree/rtl", cx);
    press("tab", view);
    assert_eq!(focused(view)["label"], "المستندات");
    press("right", view);
    assert!(
        !nodes("TreeItem", view)
            .iter()
            .any(|item| item["label"] == "التقارير")
    );
    press("left left", view);
    assert_eq!(focused(view)["label"], "التقارير");
}

#[gpui::test]
fn carousel_rtl_demo_advances_to_the_left(cx: &mut TestAppContext) {
    let view = mount("carousel/rtl", cx);
    view.update(|_, cx| cx.set_reduce_motion(true));
    press("tab left", view);
    let after_left = LOGGED.take();
    assert!(
        after_left.iter().any(|line| line == "Slide 2"),
        "{after_left:?}"
    );
    press("right", view);
    let after_right = LOGGED.take();
    assert!(
        after_right.iter().any(|line| line == "Slide 1"),
        "{after_right:?}"
    );
}

#[gpui::test]
fn combobox_multiple_removes_the_last_chip_and_keeps_choosing(cx: &mut TestAppContext) {
    let view = mount("combobox/multiple", cx);
    assert!(has_remove("Next.js", view));
    assert!(has_remove("Astro", view));
    press("tab backspace", view);
    assert!(!has_remove("Astro", view));
    click("search-trigger", view);
    assert!(is_open(view));
    view.simulate_input("qw");
    view.run_until_parked();
    press("down enter", view);
    assert!(has_remove("Qwik City", view));
    assert_eq!(focused(view)["value"], "");
    assert!(is_open(view));
}

fn has_remove(label: &str, view: &mut VisualTestContext) -> bool {
    nodes("Button", view)
        .iter()
        .any(|node| node["label"] == format!("Remove {label}"))
}

#[gpui::test]
fn combobox_max_selected_hints_only_on_unselected_items_until_removal(cx: &mut TestAppContext) {
    let view = mount("combobox/max-selected", cx);
    assert!(has_remove("Bug", view));
    assert!(has_remove("Design", view));
    press("tab", view);
    view.simulate_input("feat");
    view.run_until_parked();
    press("down enter", view);
    assert!(has_remove("Feature", view));
    assert!(view.debug_bounds("limit-Testing").is_some());
    assert!(view.debug_bounds("limit-Design").is_none());
    assert!(view.debug_bounds("limit-Feature").is_none());
    press("backspace", view);
    assert!(!has_remove("Feature", view));
    assert!(view.debug_bounds("limit-Testing").is_none());
}

#[gpui::test]
fn combobox_select_all_toggles_only_the_matching_timezones(cx: &mut TestAppContext) {
    let view = mount("combobox/select-all", cx);
    assert!(has_remove("Paris", view));
    press("tab", view);
    view.simulate_input("tok");
    view.run_until_parked();
    click("select-matching", view);
    assert!(has_remove("Paris", view));
    assert!(has_remove("Tokyo", view));
    assert!(!has_remove("Sydney", view));
    press("ctrl-a", view);
    view.simulate_input("ber");
    view.run_until_parked();
    click("select-Europe", view);
    assert!(has_remove("Berlin", view));
    assert!(!has_remove("London", view));
    assert!(has_remove("Tokyo", view));
}

#[gpui::test]
fn combobox_create_waits_for_validation_and_retains_the_new_label(cx: &mut TestAppContext) {
    let view = mount("combobox/create", cx);
    assert!(has_remove("Bug", view));
    press("tab", view);
    view.simulate_input("1234567890123456789🍎");
    view.run_until_parked();
    press("down enter", view);
    wait(790, view);
    assert!(view.debug_bounds("create-pending").is_some());
    wait(20, view);
    assert!(view.debug_bounds("create-error").is_some());
    assert!(view.debug_bounds("create-pending").is_none());
    press("ctrl-a", view);
    view.simulate_input("🍎");
    view.run_until_parked();
    assert!(view.debug_bounds("create-error").is_none());
    assert_eq!(nodes("ListBoxOption", view).len(), 1);
    press("down enter", view);
    assert!(view.debug_bounds("create-pending").is_some());
    wait(810, view);
    assert!(has_remove("🍎", view));
    assert!(is_open(view));
    assert_eq!(focused(view)["value"], "");
    press("backspace", view);
    assert!(!has_remove("🍎", view));
    view.simulate_input("🍎");
    view.run_until_parked();
    assert_eq!(labels(view), ["🍎"]);
    press("down enter", view);
    assert!(has_remove("🍎", view));
    assert!(view.debug_bounds("create-pending").is_none());
}

#[gpui::test]
fn combobox_people_search_uses_names_and_handles_but_not_roles(cx: &mut TestAppContext) {
    for (name, field) in [("custom-items", "Owner"), ("custom-rendering", "Assignee")] {
        let view = mount(&format!("combobox/{name}"), cx);
        click("search-trigger", view);
        assert_eq!(focused(view)["label"], field);
        assert_eq!(
            labels(view),
            [
                "Hollis Grant",
                "Inès Moreau",
                "Kofi Mensah",
                "Tomasz Wójcik",
                "Wren Takahashi"
            ]
        );
        assert_eq!(nodes("Status", view).len(), 1);
        view.simulate_input("admin");
        view.run_until_parked();
        assert!(labels(view).is_empty());
        // The result list adds one empty status beside the window announcer.
        assert_eq!(nodes("Status", view).len(), 2);
        press("ctrl-a", view);
        view.simulate_input("ines");
        view.run_until_parked();
        assert_eq!(labels(view), ["Inès Moreau"]);
        assert_eq!(nodes("Status", view).len(), 1);
        press("down", view);
        assert_eq!(
            view.debug_bounds("people-enter").is_some(),
            name == "custom-rendering"
        );
        press("enter", view);
        assert_eq!(focused(view)["value"], "Inès Moreau");
        click("search-trigger", view);
        assert!(view.debug_bounds("people-enter").is_none());
    }
}

#[gpui::test]
fn combobox_grouped_timezones_filter_cities_and_accept_the_accented_label(cx: &mut TestAppContext) {
    let view = mount("combobox/groups", cx);
    click("search-trigger", view);
    assert_eq!(labels(view).len(), 13);
    assert_eq!(nodes("Heading", view).len(), 3);
    assert_eq!(nodes("Splitter", view).len(), 2);
    view.simulate_input("sao");
    view.run_until_parked();
    assert_eq!(labels(view), ["São Paulo"]);
    assert!(nodes("Splitter", view).is_empty());
    press("down enter", view);
    assert_eq!(focused(view)["value"], "São Paulo");
}

#[gpui::test]
fn combobox_virtualized_search_reveals_the_highlight_and_filters_the_whole_catalog(
    cx: &mut TestAppContext,
) {
    let view = mount("combobox/virtualized", cx);
    view.simulate_resize(gpui::size(gpui::px(326.), gpui::px(320.)));
    view.run_until_parked();
    click("search-trigger", view);
    let start = labels(view);
    assert!(start.contains(&"Item 1".to_string()));
    assert!(start.len() < 20);
    press("down pagedown pagedown", view);
    let page = labels(view);
    assert!(!page.is_empty() && page.len() < 20);
    assert_ne!(start, page);
    for row in nodes("ListBoxOption", view) {
        assert_eq!(row["size_of_set"], 10_000);
        let position = row["position_in_set"].as_u64().unwrap();
        assert_eq!(row["label"], format!("Item {position}"));
    }
    let panel = view.debug_bounds("virtual-options").unwrap();
    let current = view.debug_bounds("virtual-current").unwrap();
    assert!(
        current.top() >= panel.top() && current.bottom() <= panel.bottom(),
        "{current:?} in {panel:?}"
    );
    view.simulate_input("10000");
    view.run_until_parked();
    assert_eq!(labels(view), ["Item 10000"]);
    let filtered = nodes("ListBoxOption", view);
    assert_eq!(filtered[0]["size_of_set"], 1);
    assert_eq!(filtered[0]["position_in_set"], 1);
    assert!(view.debug_bounds("virtual-options").unwrap().size.height < gpui::px(64.));
    press("down enter", view);
    assert_eq!(focused(view)["value"], "Item 10000");
}

#[gpui::test]
fn combobox_reviewer_submits_the_object_id_and_displays_its_name(cx: &mut TestAppContext) {
    let view = mount("combobox/object-values", cx);
    click("search-trigger", view);
    view.simulate_input("grace");
    view.run_until_parked();
    press("down enter", view);
    assert_eq!(focused(view)["value"], "Grace Hopper");
    assert_eq!(LOGGED.take(), ["Selected Grace Hopper (grace)"]);
    press("tab enter", view);
    let output = LOGGED.take();
    assert_eq!(output.len(), 1, "{output:?}");
    assert!(
        output[0].contains("reviewer")
            && output[0].contains("grace")
            && !output[0].contains("Grace Hopper"),
        "{output:?}"
    );
}

#[gpui::test]
fn combobox_framework_trigger_lists_the_frameworks_and_accepts_search(cx: &mut TestAppContext) {
    let view = mount("combobox/demo", cx);
    click("search-trigger", view);
    assert_eq!(
        labels(view),
        [
            "Astro",
            "Next.js",
            "Nuxt",
            "Qwik City",
            "Remix",
            "SolidStart",
            "SvelteKit"
        ]
    );
    view.simulate_input("qw");
    view.run_until_parked();
    assert_eq!(labels(view), ["Qwik City"]);
    press("down enter", view);
    assert_eq!(focused(view)["value"], "Qwik City");
}

#[gpui::test]
fn combobox_clear_controls_the_value_and_returns_to_the_input(cx: &mut TestAppContext) {
    let view = mount("combobox/clear", cx);
    press("tab", view);
    assert_eq!(focused(view)["value"], "SvelteKit");
    click("clear-framework", view);
    assert_eq!(LOGGED.take(), ["Cleared (clear-press)"]);
    assert_eq!(focused(view)["value"], "");
    assert!(view.debug_bounds("clear-framework").is_none());
    view.simulate_input("nu");
    view.run_until_parked();
    assert!(view.debug_bounds("clear-framework").is_some());
    press("down enter", view);
    assert_eq!(focused(view)["value"], "Nuxt");
    assert_eq!(LOGGED.take(), ["Nuxt (item-press)"]);
    press("down", view);
    assert!(is_open(view));
    let width = view.debug_bounds("clear-field").unwrap().size.width;
    assert_eq!(
        view.debug_bounds("clear-results").unwrap().size.width,
        width
    );
    let at = view.debug_bounds("clear-framework").unwrap().center();
    view.simulate_mouse_down(at, gpui::MouseButton::Left, Modifiers::none());
    view.run_until_parked();
    assert_eq!(focused(view)["label"], "Framework");
    view.simulate_mouse_up(at, gpui::MouseButton::Left, Modifiers::none());
    view.run_until_parked();
    assert!(is_open(view));
    assert_eq!(focused(view)["value"], "");
    assert_eq!(labels(view).len(), 7);
    assert_eq!(
        view.debug_bounds("clear-results").unwrap().size.width,
        width
    );
}

#[gpui::test]
fn combobox_touch_clear_accepts_the_tap_once_without_losing_the_editor(cx: &mut TestAppContext) {
    let view = mount("combobox/clear", cx);
    press("tab down", view);
    let at = view.debug_bounds("clear-framework").unwrap().center();
    for phase in [gpui::TouchPhase::Started, gpui::TouchPhase::Ended] {
        view.simulate_event(gpui::TouchEvent {
            id: gpui::TouchId(1),
            position: at,
            phase,
            ..Default::default()
        });
    }
    view.run_until_parked();
    assert_eq!(LOGGED.take(), ["Cleared (clear-press)"]);
    assert!(is_open(view));
    assert_eq!(focused(view)["value"], "");
    assert!(view.debug_bounds("clear-framework").is_none());
}

#[gpui::test]
fn combobox_popup_resets_search_and_returns_to_country_trigger(cx: &mut TestAppContext) {
    let view = mount("combobox/popup", cx);
    press("tab enter", view);
    assert_eq!(focused(view)["label"], "Search countries");
    assert_eq!(focused(view)["value"], "");
    view.simulate_input("sw");
    view.run_until_parked();
    assert_eq!(labels(view), ["Sweden", "Switzerland"]);
    press("down enter", view);
    assert_eq!(focused(view)["label"], "Country");
    press("enter", view);
    assert_eq!(focused(view)["value"], "");
    assert_eq!(labels(view).len(), 17);
    press("escape", view);
    assert_eq!(focused(view)["label"], "Country");
}

#[gpui::test]
fn combobox_sheet_moves_focus_between_the_trigger_and_editor(cx: &mut TestAppContext) {
    let view = mount("combobox/presentation", cx);
    press("tab enter", view);
    assert_eq!(focused(view)["label"], "Framework");
    view.simulate_input("astro");
    view.run_until_parked();
    assert_eq!(labels(view), ["Astro"]);
    press("down enter", view);
    assert!(!is_open(view));
    assert_eq!(focused(view)["label"], "Show frameworks");
}

#[gpui::test]
fn combobox_positioning_can_change_sides_and_anchor_to_the_card(cx: &mut TestAppContext) {
    let view = mount("combobox/positioning", cx);
    press("tab enter home enter tab enter end enter tab", view);
    assert_eq!(focused(view)["label"], "Anchor to the box");
    complete_key("space", view);
    press("tab down", view);
    assert_eq!(focused(view)["label"], "Framework");
    assert_eq!(labels(view).len(), 7);
    // The full list flips below the card. One match fits on the requested side.
    view.simulate_input("as");
    view.run_until_parked();
    assert_eq!(labels(view), ["Astro"]);
    let card = view.debug_bounds("framework-card").unwrap();
    let panel = view.debug_bounds("framework-popup").unwrap();
    assert!(
        (card.top() - panel.bottom() - gpui::px(10.)).abs() < gpui::px(1.),
        "{panel:?} {card:?}"
    );
    assert!(
        (card.right() - panel.right()).abs() < gpui::px(1.),
        "{panel:?} {card:?}"
    );
}

#[gpui::test]
fn combobox_animation_logs_after_enter_and_exit(cx: &mut TestAppContext) {
    let view = mount("combobox/animation", cx);
    press("tab down", view);
    wait(100, view);
    assert!(LOGGED.take().is_empty());
    wait(60, view);
    assert_eq!(LOGGED.take(), ["Finished opening"]);
    press("escape", view);
    wait(100, view);
    assert!(LOGGED.take().is_empty());
    wait(60, view);
    assert_eq!(LOGGED.take(), ["Finished closing"]);
}

#[gpui::test]
fn combobox_custom_value_accepts_an_unlisted_title_and_a_listed_replacement(
    cx: &mut TestAppContext,
) {
    let view = mount("combobox/custom-value", cx);
    press("tab", view);
    assert_eq!(nodes("Status", view).len(), 1);
    view.simulate_input("Cartographer");
    view.run_until_parked();
    assert!(labels(view).is_empty());
    // The result list adds one empty status beside the window announcer.
    assert_eq!(nodes("Status", view).len(), 2);
    press("enter", view);
    assert_eq!(focused(view)["value"], "Cartographer");
    assert!(!is_open(view));
    assert_eq!(LOGGED.take(), ["“Cartographer” (input-change)"]);
    press("ctrl-a", view);
    view.simulate_input("design");
    view.run_until_parked();
    assert_eq!(labels(view), ["Designer"]);
    assert_eq!(nodes("Status", view).len(), 1);
    press("down enter", view);
    assert_eq!(focused(view)["value"], "Designer");
    assert!(
        LOGGED
            .take()
            .contains(&"“Designer” (item-press)".to_owned())
    );
}

#[gpui::test]
fn combobox_country_recent_switches_between_recent_and_keyword_results(cx: &mut TestAppContext) {
    let view = mount("combobox/recent", cx);
    press("tab down", view);
    assert_eq!(labels(view), ["France", "Japan", "Sweden"]);
    view.simulate_input("suisse");
    view.run_until_parked();
    assert_eq!(labels(view), ["Switzerland"]);
    wait(500, view);
    wait(100, view);
    assert_eq!(nodes("Status", view)[0]["label"], "1 countries match");
    press("ctrl-a backspace", view);
    assert_eq!(labels(view), ["France", "Japan", "Sweden"]);
}

#[gpui::test]
fn combobox_country_search_keeps_aliases_separate_from_plain_labels(cx: &mut TestAppContext) {
    let highlight = mount("combobox/highlight", cx);
    press("tab down", highlight);
    assert_eq!(labels(highlight).len(), 17);
    highlight.simulate_input("belgique");
    highlight.run_until_parked();
    assert_eq!(labels(highlight), ["Belgium"]);
    press("down enter", highlight);
    assert_eq!(focused(highlight)["value"], "Belgium");

    let auto = mount("combobox/auto-highlight", cx);
    press("tab", auto);
    auto.simulate_input("sw");
    auto.run_until_parked();
    assert_eq!(labels(auto), ["Sweden", "Switzerland"]);
    press("enter", auto);
    assert_eq!(focused(auto)["value"], "Sweden");
    press("ctrl-a", auto);
    auto.simulate_input("belgique");
    auto.run_until_parked();
    assert!(labels(auto).is_empty());
}

#[gpui::test]
fn combobox_country_modes_apply_to_the_same_editor(cx: &mut TestAppContext) {
    let view = mount("combobox/filter", cx);
    press("tab tab", view);
    view.simulate_input("deutschland");
    view.run_until_parked();
    assert_eq!(labels(view), ["Germany"]);
    // Escape restores the empty selection label before changing modes.
    press("escape shift-tab enter down enter tab", view);
    assert_eq!(focused(view)["value"], "");
    view.simulate_input("an");
    view.run_until_parked();
    assert!(is_open(view));
    assert!(labels(view).is_empty());
    press("escape shift-tab enter end enter tab", view);
    view.simulate_input("swd");
    view.run_until_parked();
    // The final d in Switzerland also matches the label subsequence.
    assert_eq!(labels(view), ["Sweden", "Switzerland"]);
    press("ctrl-a", view);
    view.simulate_input("deutschland");
    view.run_until_parked();
    assert!(labels(view).is_empty());
}

#[gpui::test]
fn combobox_country_controlled_search_logs_and_accepts_the_chosen_country(cx: &mut TestAppContext) {
    let view = mount("combobox/controlled", cx);
    press("tab tab tab", view);
    assert_eq!(focused(view)["value"], "France");
    press("ctrl-a", view);
    view.simulate_input("sw");
    view.run_until_parked();
    assert_eq!(labels(view), ["Sweden", "Switzerland"]);
    press("down enter", view);
    assert_eq!(focused(view)["value"], "Sweden");
    assert!(!is_open(view));
    let log = LOGGED.take();
    for prefix in ["query: “sw”", "open: true", "value: se", "open: false"] {
        assert!(log.iter().any(|line| line.starts_with(prefix)), "{log:?}");
    }
    view.update(|window, _| window.refresh());
    view.run_until_parked();
    assert_eq!(focused(view)["value"], "Sweden");
}

#[gpui::test]
fn combobox_country_controller_opens_a_search_and_toggles_from_the_field(cx: &mut TestAppContext) {
    let view = mount("combobox/controller", cx);
    press("tab tab", view);
    complete_key("space", view);
    assert_eq!(focused(view)["value"], "sw");
    assert_eq!(labels(view), ["Sweden", "Switzerland"]);
    press("down enter", view);
    assert_eq!(focused(view)["value"], "Sweden");
    click("search-trigger", view);
    assert!(is_open(view));
    assert!(
        nodes("Button", view)
            .iter()
            .any(|button| button["label"] == "Show countries")
    );
}

#[gpui::test]
fn combobox_country_overflow_exposes_hidden_names_and_updates_the_summary(cx: &mut TestAppContext) {
    let view = mount("combobox/chips-overflow", cx);
    // Drive only requested frames. Forcing a redraw would hide a missing
    // invalidation after the chip widths become known.
    for _ in 0..8 {
        if view.update(|window, cx| window.simulate_next_frame(cx)) == 0 {
            break;
        }
        view.run_until_parked();
    }
    let before = nodes("Label", view);
    assert!(
        before
            .iter()
            .any(|label| label["label"] == "France, Japan, and 3 more"),
        "{before:?}"
    );
    assert!(
        before.iter().any(|label| label["description"]
            .as_str()
            .is_some_and(|text| text.contains("Switzerland"))),
        "{before:?}"
    );
    let hidden_names = |labels: &[Value]| {
        labels
            .iter()
            .find_map(|label| label["description"].as_str().map(str::to_owned))
    };
    press("tab", view);
    assert_eq!(hidden_names(&before), hidden_names(&nodes("Label", view)));
    press("backspace", view);
    let after = nodes("Label", view);
    assert!(
        after
            .iter()
            .any(|label| label["label"] == "France, Japan, and 2 more"),
        "{after:?}"
    );
}

#[gpui::test]
fn combobox_shipping_requires_a_country_and_submits_each_interest(cx: &mut TestAppContext) {
    let view = mount("combobox/form", cx);
    assert!(has_remove("Design", view));
    press("tab tab tab enter", view);
    assert!(LOGGED.take().is_empty());
    assert_eq!(focused(view)["label"], "Country", "{}", focused(view));
    view.simulate_input("ja");
    view.run_until_parked();
    assert_eq!(labels(view), ["Japan"]);
    press("down enter tab", view);
    assert_eq!(focused(view)["label"], "Interests", "{}", focused(view));
    view.simulate_input("re");
    view.run_until_parked();
    press("down enter escape tab enter", view);
    assert_eq!(
        LOGGED.take(),
        ["Submitted country=jp&interests=Design&interests=Research"]
    );
    press("tab enter", view);
    assert!(has_remove("Design", view));
    assert!(!has_remove("Research", view));
    assert!(LOGGED.take().is_empty());
    press("shift-tab shift-tab", view);
    assert_eq!(focused(view)["label"], "Interests");
    assert_eq!(focused(view)["value"], "");
    press("tab enter", view);
    assert_eq!(focused(view)["label"], "Country");
    assert!(LOGGED.take().is_empty());
}

#[gpui::test]
fn combobox_shipping_skips_disabled_fields_and_countries(cx: &mut TestAppContext) {
    let view = mount("combobox/disabled", cx);
    press("tab", view);
    assert_eq!(focused(view)["label"], "Shipping from", "{}", focused(view));
    view.simulate_input("ja");
    view.run_until_parked();
    assert_eq!(focused(view)["value"], "France");
    assert!(!is_open(view));
    press("tab down", view);
    assert_eq!(focused(view)["label"], "Shipping to");
    assert!(labels(view).contains(&"Denmark".to_owned()));
    press("down down down down down down down enter", view);
    assert_eq!(focused(view)["value"], "Finland");
}

#[gpui::test]
fn combobox_arabic_city_trigger_opens_and_filters_by_local_name(cx: &mut TestAppContext) {
    let view = mount("combobox/rtl", cx);
    click("search-trigger", view);
    assert_eq!(focused(view)["label"], "المدينة");
    assert_eq!(labels(view).len(), 6);
    view.simulate_input("دب");
    view.run_until_parked();
    assert_eq!(labels(view), ["دبي"]);
    press("down enter", view);
    assert_eq!(focused(view)["value"], "دبي");
}

#[gpui::test]
fn combobox_status_icons_leave_search_and_selection_labels_intact(cx: &mut TestAppContext) {
    let view = mount("combobox/icons", cx);
    press("tab down", view);
    let mut names = labels(view);
    names.sort();
    assert_eq!(names, ["Backlog", "Canceled", "Done", "In progress"]);
    press("down down enter", view);
    assert_eq!(focused(view)["value"], "Done");
    assert!(!is_open(view));
    press("down", view);
    assert!(
        nodes("ListBoxOption", view)
            .iter()
            .any(|row| row["label"] == "Done" && row["selected"] == true)
    );
    press("escape", view);
    assert_eq!(focused(view)["value"], "Done");

    let fresh = mount("combobox/icons", cx);
    click("search-trigger", fresh);
    assert!(is_open(fresh));
    fresh.simulate_input("prog");
    fresh.run_until_parked();
    assert_eq!(labels(fresh), ["In progress"]);
}

#[gpui::test]
fn autocomplete_popup_follows_the_field_at_both_demo_widths(cx: &mut TestAppContext) {
    for (width, expected) in [(326., 310.), (662., 320.)] {
        let view = mount("autocomplete/inline", cx);
        view.simulate_resize(gpui::size(gpui::px(width), gpui::px(320.)));
        view.run_until_parked();
        press("tab", view);
        view.simulate_input("bl");
        view.run_until_parked();
        let field = view.debug_bounds("autocomplete-field").unwrap();
        let popup = view.debug_bounds("autocomplete-popup").unwrap();
        assert_eq!(field.size.width, gpui::px(expected));
        assert_eq!(popup.size.width, field.size.width);
        assert_eq!(popup.left(), field.left());
        assert_eq!(focused(view)["value"], "blackberry");
    }
}

#[gpui::test]
fn autocomplete_grouped_and_data_sources_filter_the_same_rows(cx: &mut TestAppContext) {
    for name in ["autocomplete/groups", "autocomplete/data"] {
        let view = mount(name, cx);
        press("tab", view);
        assert!(!is_open(view), "{name}");
        press("down", view);
        assert_eq!(labels(view).len(), 14, "{name}");
        assert_eq!(nodes("Heading", view).len(), 3);
        assert_eq!(nodes("Splitter", view).len(), 2);
        view.simulate_input("an");
        view.run_until_parked();
        assert_eq!(labels(view), ["Banana", "Mango"], "{name}");
        let headings = nodes("Heading", view);
        assert_eq!(headings.len(), 1);
        assert_eq!(headings[0]["label"], "Tropical");
        assert!(nodes("Splitter", view).is_empty());
        press("down enter", view);
        assert_eq!(focused(view)["value"], "Banana");
    }
}

#[gpui::test]
fn autocomplete_disabled_suggestions_skip_every_third_fruit(cx: &mut TestAppContext) {
    let view = mount("autocomplete/disabled", cx);
    press("tab", view);
    assert_eq!(focused(view)["label"], "Read-only");
    view.simulate_input("x");
    view.run_until_parked();
    assert_eq!(focused(view)["value"], "Cherry");
    press("tab down", view);
    assert_eq!(labels(view).len(), 15);
    press("enter", view);
    assert_eq!(focused(view)["value"], "Apricot");
    press("ctrl-a", view);
    view.simulate_input("b");
    view.run_until_parked();
    assert_eq!(
        labels(view),
        ["Banana", "Blackberry", "Blueberry", "Strawberry"]
    );
    press("down enter", view);
    assert_eq!(focused(view)["value"], "Blackberry");
}

#[gpui::test]
fn autocomplete_automatic_highlight_accepts_first_match_and_stops_at_last(cx: &mut TestAppContext) {
    for (keys, expected) in [("enter", "Blackberry"), ("down down enter", "Blueberry")] {
        let view = mount("autocomplete/auto-highlight", cx);
        press("tab", view);
        view.simulate_input("bl");
        view.run_until_parked();
        assert_eq!(labels(view), ["Blackberry", "Blueberry"]);
        press(keys, view);
        assert_eq!(focused(view)["value"], expected);
    }
}

#[gpui::test]
fn autocomplete_controlled_owner_accepts_suggestion_and_settles(cx: &mut TestAppContext) {
    let view = mount("autocomplete/controlled", cx);
    press("tab", view);
    view.simulate_input("Pea");
    view.run_until_parked();
    assert_eq!(focused(view)["value"], "Pea");
    assert_eq!(labels(view), ["Peach", "Pear"]);
    press("down enter", view);
    view.update(|window, _| window.refresh());
    view.run_until_parked();
    assert_eq!(focused(view)["value"], "Peach");
    assert!(!is_open(view));
    let log = LOGGED.take();
    assert_eq!(
        log.iter()
            .filter(|line| *line == "text: input-change")
            .count(),
        3,
        "{log:?}"
    );
    for expected in [
        "opened: input-change",
        "opened and settled",
        "highlighted Peach",
        "text: item-press",
        "closed: item-press",
        "closed and settled",
    ] {
        assert_eq!(
            log.iter().filter(|line| *line == expected).count(),
            1,
            "{log:?}"
        );
    }
    press("down", view);
    assert!(is_open(view));
    press("escape", view);
    assert!(!is_open(view));
    assert_eq!(focused(view)["value"], "Peach");
    assert!(
        LOGGED
            .take()
            .iter()
            .any(|line| line == "closed: escape-key")
    );
}

#[gpui::test]
fn autocomplete_controlled_limit_counts_utf16_and_cancels_without_logging(cx: &mut TestAppContext) {
    let view = mount("autocomplete/controlled", cx);
    press("tab", view);
    view.simulate_input("1234567890🍒");
    view.run_until_parked();
    assert_eq!(focused(view)["value"], "1234567890🍒");
    LOGGED.take();
    view.simulate_input("x");
    view.run_until_parked();
    assert_eq!(focused(view)["value"], "1234567890🍒");
    assert!(LOGGED.take().is_empty());
}

#[gpui::test]
fn autocomplete_controller_commands_apply_to_the_mounted_editor(cx: &mut TestAppContext) {
    let view = mount("autocomplete/controller", cx);
    click("autocomplete-open", view);
    assert_eq!(labels(view).len(), 15);
    press("escape", view);
    click("autocomplete-type", view);
    click("autocomplete-focus", view);
    assert_eq!(focused(view)["label"], "Fruit");
    assert_eq!(focused(view)["value"], "Pea");
    assert!(!is_open(view));
    click("autocomplete-clear", view);
    click("autocomplete-focus", view);
    assert_eq!(focused(view)["value"], "");
    assert!(!is_open(view));
}

#[gpui::test]
fn autocomplete_form_validates_submits_free_text_and_resets(cx: &mut TestAppContext) {
    let view = mount("autocomplete/form", cx);
    press("tab", view);
    assert_eq!(focused(view)["label"], "Fruit");
    assert_eq!(focused(view)["value"], "Apple");
    press("ctrl-a backspace escape", view);
    click("autocomplete-form-submit", view);
    assert!(LOGGED.take().is_empty());
    assert_eq!(focused(view)["label"], "Fruit");
    view.simulate_input("Dragonfruit");
    view.run_until_parked();
    press("escape", view);
    click("autocomplete-form-submit", view);
    assert_eq!(LOGGED.take(), ["Submitted fruit=Dragonfruit"]);
    click("autocomplete-form-reset", view);
    assert!(LOGGED.take().is_empty());
    click("autocomplete-form-submit", view);
    assert_eq!(LOGGED.take(), ["Submitted fruit=Apple"]);
}

#[gpui::test]
fn autocomplete_search_submits_both_suggestion_and_free_query_once(cx: &mut TestAppContext) {
    let view = mount("autocomplete/search", cx);
    assert_eq!(nodes("Search", view).len(), 1);
    press("tab", view);
    assert_eq!(focused(view)["label"], "Search");
    view.simulate_input("hooks");
    view.run_until_parked();
    assert_eq!(labels(view), ["react hooks"]);
    press("down enter", view);
    assert_eq!(LOGGED.take(), ["Searched “react hooks”"]);
    press("ctrl-a", view);
    view.simulate_input("other");
    view.run_until_parked();
    press("enter", view);
    assert_eq!(LOGGED.take(), ["Searched “other”"]);
}

#[gpui::test]
fn autocomplete_async_debounces_replaces_and_counts_city_prefixes(cx: &mut TestAppContext) {
    let view = mount("autocomplete/async", cx);
    view.simulate_resize(gpui::size(gpui::px(326.), gpui::px(320.)));
    view.run_until_parked();
    let status = |view: &mut VisualTestContext, expected: &str| {
        let labels = nodes("Label", view);
        assert!(
            labels.iter().any(|node| node["label"] == expected),
            "{expected}: {labels:?}"
        );
    };
    press("tab", view);
    view.simulate_input("b");
    view.run_until_parked();
    status(view, "Searching…");
    wait(200, view);
    wait(290, view);
    assert!(labels(view).is_empty());
    wait(10, view);
    status(view, "5 cities");
    assert!(view.debug_bounds("autocomplete-popup").unwrap().bottom() <= gpui::px(312.));
    assert_eq!(
        labels(view),
        ["Barcelona", "Berlin", "Boston", "Brussels", "Buenos Aires"]
    );
    press("ctrl-a", view);
    view.simulate_input("am");
    view.run_until_parked();
    wait(200, view);
    wait(150, view);
    press("ctrl-a", view);
    view.simulate_input("  PaR  ");
    view.run_until_parked();
    wait(200, view);
    status(view, "Searching…");
    assert_eq!(labels(view).len(), 5);
    wait(300, view);
    status(view, "1 city");
    assert_eq!(labels(view), ["Paris"]);
    press("ctrl-a", view);
    view.simulate_input("aris");
    view.run_until_parked();
    wait(200, view);
    wait(300, view);
    assert!(labels(view).is_empty());
    assert!(view.debug_bounds("no-cities").is_some());
}

#[gpui::test]
fn autocomplete_keywords_and_matches_commit_only_the_label(cx: &mut TestAppContext) {
    let view = mount("autocomplete/filter", cx);
    press("tab", view);
    view.simulate_input("atch");
    view.run_until_parked();
    assert!(labels(view).is_empty());
    press("home p", view);
    assert_eq!(labels(view), ["fix"]);
    press("down enter", view);
    assert_eq!(focused(view)["value"], "fix");

    let view = mount("autocomplete/highlight", cx);
    press("tab", view);
    view.simulate_input("berry");
    view.run_until_parked();
    assert_eq!(labels(view), ["Blackberry", "Blueberry", "Strawberry"]);
    press("down down enter", view);
    assert_eq!(focused(view)["value"], "Blueberry");
}

#[gpui::test]
fn autocomplete_recent_switches_from_saved_searches_to_all_topics(cx: &mut TestAppContext) {
    let view = mount("autocomplete/recent", cx);
    press("tab", view);
    assert_eq!(focused(view)["label"], "Search docs");
    assert_eq!(nodes("Heading", view)[0]["label"], "Recent searches");
    assert_eq!(labels(view).len(), 4);
    view.simulate_input("react");
    view.run_until_parked();
    assert_eq!(labels(view), ["react hooks", "react server components"]);
    assert!(nodes("Heading", view).is_empty());
    wait(500, view);
    wait(100, view);
    assert!(
        nodes("Status", view)
            .iter()
            .any(|node| node["label"] == "2 topics"),
        "{:?}",
        nodes("Status", view)
    );
    press("ctrl-a", view);
    view.simulate_input("router");
    view.run_until_parked();
    wait(500, view);
    wait(100, view);
    assert!(
        nodes("Status", view)
            .iter()
            .any(|node| node["label"] == "1 topic")
    );
    press("ctrl-a backspace", view);
    assert_eq!(labels(view).len(), 4);
    assert_eq!(nodes("Heading", view)[0]["label"], "Recent searches");
}

#[gpui::test]
fn autocomplete_positions_against_the_card_and_keeps_hidden_rows_inert(cx: &mut TestAppContext) {
    for width in [326., 662.] {
        let view = mount("autocomplete/positioning", cx);
        view.simulate_resize(gpui::size(gpui::px(width), gpui::px(416.)));
        view.run_until_parked();
        press("tab", view);
        assert!(!is_open(view));
        press("down", view);
        assert_eq!(labels(view).len(), 6);
        let card = view.debug_bounds("fruit-card").unwrap();
        let popup = view.debug_bounds("fruit-popup").unwrap();
        assert_eq!(card.size.width, gpui::px((width - 24.).min(352.)));
        assert_eq!(popup.size.width, card.size.width);
        assert_eq!(card.top() - popup.bottom(), gpui::px(10.));
        assert_eq!(popup.right() - card.right(), gpui::px(4.));
        press("escape", view);
        assert!(labels(view).is_empty());
    }
}

#[gpui::test]
fn autocomplete_sheet_reuses_the_text_after_returning_focus(cx: &mut TestAppContext) {
    let view = mount("autocomplete/presentation", cx);
    press("tab", view);
    assert!(!is_open(view));
    press("enter", view);
    assert_eq!(focused(view)["label"], "Favorite fruit");
    view.simulate_input("mang");
    view.run_until_parked();
    assert_eq!(labels(view), ["Mango"]);
    press("down enter", view);
    assert!(!is_open(view));
    assert_eq!(focused(view)["label"], "Favorite fruit");
    press("enter", view);
    assert_eq!(focused(view)["value"], "Mango");
    press("escape", view);
    assert!(!is_open(view));
}

#[gpui::test]
fn autocomplete_clear_and_trigger_restore_editor_focus(cx: &mut TestAppContext) {
    let view = mount("autocomplete/clear", cx);
    press("tab", view);
    assert_eq!(focused(view)["value"], "Mango");
    click("autocomplete-fruit-clear", view);
    assert_eq!(focused(view)["value"], "");
    assert!(view.debug_bounds("autocomplete-fruit-clear").is_none());
    click("autocomplete-fruit-trigger", view);
    assert_eq!(labels(view).len(), 15);
    assert_eq!(focused(view)["label"], "Fruit");
    assert!(
        nodes("Button", view)
            .iter()
            .any(|node| { node["label"] == "Show fruits" && node["expanded"] == true }),
        "{:?}",
        nodes("Button", view)
    );
    click("autocomplete-fruit-trigger", view);
    assert!(!is_open(view));
    assert_eq!(focused(view)["label"], "Fruit");
    click("autocomplete-fruit-trigger", view);
    view.simulate_input("Pea");
    view.run_until_parked();
    press("down enter", view);
    assert_eq!(focused(view)["value"], "Peach");
    assert!(view.debug_bounds("autocomplete-fruit-clear").is_some());
}

#[gpui::test]
fn autocomplete_icon_and_link_suggestions_keep_their_labels(cx: &mut TestAppContext) {
    let view = mount("autocomplete/icons", cx);
    press("tab down", view);
    assert_eq!(focused(view)["label"], "Search mail");
    assert_eq!(labels(view).len(), 6);
    view.simulate_input("repl");
    view.run_until_parked();
    assert_eq!(labels(view), ["Replies"]);
    press("down enter", view);
    assert_eq!(focused(view)["value"], "Replies");

    let view = mount("autocomplete/custom-rendering", cx);
    press("tab down", view);
    assert_eq!(focused(view)["label"], "Jump to");
    assert_eq!(labels(view).len(), 6);
    view.simulate_input("sty");
    view.run_until_parked();
    assert_eq!(labels(view), ["Styling"]);
    press("enter", view);
    assert_eq!(LOGGED.take(), ["#styling"]);
    press("ctrl-a", view);
    view.simulate_input("access");
    view.run_until_parked();
    assert_eq!(labels(view), ["Accessibility"]);
    press("enter", view);
    assert_eq!(LOGGED.take(), ["#accessibility"]);
    press("ctrl-a", view);
    view.simulate_input("unlisted");
    view.run_until_parked();
    press("enter", view);
    assert!(LOGGED.take().is_empty());
}

#[gpui::test]
fn autocomplete_animation_keeps_exiting_results_inert_until_unmount(cx: &mut TestAppContext) {
    let view = mount("autocomplete/animation", cx);
    press("tab", view);
    view.simulate_input("Pea");
    view.run_until_parked();
    wait(200, view);
    assert_eq!(labels(view), ["Peach", "Pear"]);
    press("escape", view);
    wait(100, view);
    assert!(labels(view).is_empty());
    assert!(view.debug_bounds("autocomplete-popup").is_some());
    wait(50, view);
    assert!(view.debug_bounds("autocomplete-popup").is_none());
}

#[gpui::test]
fn autocomplete_arabic_inline_completion_restores_and_accepts_the_suffix(cx: &mut TestAppContext) {
    let view = mount("autocomplete/rtl", cx);
    press("tab", view);
    assert_eq!(focused(view)["label"], "المدينة");
    view.simulate_input("دب");
    view.run_until_parked();
    assert_eq!(labels(view), ["دبي"]);
    assert_eq!(focused(view)["value"], "دبي");
    press("escape", view);
    assert_eq!(focused(view)["value"], "دب");
    press("ctrl-a", view);
    view.simulate_input("دب");
    view.run_until_parked();
    press("right escape", view);
    assert_eq!(focused(view)["value"], "دبي");
}

#[gpui::test]
fn autocomplete_and_combobox_keep_the_editor_and_query_on_stage_refresh(cx: &mut TestAppContext) {
    for demo in ["autocomplete/demo", "combobox/demo"] {
        let view = mount(demo, cx);
        press("tab", view);
        view.simulate_input("a");
        view.run_until_parked();
        view.update(|w, _| w.refresh());
        view.run_until_parked();
        assert_eq!(focused(view)["value"], "a", "{demo}");
        assert!(is_open(view), "{demo}");
        assert!(
            nodes("ListBoxOption", view)
                .iter()
                .all(|row| row["label"].is_string())
        );
    }
}

#[gpui::test]
fn calendar_selectors_expose_one_named_combobox_each(cx: &mut TestAppContext) {
    let cx = mount("calendar/month-year-select", cx);
    let boxes = nodes("ComboBox", cx);
    assert_eq!(boxes.len(), 2, "{boxes:?}");
    for label in ["Month", "Year"] {
        assert_eq!(
            boxes.iter().filter(|node| node["label"] == label).count(),
            1
        );
    }
}

fn open_share_demo(view: &mut VisualTestContext) {
    click("share-trigger", view);
    gpui_ui_sdk::testing::settle(view);
    assert!(view.debug_bounds("share-panel").is_some());
    assert_eq!(focused(view)["label"], "Email address");
}

fn click_share_backdrop(view: &mut VisualTestContext) {
    let backdrop = view.debug_bounds("share-backdrop").unwrap();
    let panel = view.debug_bounds("share-panel").unwrap();
    let point = gpui::point(
        backdrop.left() + gpui::px(2.),
        backdrop.top() + gpui::px(2.),
    );
    assert!(backdrop.contains(&point));
    assert!(!panel.contains(&point));
    view.simulate_click(point, Modifiers::none());
    gpui_ui_sdk::testing::settle(view);
}

fn assert_share_hint(view: &mut VisualTestContext, expected: &str) {
    assert!(
        nodes("Status", view)
            .iter()
            .any(|status| status["label"] == expected),
        "Share status did not include {expected:?}",
    );
}

#[gpui::test]
fn popup_share_refuses_escape_and_backdrop_with_draft_then_allows_dismissal(
    cx: &mut TestAppContext,
) {
    let view = mount("behaviors/popup-share", cx);
    open_share_demo(view);
    let dialogs = nodes("Dialog", view);
    let dialog = dialogs
        .iter()
        .find(|node| node["label"] == "Share “Spring launch plan”")
        .unwrap();
    assert_eq!(
        dialog["description"],
        "People you invite can open this document."
    );

    let refusal = "Invite this person or clear the address first.";
    view.simulate_input("a");
    press("escape", view);
    assert!(view.debug_bounds("share-panel").is_some());
    assert_share_hint(view, refusal);
    assert_eq!(focused(view)["label"], "Email address");
    assert_eq!(focused(view)["value"], "a");
    view.simulate_input("b");
    assert!(
        !nodes("Status", view)
            .iter()
            .any(|status| status["label"] == refusal)
    );
    click_share_backdrop(view);
    assert!(view.debug_bounds("share-panel").is_some());
    assert_share_hint(view, refusal);

    click("share-email", view);
    press("end backspace backspace", view);
    assert_eq!(focused(view)["value"], "");
    click_share_backdrop(view);
    assert!(view.debug_bounds("share-panel").is_none());
    assert_eq!(focused(view)["label"], "Share");
    assert_eq!(
        LOGGED.take(),
        ["Opened by trigger-press", "Closed by outside-press"]
    );
}

#[gpui::test]
fn popup_share_validates_invites_deduplicates_and_defaults_new_access_to_view(
    cx: &mut TestAppContext,
) {
    let view = mount("behaviors/popup-share", cx);
    open_share_demo(view);
    let access = |view: &mut VisualTestContext, label: &str| {
        nodes("ComboBox", view)
            .into_iter()
            .filter(|node| node["label"] == label)
            .collect::<Vec<_>>()
    };
    assert_eq!(access(view, "Access for Sam")[0]["value"], "Can edit");
    assert_eq!(access(view, "Access for Priya")[0]["value"], "Can view");

    view.simulate_input("bad");
    click("share-invite", view);
    gpui_ui_sdk::testing::settle(view);
    assert_share_hint(view, "Enter an email address, like ana@example.com.");

    click("share-email", view);
    assert_eq!(focused(view)["value"], "bad");
    press("end backspace backspace backspace", view);
    view.simulate_input("SAM@example.com");
    click("share-invite", view);
    gpui_ui_sdk::testing::settle(view);
    assert_eq!(access(view, "Access for Sam").len(), 1);

    click("share-email", view);
    assert_eq!(focused(view)["value"], "");
    view.simulate_input(" ANA@EXAMPLE.COM ");
    complete_key("enter", view);
    let new_access = access(view, "Access for Ana");
    assert_eq!(new_access.len(), 1);
    assert_eq!(new_access[0]["value"], "Can view");
    wait(110, view);
    assert_share_hint(view, "Ana can view the document.");
    assert!(
        !nodes("Status", view)
            .iter()
            .any(|node| node["label"] == "Enter an email address, like ana@example.com.")
    );
    press("escape", view);
    gpui_ui_sdk::testing::settle(view);
    assert!(view.debug_bounds("share-panel").is_none());
    open_share_demo(view);
    assert_eq!(access(view, "Access for Ana").len(), 1);
}

#[gpui::test]
fn popup_share_select_keeps_dialog_open_and_returns_focus_to_access(cx: &mut TestAppContext) {
    let view = mount("behaviors/popup-share", cx);
    open_share_demo(view);
    press("tab tab", view);
    assert_eq!(focused(view)["label"], "Access for Sam");
    press("enter", view);
    gpui_ui_sdk::testing::settle(view);
    assert!(
        nodes("ListBoxOption", view)
            .iter()
            .any(|option| option["label"] == "Can comment")
    );
    press("down enter", view);
    gpui_ui_sdk::testing::settle(view);
    assert!(view.debug_bounds("share-panel").is_some());
    assert_eq!(focused(view)["label"], "Access for Sam");
    assert_eq!(focused(view)["value"], "Can comment");
    assert_eq!(
        LOGGED.take().last().map(String::as_str),
        Some("Sam: comment")
    );
}

#[gpui::test]
fn popup_share_done_bypasses_guard_and_resets_copy_feedback(cx: &mut TestAppContext) {
    let view = mount("behaviors/popup-share", cx);
    view.simulate_resize(gpui::size(gpui::px(360.), gpui::px(620.)));
    gpui_ui_sdk::testing::settle(view);
    open_share_demo(view);
    let panel = view.debug_bounds("share-panel").unwrap();
    assert!(panel.left() >= gpui::px(16.) && panel.right() <= gpui::px(344.));
    press("shift-tab", view);
    assert_eq!(focused(view)["label"], "Done");
    press("tab", view);
    assert_eq!(focused(view)["label"], "Email address");
    view.simulate_input("draft");
    click("share-copy", view);
    gpui_ui_sdk::testing::settle(view);
    assert_eq!(
        view.update(|_, cx| cx.read_from_clipboard().unwrap().text())
            .as_deref(),
        Some("https://example.com/d/spring-launch")
    );
    assert!(
        nodes("Button", view)
            .iter()
            .any(|button| button["label"] == "Link Copied")
    );
    click("share-done", view);
    gpui_ui_sdk::testing::settle(view);
    assert!(view.debug_bounds("share-panel").is_none());
    assert_eq!(focused(view)["label"], "Share");
    open_share_demo(view);
    assert_eq!(focused(view)["value"], "");
    assert!(
        nodes("Button", view)
            .iter()
            .any(|button| button["label"] == "Copy Link")
    );
}

fn stream_tick(view: &mut VisualTestContext, ms: u64) {
    wait(ms, view);
    view.update(|window, cx| window.simulate_next_frame(cx));
    view.run_until_parked();
}

fn stream_button(view: &mut VisualTestContext, label: &str) -> bool {
    nodes("Button", view)
        .iter()
        .any(|node| node["label"] == label)
}

fn stream_row_visible(view: &mut VisualTestContext, row: &'static str) -> bool {
    let log = view.debug_bounds("stick-log").unwrap();
    view.debug_bounds(row)
        .is_some_and(|row| row.top() >= log.top() && row.bottom() <= log.bottom())
}

#[gpui::test]
fn stick_build_replays_once_and_marks_unseen_output_while_paused(cx: &mut TestAppContext) {
    let view = mount("behaviors/stick-build", cx);
    let status = |view: &mut VisualTestContext, label: &str| {
        assert!(
            nodes("Status", view)
                .iter()
                .any(|node| node["label"] == label)
        );
    };
    status(view, "Ready in 10.8s");
    assert!(stream_row_visible(view, "stream-line-44"));
    press("tab", view);
    assert_eq!(focused(view)["label"], "Follow Output");
    press("tab", view);
    assert_eq!(focused(view)["label"], "Run Again");
    complete_key("enter", view);
    status(view, "Building");
    assert!(view.debug_bounds("stream-line-0").is_none());
    stream_tick(view, 240);
    assert!(view.debug_bounds("stream-line-0").is_some());
    assert!(view.debug_bounds("stream-line-1").is_none());
    complete_key("enter", view);
    assert!(
        view.debug_bounds("stream-line-0").is_some(),
        "a repeat press cannot reset the run"
    );
    for _ in 1..15 {
        stream_tick(view, 240);
    }
    press("tab home", view);
    assert_eq!(focused(view)["label"], "Build output");
    let held = view.debug_bounds("stream-line-0").unwrap();
    stream_tick(view, 240);
    assert_eq!(view.debug_bounds("stream-line-0"), Some(held));
    assert!(stream_button(view, "Follow Output"));
    assert!(view.debug_bounds("stream-unseen").is_some());
    press("end", view);
    for _ in 16..45 {
        stream_tick(view, 240);
    }
    status(view, "Ready in 10.8s");
    assert!(stream_row_visible(view, "stream-line-44"));
    assert!(view.debug_bounds("stream-unseen").is_none());
    stream_tick(view, 240);
    assert!(view.debug_bounds("stream-line-45").is_none());
}

#[gpui::test]
fn stick_assistant_grows_one_reply_and_jump_restores_conversation_focus(cx: &mut TestAppContext) {
    let view = mount("behaviors/stick-assistant", cx);
    press("tab", view);
    assert_eq!(focused(view)["label"], "Conversation");
    press("tab", view);
    assert_eq!(focused(view)["label"], "Message");
    assert_eq!(focused(view)["value"], "What should we pack?");
    complete_key("enter", view);
    assert!(view.debug_bounds("stream-writing").is_some());
    assert!(view.debug_bounds("stream-line-5").is_some());
    press("tab", view);
    assert_eq!(focused(view)["label"], "Send");
    complete_key("enter", view);
    assert!(view.debug_bounds("stream-line-6").is_none());
    press("shift-tab shift-tab home", view);
    assert_eq!(focused(view)["label"], "Conversation");
    let held = view.debug_bounds("stream-line-0").unwrap();
    assert!(stream_button(view, "Jump to latest"));
    for expected in ["Assistant: Pack", "Assistant: Pack light,"] {
        stream_tick(view, 70);
        assert!(
            nodes("ListItem", view)
                .iter()
                .any(|row| row["label"] == expected)
        );
    }
    assert_eq!(view.debug_bounds("stream-line-0"), Some(held));
    assert!(view.debug_bounds("stream-writing").is_some());
    assert!(view.debug_bounds("stream-line-6").is_none());
    press("tab", view);
    assert_eq!(focused(view)["label"], "Jump to latest");
    complete_key("enter", view);
    assert_eq!(focused(view)["label"], "Conversation");
    stream_tick(view, 200);
    assert!(stream_row_visible(view, "stream-line-5"));
    assert!(!stream_button(view, "Jump to latest"));
}

#[gpui::test]
fn stick_comments_pauses_resumes_and_jumps_to_the_latest_message(cx: &mut TestAppContext) {
    let view = mount("behaviors/stick-comments", cx);
    assert!(view.debug_bounds("stream-message-9").is_some());
    stream_tick(view, 1000);
    assert!(view.debug_bounds("stream-message-10").is_none());

    press("tab", view);
    assert_eq!(focused(view)["label"], "Play stream");
    complete_key("enter", view);
    press("tab home", view);
    assert_eq!(focused(view)["label"], "Live chat");
    let held = view.debug_bounds("stream-message-0").unwrap();
    stream_tick(view, 1000);
    assert!(stream_button(view, "1 New Comment"));
    assert_eq!(view.debug_bounds("stream-message-0"), Some(held));

    press("shift-tab", view);
    assert_eq!(focused(view)["label"], "Pause stream");
    complete_key("enter", view);
    stream_tick(view, 2000);
    assert!(view.debug_bounds("stream-message-11").is_none());
    assert!(stream_button(view, "1 New Comment"));

    assert_eq!(focused(view)["label"], "Play stream");
    complete_key("enter", view);
    press("tab", view);
    stream_tick(view, 1000);
    assert_eq!(view.debug_bounds("stream-message-0"), Some(held));
    press("tab", view);
    assert_eq!(focused(view)["label"], "2 New Comments");
    complete_key("enter", view);
    assert_eq!(focused(view)["label"], "Live chat");
    stream_tick(view, 200);
    assert!(stream_row_visible(view, "stream-message-11"));
    assert!(!stream_button(view, "2 New Comments"));

    press("tab", view);
    assert_eq!(focused(view)["label"], "Comment");
    press("tab", view);
    assert_eq!(focused(view)["label"], "Send comment");
    for _ in 12..41 {
        stream_tick(view, 1000);
    }
    assert!(view.debug_bounds("stream-message-0").is_none());
    assert!(view.debug_bounds("stream-message-1").is_some());
    assert!(stream_row_visible(view, "stream-message-40"));
}

#[gpui::test]
fn stick_comments_only_submits_the_composer_and_returns_to_live_chat(cx: &mut TestAppContext) {
    let view = mount("behaviors/stick-comments", cx);
    press("tab tab tab", view);
    view.simulate_input("  good crust!  ");
    press("shift-tab home enter", view);
    assert!(
        !nodes("ListItem", view)
            .iter()
            .any(|row| row["label"] == "You: good crust!")
    );
    assert!(stream_button(view, "Back to Latest"));
    press("tab tab", view);
    assert_eq!(focused(view)["label"], "Comment");
    complete_key("enter", view);
    assert_eq!(focused(view)["value"], "");
    assert!(
        nodes("ListItem", view)
            .iter()
            .any(|row| row["label"] == "You: good crust!")
    );
    assert!(stream_row_visible(view, "stream-message-10"));
    assert!(!stream_button(view, "Back to Latest"));
    complete_key("enter", view);
    assert!(view.debug_bounds("stream-message-11").is_none());
}

fn assert_price_cell(view: &mut VisualTestContext, label: &str) {
    assert!(
        nodes("Cell", view)
            .iter()
            .any(|cell| cell["label"] == label),
        "no price cell named {label}"
    );
}

#[gpui::test]
fn inline_edit_prices_typing_and_commit_follow_grid_navigation(cx: &mut TestAppContext) {
    let view = mount("behaviors/inline-edit-prices", cx);
    assert!(
        nodes("Grid", view)
            .iter()
            .any(|grid| grid["label"] == "Drink prices")
    );
    assert_eq!(nodes("Cell", view).len(), 12);
    press("tab", view);
    assert_eq!(focused(view)["label"], "Reset Prices");
    press("tab", view);
    assert_eq!(focused(view)["label"], "Espresso, Small, $2.50");

    press("6", view);
    assert_eq!(focused(view)["label"], "Espresso, Small");
    assert_eq!(focused(view)["value"], "6");
    press("enter", view);
    assert_price_cell(view, "Espresso, Small, $6.00");
    assert_eq!(focused(view)["label"], "Latte, Small, $3.75");

    press("right", view);
    assert_eq!(focused(view)["label"], "Latte, Large, $4.50");
    press("5 tab", view);
    assert_price_cell(view, "Latte, Large, $5.00");
    assert_eq!(focused(view)["label"], "Cappuccino, Small, $3.50");
    press("7 shift-tab", view);
    assert_price_cell(view, "Cappuccino, Small, $7.00");
    assert_eq!(focused(view)["label"], "Latte, Large, $5.00");
}

#[gpui::test]
fn inline_edit_prices_rejects_invalid_drafts_and_can_reset_commits(cx: &mut TestAppContext) {
    let view = mount("behaviors/inline-edit-prices", cx);
    press("tab tab 8 escape", view);
    assert_eq!(focused(view)["label"], "Espresso, Small, $2.50");

    press("9", view);
    view.simulate_input("99");
    press("enter", view);
    assert_eq!(focused(view)["label"], "Espresso, Small");
    assert_eq!(focused(view)["value"], "999");

    click("price-0-1", view);
    assert_price_cell(view, "Espresso, Small, $2.50");
    assert_eq!(focused(view)["label"], "Espresso, Large, $3.00");
    press("4 enter", view);
    assert_price_cell(view, "Espresso, Large, $4.00");

    press("shift-tab", view);
    assert_eq!(focused(view)["label"], "Reset Prices");
    complete_key("enter", view);
    assert_price_cell(view, "Espresso, Large, $3.00");
}

#[gpui::test]
fn inline_edit_prices_switches_editors_and_keeps_focus_at_the_ends(cx: &mut TestAppContext) {
    let view = mount("behaviors/inline-edit-prices", cx);
    press("tab tab enter", view);
    next_frame(view);
    assert_eq!(focused(view)["value"], "2.50");
    view.simulate_input(" $0.05 ");
    press("shift-tab", view);
    assert_eq!(focused(view)["label"], "Espresso, Small, $0.05");
    press("1", view);
    let at = view.debug_bounds("price-5-1").unwrap().center();
    view.simulate_event(gpui::MouseDownEvent {
        button: gpui::MouseButton::Left,
        position: at,
        click_count: 2,
        ..Default::default()
    });
    view.simulate_mouse_up(at, gpui::MouseButton::Left, Modifiers::none());
    next_frame(view);
    assert_price_cell(view, "Espresso, Small, $1.00");
    assert_eq!(focused(view)["label"], "Hot chocolate, Large");
    assert_eq!(focused(view)["value"], "4.00");
    view.simulate_input("$99.9");
    press("tab", view);
    assert_eq!(focused(view)["label"], "Hot chocolate, Large, $99.90");
    press("f2 shift-enter", view);
    assert_eq!(focused(view)["label"], "Iced tea, Large, $3.25");
}

#[gpui::test]
fn inline_edit_playlists_roves_and_replaces_the_focused_name(cx: &mut TestAppContext) {
    let view = mount("behaviors/inline-edit", cx);
    assert!(
        nodes("List", view)
            .iter()
            .any(|list| list["label"] == "Playlists")
    );
    assert_eq!(nodes("ListItem", view).len(), 4);
    press("tab", view);
    assert_eq!(focused(view)["label"], "Morning run");
    press("down down", view);
    assert_eq!(focused(view)["label"], "Road trip");

    press("j", view);
    assert_eq!(focused(view)["label"], "Playlist name");
    assert_eq!(focused(view)["value"], "j");
    view.simulate_input("azz  ");
    press("enter", view);
    next_frame(view);
    assert_eq!(focused(view)["label"], "jazz");
    assert!(view.debug_bounds("playlist-c").is_some());
    press("down", view);
    assert_eq!(focused(view)["label"], "Rainy Sunday");
    press("up", view);
    assert_eq!(focused(view)["label"], "jazz");
}

#[gpui::test]
fn inline_edit_files_buffers_typeahead_and_renames_the_basename(cx: &mut TestAppContext) {
    let view = mount("behaviors/inline-edit-files", cx);
    assert!(
        nodes("Group", view)
            .iter()
            .any(|group| group["label"] == "Garden project")
    );
    assert!(
        nodes("List", view)
            .iter()
            .any(|list| list["label"] == "Files")
    );
    assert_eq!(nodes("ListItem", view).len(), 6);
    press("tab down m", view);
    assert_eq!(focused(view)["label"], "Meeting notes.txt");
    wait(1100, view);
    press("g p", view);
    assert_eq!(focused(view)["label"], "Garden plan.pdf");
    wait(1100, view);
    press("p", view);
    assert_eq!(focused(view)["label"], "Porch at dusk.jpg");

    press("f2", view);
    next_frame(view);
    assert_eq!(focused(view)["label"], "File name");
    view.simulate_input("Front porch");
    assert_eq!(focused(view)["value"], "Front porch.jpg");
    press("enter", view);
    next_frame(view);
    assert_eq!(focused(view)["label"], "Front porch.jpg");
    assert!(view.debug_bounds("file-porch").is_some());
}

#[gpui::test]
fn inline_edit_files_clears_validation_on_change_and_cancels_invalid_blur(cx: &mut TestAppContext) {
    let view = mount("behaviors/inline-edit-files", cx);
    press("tab enter", view);
    next_frame(view);
    assert_eq!(focused(view)["label"], "File name");

    press("home shift-end", view);
    view.simulate_input("garden plan.PDF");
    press("enter", view);
    assert_eq!(focused(view)["label"], "File name");
    assert!(
        nodes("Alert", view)
            .iter()
            .any(|alert| { alert["label"] == "There's already a file named garden plan.PDF." })
    );

    press("home shift-end backspace", view);
    assert!(nodes("Alert", view).is_empty());
    press("enter", view);
    assert!(
        nodes("Alert", view)
            .iter()
            .any(|alert| alert["label"] == "A file needs a name.")
    );
    click("file-plan", view);
    next_frame(view);
    assert!(nodes("Alert", view).is_empty());
    assert_eq!(focused(view)["label"], "Garden plan.pdf");
    assert!(
        nodes("ListItem", view)
            .iter()
            .any(|file| file["label"] == "Meeting notes.txt")
    );
}

#[gpui::test]
fn inline_edit_files_preserves_only_the_last_extension_on_double_click(cx: &mut TestAppContext) {
    let view = mount("behaviors/inline-edit-files", cx);
    press("tab enter", view);
    next_frame(view);
    view.simulate_input("筆記.第一稿");
    press("enter", view);
    next_frame(view);
    assert_eq!(focused(view)["label"], "筆記.第一稿.txt");
    let at = view.debug_bounds("file-notes").unwrap().center();
    view.simulate_event(gpui::MouseDownEvent {
        button: gpui::MouseButton::Left,
        position: at,
        click_count: 2,
        ..Default::default()
    });
    view.simulate_mouse_up(at, gpui::MouseButton::Left, Modifiers::none());
    next_frame(view);
    view.simulate_input("Revised");
    assert_eq!(focused(view)["value"], "Revised.txt");
    press("escape", view);
    assert_eq!(focused(view)["label"], "筆記.第一稿.txt");
}

#[gpui::test]
fn inline_edit_fields_validates_tab_and_reaches_readonly_sku(cx: &mut TestAppContext) {
    let view = mount("behaviors/inline-edit-fields", cx);
    let field = |view: &mut VisualTestContext, label: &str, description: &str| {
        let row = focused(view);
        assert_eq!(row["role"], "ListItem");
        assert_eq!(row["label"], label);
        assert_eq!(row["description"], description);
    };

    press("tab", view);
    assert_eq!(focused(view)["label"], "Rename");
    complete_key("enter", view);
    assert_eq!(focused(view)["label"], "Value");
    assert_eq!(focused(view)["value"], "Desk lamp");
    view.simulate_input("Draft lamp");
    press("escape", view);
    next_frame(view);
    assert_eq!(focused(view)["label"], "Rename");
    press("tab", view);
    field(view, "Name", "Desk lamp");
    press("tab", view);
    field(view, "Price", "$49");

    press("f2", view);
    next_frame(view);
    view.simulate_input("invalid");
    press("tab", view);
    assert_eq!(focused(view)["label"], "Value");
    assert_eq!(focused(view)["value"], "invalid");
    press("home shift-end", view);
    view.simulate_input("52");
    press("tab", view);
    next_frame(view);
    field(view, "SKU", "LMP-204");
    press("f2 enter", view);
    field(view, "SKU", "LMP-204");

    press("shift-tab", view);
    field(view, "Price", "$52");
    press("enter shift-tab", view);
    next_frame(view);
    field(view, "Name", "Desk lamp");
    press("tab enter", view);
    next_frame(view);
    view.simulate_input(" -3.5 ");
    press("enter", view);
    field(view, "Price", "$-3.5");
}

#[gpui::test]
fn inline_edit_profile_requires_name_allows_empty_role_and_restores_edit_buttons(
    cx: &mut TestAppContext,
) {
    let view = mount("behaviors/inline-edit-profile", cx);
    let has_button = |view: &mut VisualTestContext, label: &str| {
        assert!(
            nodes("Button", view)
                .iter()
                .any(|button| button["label"] == label)
        );
    };
    for label in ["Edit name", "Edit role", "Edit location", "Edit about"] {
        has_button(view, label);
    }
    press("tab", view);
    assert_eq!(focused(view)["label"], "Edit name");
    complete_key("enter", view);
    assert_eq!(focused(view)["label"], "Name");
    assert_eq!(focused(view)["value"], "Maya");
    has_button(view, "Edit name");
    press("backspace enter", view);
    assert_eq!(focused(view)["label"], "Name");
    assert_eq!(focused(view)["value"], "");
    press("escape", view);
    next_frame(view);
    assert_eq!(focused(view)["label"], "Edit name");

    press("tab", view);
    assert_eq!(focused(view)["label"], "Edit role");
    complete_key("enter", view);
    assert_eq!(focused(view)["label"], "Role");
    assert_eq!(focused(view)["value"], "Product designer");
    press("backspace enter", view);
    next_frame(view);
    assert_eq!(focused(view)["label"], "Edit role");
    complete_key("enter", view);
    assert_eq!(focused(view)["value"], "");
    press("escape", view);
    next_frame(view);
    assert_eq!(focused(view)["label"], "Edit role");

    press("tab", view);
    assert_eq!(focused(view)["label"], "Edit location");
    complete_key("enter", view);
    assert_eq!(focused(view)["label"], "Location");
    press("escape", view);
    next_frame(view);
    assert_eq!(focused(view)["label"], "Edit location");

    press("tab", view);
    assert_eq!(focused(view)["label"], "Edit about");
    complete_key("enter", view);
    assert_eq!(focused(view)["label"], "About");
    view.simulate_input("First line");
    press("shift-enter", view);
    assert_eq!(focused(view)["label"], "About");
    view.simulate_input("Second line");
    assert_eq!(focused(view)["value"], "First line\nSecond line");
    press("enter", view);
    next_frame(view);
    assert_eq!(focused(view)["label"], "Edit about");
    complete_key("enter", view);
    assert_eq!(focused(view)["value"], "First line\nSecond line");
}

#[gpui::test]
fn combobox_async_search_replaces_an_inflight_query_and_trims_search_text(cx: &mut TestAppContext) {
    let view = mount("combobox/async", cx);
    assert!(!nodes("ComboBox", view).is_empty());
    assert!(
        nodes("Button", view)
            .iter()
            .any(|button| button["label"] == "Show movies")
    );
    press("tab down", view);
    assert_eq!(focused(view)["value"], "the");
    assert_eq!(focused(view)["label"], "Movie");
    assert!(is_open(view));
    wait(490, view);
    assert!(labels(view).is_empty());
    wait(10, view);
    let initial = labels(view);
    assert!(
        view.debug_bounds("movie-count").unwrap().bottom()
            <= view.debug_bounds("movie-list").unwrap().top()
    );
    assert_eq!(initial.len(), 7);
    assert!(initial.iter().any(|title| title == "The Matrix"));
    assert!(!initial.iter().any(|title| title == "Arrival"));

    press("home shift-end", view);
    view.simulate_input("arrival");
    view.run_until_parked();
    wait(300, view);
    wait(100, view);

    press("home shift-end", view);
    view.simulate_input("  aLiEn  ");
    view.run_until_parked();
    wait(300, view);
    wait(100, view);
    assert_eq!(labels(view), initial);
    assert!(
        nodes("Label", view)
            .iter()
            .any(|n| n["label"] == "Searching…")
    );
    wait(400, view);
    assert_eq!(labels(view), ["Alien"]);
    assert_eq!(focused(view)["value"], "  aLiEn  ");
    assert!(nodes("Label", view).iter().any(|n| n["label"] == "1 movie"));
    press("home shift-end", view);
    view.simulate_input("missing");
    view.run_until_parked();
    wait(300, view);
    wait(500, view);
    assert!(labels(view).is_empty());
    assert!(
        nodes("Label", view)
            .iter()
            .any(|n| n["label"] == "0 movies")
    );
}

#[gpui::test]
fn combobox_infinite_keyboard_navigation_appends_one_page_at_a_time(cx: &mut TestAppContext) {
    let view = mount("combobox/infinite", cx);
    press("tab down", view);
    assert!(is_open(view));
    wait(490, view);
    assert!(labels(view).is_empty());
    wait(10, view);
    // The nonvirtual list exposes names without position_in_set.
    let first_page = [
        "Pulp Fiction",
        "Schindler's List",
        "The Dark Knight",
        "The Godfather",
        "The Shawshank Redemption",
    ];
    assert_eq!(labels(view), first_page);
    assert_eq!(focused(view)["label"], "Movie");
    assert!(
        nodes("Label", view)
            .iter()
            .any(|n| n["label"] == "5 loaded")
    );
    press("down down down", view);
    wait(500, view);
    assert_eq!(labels(view), first_page);
    press("down", view);
    wait(490, view);
    assert_eq!(labels(view), first_page);
    wait(10, view);
    let loaded = labels(view);
    let mut expected = first_page.to_vec();
    expected.extend([
        "The Lord of the Rings",
        "Fight Club",
        "Forrest Gump",
        "Inception",
        "The Matrix",
    ]);
    expected.sort_unstable();
    assert_eq!(loaded, expected);
    assert!(
        nodes("Label", view)
            .iter()
            .any(|n| n["label"] == "10 loaded")
    );
    wait(500, view);
    assert_eq!(labels(view), loaded);
    press("down enter", view);
    assert_eq!(focused(view)["value"], "The Lord of the Rings");
    assert!(!is_open(view));
    wait(200, view);
    wait(500, view);
    let trigger = view.debug_bounds("movie-trigger").unwrap().center();
    view.simulate_click(trigger, Modifiers::default());
    view.run_until_parked();
    assert!(is_open(view));
    assert_eq!(labels(view), ["The Lord of the Rings"]);
    view.simulate_click(trigger, Modifiers::default());
    view.run_until_parked();
    assert!(!is_open(view));
}

#[gpui::test]
fn combobox_infinite_scroll_prefetches_within_a_row_of_the_end(cx: &mut TestAppContext) {
    let view = mount("combobox/infinite", cx);
    press("tab down", view);
    wait(500, view);
    let list = view.debug_bounds("movie-list").unwrap();
    assert!(view.debug_bounds("movie-count").unwrap().top() >= list.bottom());
    let distance = view
        .debug_bounds("movie-schindler-s-list")
        .unwrap()
        .bottom()
        - list.bottom();
    assert!(distance > gpui::px(10.), "{distance:?}");
    let scroll = |delta, view: &mut VisualTestContext| {
        view.simulate_event(gpui::ScrollEvent {
            position: list.center(),
            delta: gpui::ScrollDelta::Pixels(gpui::point(gpui::px(0.), delta)),
            modifiers: Modifiers::default(),
            touch_phase: gpui::TouchPhase::Moved,
            source: gpui::ScrollSource::Pointer,
        });
        view.run_until_parked();
    };
    scroll(gpui::px(20.), view);
    wait(500, view);
    assert_eq!(labels(view).len(), 5);
    scroll(gpui::px(10.) - distance, view);
    assert!(
        view.debug_bounds("movie-schindler-s-list")
            .unwrap()
            .bottom()
            > list.bottom()
    );
    wait(500, view);
    assert_eq!(labels(view).len(), 10);
    scroll(gpui::px(-20.), view);
    wait(500, view);
    assert_eq!(labels(view).len(), 10);
    for count in [15, 20, 22] {
        scroll(gpui::px(-2000.), view);
        wait(500, view);
        assert_eq!(labels(view).len(), count);
    }
    assert!(nodes("Label", view).iter().any(|n| n["label"] == "All 22"));
}

#[gpui::test]
fn listbox_assignee_skips_away_teammates_and_returns_focus_after_selection(
    cx: &mut TestAppContext,
) {
    let view = mount("behaviors/listbox-assignee", cx);
    press("tab", view);
    assert_eq!(focused(view)["label"], "Assignee, Maya");
    complete_key("enter", view);
    assert!(
        nodes("ListBox", view)
            .iter()
            .any(|list| list["label"] == "Teammates")
    );
    assert_eq!(focused(view)["label"], "Maya");
    for name in ["Mateo", "Elena", "Ben"] {
        press("up", view);
        assert_eq!(focused(view)["label"], name);
    }
    press("enter", view);
    next_frame(view);
    assert!(!is_open(view));
    assert_eq!(focused(view)["label"], "Assignee, Ben");

    complete_key("enter", view);
    assert_eq!(focused(view)["label"], "Ben");
    press("e l", view);
    assert_eq!(focused(view)["label"], "Elena");
    press("space", view);
    next_frame(view);
    assert!(!is_open(view));
    assert_eq!(focused(view)["label"], "Assignee, Elena");

    complete_key("enter", view);
    assert_eq!(focused(view)["label"], "Elena");
    assert!(
        nodes("ListBoxOption", view)
            .iter()
            .any(|row| { row["label"] == "Elena" && row["selected"] == true })
    );
    press("enter", view);
    next_frame(view);
    assert!(!is_open(view));
    assert_eq!(focused(view)["label"], "Assignee, Elena");

    complete_key("enter", view);
    click("assignee-chidi", view);
    assert!(is_open(view));
    assert!(
        nodes("ListBoxOption", view)
            .iter()
            .any(|row| { row["label"] == "Elena" && row["selected"] == true })
    );
    press("escape", view);
    next_frame(view);
    assert_eq!(focused(view)["label"], "Assignee, Elena");

    complete_key("enter", view);
    click("assignee-amara", view);
    next_frame(view);
    assert!(!is_open(view));
    assert_eq!(focused(view)["label"], "Assignee, Amara");
}

fn listbox_demo_is_selected(view: &mut VisualTestContext, label: &str) -> bool {
    nodes("ListBoxOption", view)
        .iter()
        .any(|option| option["label"] == label && option["selected"] == true)
}

#[gpui::test]
fn listbox_fruit_pointer_changes_enter_target_and_retains_selection(cx: &mut TestAppContext) {
    let view = mount("behaviors/listbox", cx);
    press("tab", view);
    assert_eq!(focused(view)["label"], "Fruit");
    assert_eq!(nodes("ComboBox", view)[0]["expanded"], true);
    press("up", view);
    next_frame(view);
    let viewport = view.debug_bounds("picker-results").unwrap();
    assert!(view.debug_bounds("listbox-Plum").unwrap().bottom() <= viewport.bottom());
    press("down", view);
    next_frame(view);
    assert!(view.debug_bounds("listbox-Apple").unwrap().top() >= viewport.top());
    let banana = view.debug_bounds("listbox-Banana").unwrap().center();
    view.simulate_mouse_move(banana, None, Modifiers::none());
    view.run_until_parked();
    press("enter down", view);
    assert_eq!(LOGGED.take(), ["Chose Banana"]);
    assert!(listbox_demo_is_selected(view, "Banana"));

    click("listbox-Apple", view);
    assert_eq!(focused(view)["label"], "Fruit");
    assert_eq!(LOGGED.take(), ["Chose Apple"]);
    assert!(listbox_demo_is_selected(view, "Apple"));
    assert!(!listbox_demo_is_selected(view, "Banana"));
}

#[gpui::test]
fn listbox_commands_keyboard_highlights_across_groups_and_runs_the_command(
    cx: &mut TestAppContext,
) {
    let view = mount("behaviors/listbox-commands", cx);
    press("tab", view);
    assert_eq!(focused(view)["label"], "Search commands");
    assert!(listbox_demo_is_selected(view, "New Note"));
    press("down down", view);
    assert!(listbox_demo_is_selected(view, "New Reminder"));
    press("down", view);
    assert!(!listbox_demo_is_selected(view, "New Reminder"));
    assert!(listbox_demo_is_selected(view, "Home"));
    press("enter", view);
    assert_eq!(LOGGED.take(), ["Ran Home"]);
    assert_eq!(focused(view)["label"], "Search commands");
    press("down down down down down down down", view);
    next_frame(view);
    assert!(listbox_demo_is_selected(view, "Sign Out"));
    let viewport = view.debug_bounds("picker-results").unwrap();
    let last = view.debug_bounds("listbox-sign-out").unwrap();
    assert!(
        last.bottom() <= viewport.bottom(),
        "{last:?} vs {viewport:?}"
    );
    press("down", view);
    next_frame(view);
    assert!(listbox_demo_is_selected(view, "New Note"));
    assert!(view.debug_bounds("listbox-new-note").unwrap().top() >= viewport.top() + gpui::px(28.));
    view.simulate_input("no matches");
    view.run_until_parked();
    assert!(nodes("ListBoxOption", view).is_empty());
    press("enter", view);
    assert!(LOGGED.take().is_empty());
}

#[gpui::test]
fn listbox_emoji_search_toggles_the_seeded_reaction_and_adds_another(cx: &mut TestAppContext) {
    let view = mount("behaviors/listbox-emoji", cx);
    let reaction = |view: &mut VisualTestContext, label: &str| {
        nodes("ListItem", view)
            .iter()
            .any(|reaction| reaction["label"] == label)
    };
    assert!(reaction(view, "🎂 3"));
    assert!(reaction(view, "🙌 1"));
    press("tab", view);
    assert_eq!(focused(view)["label"], "Search emoji");
    view.simulate_input("birthday cake");
    view.run_until_parked();
    assert!(listbox_demo_is_selected(view, "Birthday Cake"));
    click("listbox-🎂", view);
    assert_eq!(focused(view)["label"], "Search emoji");
    assert!(!listbox_demo_is_selected(view, "Birthday Cake"));
    assert!(reaction(view, "🎂 2"));
    assert!(!reaction(view, "🎂 3"));

    press("home shift-end", view);
    view.simulate_input("rocket");
    view.run_until_parked();
    press("enter", view);
    assert!(listbox_demo_is_selected(view, "Rocket"));
    assert!(reaction(view, "🚀 1"));
    assert!(reaction(view, "🙌 1"));
}

#[gpui::test]
fn listbox_all_reactions_keep_the_search_results_in_reach(cx: &mut TestAppContext) {
    let view = mount("behaviors/listbox-emoji", cx);
    press("tab", view);
    let top = view.debug_bounds("picker-results").unwrap().top();
    for option in nodes("ListBoxOption", view) {
        press("down", view);
        if option["selected"] != true {
            press("enter", view);
        }
    }
    next_frame(view);
    assert_eq!(nodes("ListItem", view).len(), 24);
    assert!(
        nodes("ListBoxOption", view)
            .iter()
            .all(|option| option["selected"] == true)
    );
    let after = view.debug_bounds("picker-results").unwrap();
    assert!(after.top() <= top + gpui::px(30.), "{top:?} to {after:?}");
}

fn contacts_status(view: &mut VisualTestContext, name: &str) {
    assert!(
        nodes("Status", view)
            .iter()
            .any(|status| status["label"] == name)
    );
}

#[gpui::test]
fn virtualizer_contacts_highlights_separately_from_pointer_and_keyboard_selection(
    cx: &mut TestAppContext,
) {
    let view = mount("behaviors/virtualizer-contacts", cx);
    contacts_status(view, "10,000 people");
    let list = view.debug_bounds("virtual-workbench").unwrap();
    let heading = gpui::point(list.center().x, list.top() + gpui::px(12.));
    view.simulate_click(heading, Modifiers::none());
    view.run_until_parked();
    assert_eq!(focused(view)["label"], "Contacts");
    assert!(
        nodes("ListBoxOption", view)
            .iter()
            .all(|row| row["selected"] != true)
    );
    click("contact-Ada Ashbrook", view);
    contacts_status(view, "Ada Ashbrook");
    assert!(listbox_demo_is_selected(view, "Ada Ashbrook"));

    press("b", view);
    next_frame(view);
    contacts_status(view, "Ada Ashbrook");
    press("enter", view);
    contacts_status(view, "Bea Ashbrook");
    assert!(listbox_demo_is_selected(view, "Bea Ashbrook"));
    press("up space", view);
    contacts_status(view, "Asher Thornwood");
    assert!(listbox_demo_is_selected(view, "Asher Thornwood"));
}

#[gpui::test]
fn virtualizer_contacts_letter_rail_jumps_and_list_home_returns_to_the_start(
    cx: &mut TestAppContext,
) {
    let view = mount("behaviors/virtualizer-contacts", cx);
    assert!(
        nodes("Toolbar", view)
            .iter()
            .any(|rail| rail["label"] == "Jump to letter")
    );
    press("tab tab", view);
    assert_eq!(focused(view)["label"], "Jump to A");
    press("end", view);
    assert_eq!(focused(view)["label"], "Jump to Z");
    complete_key("enter", view);
    next_frame(view);
    wait(110, view);
    contacts_status(view, "300 contacts under Z");
    contacts_status(view, "10,000 people");
    press("shift-tab", view);
    assert_eq!(focused(view)["label"], "Contacts");
    press("enter", view);
    let first_z = nodes("ListBoxOption", view)
        .into_iter()
        .find(|option| option["selected"] == true)
        .expect("first Z contact selected");
    assert_eq!(first_z["label"], "Zara Ashbrook");

    press("end enter", view);
    next_frame(view);
    let last = nodes("ListBoxOption", view)
        .into_iter()
        .find(|option| option["selected"] == true)
        .expect("last contact selected");
    assert_eq!(last["label"], "Zoe Thornwood");
    assert_eq!(last["position_in_set"], 10_000);
    assert_eq!(last["size_of_set"], 10_000);
    press("home enter", view);
    next_frame(view);
    contacts_status(view, "Ada Ashbrook");
}

#[gpui::test]
fn virtualizer_contacts_page_counts_people_and_a_captured_rail_drag_crosses_the_list(
    cx: &mut TestAppContext,
) {
    let view = mount("behaviors/virtualizer-contacts", cx);
    press("tab b pageup enter", view);
    contacts_status(view, "Asher Thornley");
    press("pagedown ctrl-end right enter", view);
    contacts_status(view, "Bea Ashbrook");
    let a = view.debug_bounds("jump-A").unwrap().center();
    let z = view.debug_bounds("jump-Z").unwrap().center();
    let outside = gpui::point(z.x - gpui::px(100.), z.y + gpui::px(6.));
    view.simulate_mouse_down(a, gpui::MouseButton::Left, Modifiers::none());
    view.run_until_parked();
    view.simulate_mouse_move(outside, Some(gpui::MouseButton::Left), Modifiers::none());
    view.run_until_parked();
    view.simulate_mouse_up(outside, gpui::MouseButton::Left, Modifiers::none());
    next_frame(view);
    wait(110, view);
    contacts_status(view, "300 contacts under Z");
    contacts_status(view, "Bea Ashbrook");
    press("enter", view);
    contacts_status(view, "Zara Ashbrook");
}

#[gpui::test]
fn virtualizer_contacts_initial_focus_uses_the_viewport_then_keeps_the_active_row(
    cx: &mut TestAppContext,
) {
    let view = mount("behaviors/virtualizer-contacts", cx);
    let list = view.debug_bounds("virtual-workbench").unwrap();
    let scroll = |delta, view: &mut VisualTestContext| {
        view.simulate_event(gpui::ScrollEvent {
            position: list.center(),
            delta: gpui::ScrollDelta::Pixels(gpui::point(gpui::px(0.), gpui::px(delta))),
            modifiers: Modifiers::default(),
            touch_phase: gpui::TouchPhase::Moved,
            source: gpui::ScrollSource::Pointer,
        });
        next_frame(view);
    };
    scroll(-24028., view);
    press("tab enter", view);
    contacts_status(view, "Bea Ashbrook");
    scroll(24028., view);
    assert!(view.debug_bounds("contact-Ada Ashbrook").is_some());
    assert!(view.debug_bounds("contact-Bea Ashbrook").is_some());
    assert!(view.debug_bounds("contact-Asher Thornwood").is_none());
    press("down enter", view);
    contacts_status(view, "Bea Ashby");
}

#[gpui::test]
fn virtualizer_jump_reserves_header_space_and_pages_to_the_loaded_limit(cx: &mut TestAppContext) {
    let view = mount("behaviors/virtualizer-jump", cx);
    let header = view
        .debug_bounds("jump-count")
        .expect("pinned contact count");
    let viewport = view.debug_bounds("jump-viewport").unwrap();
    assert_eq!(header.top(), viewport.top());
    assert_eq!(header.size.height, gpui::px(32.));
    assert_eq!(
        view.debug_bounds("jump-row-1").unwrap().top(),
        header.bottom()
    );
    press("tab tab", view);
    complete_key("enter", view);
    next_frame(view);
    let middle = view.debug_bounds("jump-row-50").expect("centered row");
    click("jump-count", view);
    assert_eq!(focused(view)["label"], "Center 50");
    assert_eq!(
        middle.center().y,
        (header.bottom() + viewport.bottom()) / 2.
    );
    press("tab", view);
    complete_key("enter", view);
    next_frame(view);
    assert_eq!(
        view.debug_bounds("jump-row-80").unwrap().bottom(),
        viewport.bottom()
    );
    press("tab", view);
    for (last, total) in [(100, 200), (200, 300), (300, 300)] {
        complete_key("enter", view);
        next_frame(view);
        let label = format!("Tomasz {last}");
        let rows = nodes("ListItem", view);
        let row = rows
            .iter()
            .find(|item| item["label"] == label)
            .expect("last loaded contact");
        assert_eq!(row["size_of_set"], total);
        assert_eq!(row["position_in_set"], last);
        assert_eq!(view.debug_bounds("jump-count").unwrap(), header);
    }
}

#[gpui::test]
fn virtualizer_jump_keeps_a_clicked_row_mounted_without_extra_tab_stops(cx: &mut TestAppContext) {
    let view = mount("behaviors/virtualizer-jump", cx);
    click("jump-row-2", view);
    assert_eq!(focused(view)["label"], "Inès 2");
    let list = view.debug_bounds("jump-viewport").unwrap();
    let position = view.debug_bounds("jump-count").unwrap().center();
    view.simulate_event(gpui::ScrollEvent {
        position,
        delta: gpui::ScrollDelta::Pixels(gpui::point(gpui::px(0.), gpui::px(-1500.))),
        modifiers: Modifiers::default(),
        touch_phase: gpui::TouchPhase::Moved,
        source: gpui::ScrollSource::Pointer,
    });
    next_frame(view);
    assert!(view.debug_bounds("jump-row-1").is_none());
    assert_eq!(focused(view)["label"], "Inès 2");
    assert!(view.debug_bounds("jump-row-2").unwrap().bottom() < list.top());
    press("tab", view);
    assert_eq!(focused(view)["label"], "First");
    complete_key("enter", view);
    next_frame(view);
    assert_eq!(
        view.debug_bounds("jump-row-1").unwrap().top(),
        view.debug_bounds("jump-count").unwrap().bottom()
    );
}

fn tree_nav_page(view: &mut VisualTestContext, title: &str) {
    assert!(
        nodes("Heading", view)
            .iter()
            .any(|heading| heading["label"] == title)
    );
}

#[gpui::test]
fn tree_nav_pager_reopens_collapsed_ancestors_without_losing_the_current_page(
    cx: &mut TestAppContext,
) {
    let view = mount("behaviors/tree-nav", cx);
    assert!(
        nodes("Navigation", view)
            .iter()
            .any(|nav| nav["label"] == "Docs")
    );
    assert!(
        nodes("Article", view)
            .iter()
            .any(|page| page["label"] == "Page")
    );
    tree_nav_page(view, "Installation");
    assert!(
        nodes("Paragraph", view)
            .iter()
            .any(|p| p["label"] == "Install the tools and check that everything runs.")
    );
    assert!(
        nodes("Button", view)
            .iter()
            .any(|pager| pager["label"] == "Next Your First Site")
    );

    click("doc-guides", view);
    click("doc-content", view);
    click("doc-images", view);
    tree_nav_page(view, "Images");
    click("doc-guides", view);
    tree_nav_page(view, "Images");
    assert!(view.debug_bounds("doc-images").is_none());
    assert!(
        nodes("Button", view)
            .iter()
            .any(|section| { section["label"] == "Guides" && section["expanded"] == false })
    );

    click("doc-previous", view);
    tree_nav_page(view, "Pages");
    assert!(view.debug_bounds("doc-content").is_some());
    assert!(
        nodes("Link", view)
            .iter()
            .any(|link| link["label"] == "Images")
    );
    assert!(
        nodes("Button", view).iter().any(|section| {
            section["label"] == "Writing Content" && section["expanded"] == true
        })
    );
}

#[gpui::test]
fn tree_nav_keyboard_links_and_pager_skip_disabled_pages(cx: &mut TestAppContext) {
    let view = mount("behaviors/tree-nav", cx);
    press("tab", view);
    assert_eq!(focused(view)["label"], "Getting Started");
    press("tab", view);
    assert_eq!(focused(view)["label"], "Introduction");
    complete_key("enter", view);
    tree_nav_page(view, "Introduction");
    assert!(
        nodes("Button", view)
            .iter()
            .any(|pager| pager["label"] == "Previous")
    );
    click("doc-previous", view);
    tree_nav_page(view, "Introduction");

    click("doc-reference", view);
    click("doc-commands", view);
    tree_nav_page(view, "Commands");
    click("doc-plugins", view);
    tree_nav_page(view, "Commands");
    assert!(
        nodes("Button", view)
            .iter()
            .any(|pager| pager["label"] == "Next Help")
    );
    click("doc-next", view);
    tree_nav_page(view, "Help");
    assert!(
        nodes("Button", view)
            .iter()
            .any(|pager| pager["label"] == "Next")
    );
    click("doc-next", view);
    tree_nav_page(view, "Help");
    assert_eq!(focused(view)["label"], "Next");
    complete_key("enter", view);
    tree_nav_page(view, "Help");
    press("shift-tab", view);
    for title in [
        "Commands",
        "Settings",
        "Publishing",
        "Themes",
        "Images",
        "Pages",
        "Your First Site",
        "Installation",
        "Introduction",
    ] {
        complete_key("enter", view);
        tree_nav_page(view, title);
    }
    assert_eq!(focused(view)["label"], "Previous");
    complete_key("enter", view);
    tree_nav_page(view, "Introduction");
}

fn explorer_details(view: &mut VisualTestContext, name: &str, details: &[&str]) {
    assert!(
        nodes("Heading", view)
            .iter()
            .any(|heading| heading["label"] == name)
    );
    let labels = nodes("Label", view);
    for expected in details {
        assert!(
            labels.iter().any(|label| label["label"] == *expected),
            "no detail named {expected}"
        );
    }
}

#[gpui::test]
fn tree_explorer_navigation_does_not_change_the_selected_details(cx: &mut TestAppContext) {
    let view = mount("behaviors/tree-explorer", cx);
    assert!(
        nodes("Tree", view)
            .iter()
            .any(|tree| tree["label"] == "Files")
    );
    assert!(
        nodes("Region", view)
            .iter()
            .any(|region| region["label"] == "Details")
    );
    let date_details = ["website / src / lib", "Kind Code", "Size 1.8 KB"];
    explorer_details(view, "date.ts", &date_details);

    press("tab", view);
    assert_eq!(focused(view)["label"], "date.ts");
    assert_eq!(focused(view)["selected"], true);
    press("left", view);
    assert_eq!(focused(view)["label"], "lib");
    assert_eq!(focused(view)["selected"], false);
    press("left", view);
    assert_eq!(focused(view)["expanded"], false);
    assert!(view.debug_bounds("explorer-src/lib/date.ts").is_none());
    explorer_details(view, "date.ts", &date_details);

    press("right", view);
    assert_eq!(focused(view)["label"], "lib");
    assert_eq!(focused(view)["expanded"], true);
    press("right", view);
    assert_eq!(focused(view)["label"], "date.ts");
    press("left enter", view);
    assert_eq!(focused(view)["selected"], true);
    explorer_details(
        view,
        "lib",
        &["website / src", "Kind Folder", "Contents 2 files"],
    );
}

#[gpui::test]
fn tree_explorer_expands_siblings_and_can_focus_and_select_an_empty_folder(
    cx: &mut TestAppContext,
) {
    let view = mount("behaviors/tree-explorer", cx);
    press("tab left *", view);
    assert_eq!(focused(view)["label"], "lib");
    assert!(
        view.debug_bounds("explorer-src/components/header.tsx")
            .is_some()
    );
    assert!(view.debug_bounds("explorer-src/pages/menu.tsx").is_some());
    press("c o m", view);
    assert_eq!(focused(view)["label"], "components");
    explorer_details(view, "date.ts", &["Kind Code"]);
    wait(1100, view);
    press("d r", view);
    assert_eq!(focused(view)["label"], "drafts");
    press("right", view);
    assert_eq!(focused(view)["label"], "drafts");
    wait(1100, view);
    press("space", view);
    assert_eq!(focused(view)["selected"], true);
    explorer_details(
        view,
        "drafts",
        &["website", "Kind Folder", "Contents Empty"],
    );
}

#[gpui::test]
fn tree_explorer_file_metadata_and_positions_use_the_visible_branch(cx: &mut TestAppContext) {
    let view = mount("behaviors/tree-explorer", cx);
    click("explorer-public", view);
    explorer_details(view, "public", &["Contents 3 files"]);
    click("explorer-public/photos", view);
    click("explorer-public/photos/cake.jpg", view);
    explorer_details(
        view,
        "cake.jpg",
        &["website / public / photos", "Kind Photo", "Size 236 KB"],
    );
    let photo = focused(view);
    assert_eq!(photo["label"], "cake.jpg");
    assert_eq!(photo["level"], 3);
    assert_eq!(photo["position_in_set"], 2);
    assert_eq!(photo["size_of_set"], 2);
    press("ctrl-left ctrl-home", view);
    assert_eq!(focused(view)["label"], "cake.jpg");
    click("explorer-src", view);
    explorer_details(view, "src", &["Contents 6 files"]);
    assert!(view.debug_bounds("explorer-src/lib").is_none());
}

#[gpui::test]
fn tree_replies_keyboard_opens_seeds_and_caps_nested_indentation(cx: &mut TestAppContext) {
    let view = mount("behaviors/tree-replies", cx);
    assert!(
        nodes("Region", view)
            .iter()
            .any(|region| region["label"] == "Comments")
    );
    assert!(
        nodes("Article", view)
            .iter()
            .any(|comment| comment["label"] == "Maya, 3 hours ago")
    );
    assert!(
        nodes("Group", view)
            .iter()
            .any(|group| group["label"] == "Replies to Leo")
    );
    assert!(view.debug_bounds("comment-school").is_none());
    press("tab tab tab", view);
    assert_eq!(focused(view)["label"], "Show 2 Replies");
    assert_eq!(focused(view)["expanded"], false);
    complete_key("enter", view);
    assert_eq!(focused(view)["label"], "Hide Replies");
    assert_eq!(focused(view)["expanded"], true);

    let seeds = view.debug_bounds("comment-seeds").unwrap();
    let school = view.debug_bounds("comment-school").unwrap();
    let plenty = view.debug_bounds("comment-plenty").unwrap();
    assert_eq!(school.left(), seeds.left());
    assert_eq!(plenty.left(), seeds.left());
    assert!(plenty.top() > school.top());
    let times = nodes("Label", view);
    for reply in ["to Maya, 1 hour ago", "to Ana, 45 minutes ago"] {
        assert!(times.iter().any(|node| node["label"] == reply));
    }
}

#[gpui::test]
fn tree_replies_parent_line_counts_all_descendants_and_retains_nested_folds(
    cx: &mut TestAppContext,
) {
    let view = mount("behaviors/tree-replies", cx);
    click("toggle-seeds", view);
    click("toggle-school", view);
    assert!(view.debug_bounds("comment-plenty").is_none());
    assert!(
        nodes("Button", view)
            .iter()
            .any(|button| button["label"] == "Show 1 Reply")
    );

    click("line-sunflowers", view);
    assert!(view.debug_bounds("comment-seeds").is_none());
    assert!(view.debug_bounds("comment-north").is_none());
    assert!(
        nodes("Button", view)
            .iter()
            .any(|button| button["label"] == "Show 5 Replies")
    );
    assert!(view.debug_bounds("comment-saturday").is_some());

    click("toggle-sunflowers", view);
    assert!(view.debug_bounds("comment-school").is_some());
    assert!(view.debug_bounds("comment-north").is_some());
    assert!(view.debug_bounds("comment-plenty").is_none());
    click("toggle-herbs", view);
    assert!(view.debug_bounds("comment-saturday").is_none());
    assert!(view.debug_bounds("comment-school").is_some());
    click("toggle-school", view);
    assert!(view.debug_bounds("comment-plenty").is_some());
}

fn tree_demo_has_label(view: &mut VisualTestContext, label: &str) -> bool {
    nodes("Label", view)
        .iter()
        .any(|node| node["label"] == label)
}

#[gpui::test]
fn tree_outline_reports_sibling_positions_and_empty_branches(cx: &mut TestAppContext) {
    let view = mount("behaviors/tree-outline", cx);
    for label in [
        "▸ Basics",
        "Level 1, 1 of 3",
        "Level 2, 1 of 2 in Basics",
        "Level 2, 2 of 2 in Basics",
        "Level 2, 1 of 1 in Layout",
        "▸ Extras",
        "Level 1, 3 of 3",
        "6 sections, no appendix yet",
    ] {
        assert!(tree_demo_has_label(view, label), "missing label {label}");
    }
}

#[gpui::test]
fn tree_flat_recalculates_visible_row_notes_and_skips_inert_items_on_tab(cx: &mut TestAppContext) {
    let view = mount("behaviors/tree-flat", cx);
    click("tree-flat-old-setup", view);
    assert!(LOGGED.take().is_empty());
    assert!(tree_demo_has_label(view, "row 2, in start"));
    assert!(tree_demo_has_label(view, "row 3, in start"));
    assert!(
        nodes("Link", view)
            .iter()
            .all(|link| link["label"] != "Old setup")
    );
    press("tab", view);
    assert_eq!(focused(view)["label"], "Getting started");
    assert_eq!(focused(view)["expanded"], true);
    press("tab", view);
    assert_eq!(focused(view)["label"], "Install");
    complete_key("enter", view);
    assert_eq!(LOGGED.take(), ["#install"]);
    press("tab", view);
    assert_eq!(focused(view)["label"], "Guides");
    assert_eq!(focused(view)["expanded"], false);
    complete_key("enter", view);
    assert_eq!(focused(view)["expanded"], true);
    assert!(tree_demo_has_label(view, "row 5, in guides"));

    press("shift-tab shift-tab", view);
    complete_key("enter", view);
    assert_eq!(focused(view)["label"], "Getting started");
    assert_eq!(focused(view)["expanded"], false);
    assert!(!tree_demo_has_label(view, "row 2, in start"));
    assert!(tree_demo_has_label(view, "row 3, in guides"));
    assert!(
        nodes("Link", view)
            .iter()
            .any(|link| link["label"] == "Theming")
    );
    click("tree-flat-theming", view);
    assert_eq!(LOGGED.take(), ["#theming"]);
}

#[gpui::test]
fn tree_expand_all_reveals_nested_files_and_reopen_keeps_the_pick(cx: &mut TestAppContext) {
    let view = mount("behaviors/tree-expand", cx);
    assert!(view.debug_bounds("expand-src/lib/date.ts").is_none());
    assert!(view.debug_bounds("expand-docs/intro.md").is_none());
    for label in ["3 files", "2 files", "1 file"] {
        assert!(tree_demo_has_label(view, label));
    }
    press("tab", view);
    assert_eq!(focused(view)["label"], "Expand All");
    complete_key("enter", view);
    assert!(view.debug_bounds("expand-docs/intro.md").is_some());
    click("expand-src/lib/date.ts", view);
    assert_eq!(LOGGED.take(), ["src / lib / date.ts"]);
    click("expand-src/lib", view);
    assert!(view.debug_bounds("expand-src/lib/date.ts").is_none());
    click("expand-src/lib", view);
    let picked = view.debug_bounds("picked-file").unwrap();
    let date = view.debug_bounds("expand-src/lib/date.ts").unwrap();
    assert!(date.contains(&picked.center()));
    assert!(LOGGED.take().is_empty());
}

#[gpui::test]
fn tree_paths_live_multiline_editor_builds_folders_and_file_basenames(cx: &mut TestAppContext) {
    let view = mount("behaviors/tree-paths", cx);
    assert!(view.debug_bounds("folder-assets").is_some());
    assert!(view.debug_bounds("path-src/lib/util.ts").is_some());
    press("tab", view);
    assert_eq!(focused(view)["label"], "Paths");
    assert_eq!(
        focused(view)["value"],
        "src/index.ts\nsrc/lib/util.ts\nREADME.md\nassets/"
    );
    press("down down down end enter", view);
    view.simulate_input("notes/");
    press("enter", view);
    view.simulate_input("notes/changelog.md");
    view.run_until_parked();
    let folder = view.debug_bounds("folder-notes").unwrap();
    let readme = view.debug_bounds("path-README.md").unwrap();
    assert!(folder.top() < readme.top());
    assert!(view.debug_bounds("folder-README.md").is_none());
    assert!(view.debug_bounds("path-notes/changelog.md").is_some());
    assert!(tree_demo_has_label(view, "changelog.md"));
    assert!(view.debug_bounds("path-src/lib/util.ts").is_some());
}

fn catalog_filter_products(view: &mut VisualTestContext, count: &str, product: &str) {
    assert!(tree_demo_has_label(view, count));
    assert!(
        nodes("ListItem", view)
            .iter()
            .any(|row| row["label"] == product)
    );
}

#[gpui::test]
fn tree_check_filters_promotes_full_branches_and_recovers_focus_when_chips_disappear(
    cx: &mut TestAppContext,
) {
    let view = mount("behaviors/tree-check-filters", cx);
    assert!(
        nodes("Group", view)
            .iter()
            .any(|group| group["label"] == "Category")
    );
    let checked = |view: &mut VisualTestContext, name: &str, expected: &str| {
        let rows = nodes("CheckBox", view);
        assert_eq!(rows.len(), 9);
        assert_eq!(
            rows.iter().find(|row| row["label"] == name).unwrap()["toggled"],
            expected
        );
    };
    let tab_to = |view: &mut VisualTestContext, label: &str| {
        for _ in 0..13 {
            press("tab", view);
            if focused(view)["label"] == label {
                return;
            }
        }
        panic!("{label} was unreachable by Tab");
    };

    catalog_filter_products(view, "5 products", "Linen Shirt, Tops, $38");
    checked(view, "Clothing", "Mixed");
    checked(view, "Tops", "True");
    checked(view, "Shoes", "True");
    checked(view, "Jackets", "False");
    assert!(view.debug_bounds("remove-tops").is_some());
    assert!(view.debug_bounds("remove-clothing").is_none());

    click("filter-jackets", view);
    catalog_filter_products(view, "6 products", "Rain Jacket, Jackets, $96");
    checked(view, "Clothing", "True");
    assert!(view.debug_bounds("remove-tops").is_none());
    tab_to(view, "Remove Clothing");
    complete_key("enter", view);
    next_frame(view);
    assert_eq!(focused(view)["label"], "Clothing");
    checked(view, "Clothing", "False");
    catalog_filter_products(view, "3 products", "Ankle Boots, Boots, $120");

    tab_to(view, "Clear All");
    complete_key("enter", view);
    next_frame(view);
    assert_eq!(focused(view)["label"], "Clothing");
    assert!(view.debug_bounds("clear-all").is_none());
    assert_eq!(nodes("ListItem", view).len(), 8);
    catalog_filter_products(view, "8 products", "Market Tote, Totes, $28");

    click("filter-jackets", view);
    checked(view, "Clothing", "Mixed");
    checked(view, "Jackets", "True");
    assert_eq!(nodes("ListItem", view).len(), 1);
    catalog_filter_products(view, "1 product", "Rain Jacket, Jackets, $96");
}

#[gpui::test]
fn tree_check_filters_removing_shoes_returns_to_its_box_and_space_checks_the_branch(
    cx: &mut TestAppContext,
) {
    let view = mount("behaviors/tree-check-filters", cx);
    for _ in 0..11 {
        press("tab", view);
    }
    assert_eq!(focused(view)["label"], "Remove Shoes");
    complete_key("space", view);
    next_frame(view);
    assert_eq!(focused(view)["label"], "Shoes");
    assert_eq!(focused(view)["toggled"], "False");
    assert_eq!(nodes("ListItem", view).len(), 2);
    catalog_filter_products(view, "2 products", "Striped Tee, Tops, $22");
    complete_key("space", view);
    assert_eq!(focused(view)["toggled"], "True");
    assert_eq!(nodes("ListItem", view).len(), 5);
    catalog_filter_products(view, "5 products", "Canvas Sneakers, Sneakers, $64");
    assert!(view.debug_bounds("remove-shoes").is_some());
}

fn assert_tree_check_state(view: &mut VisualTestContext, role: &str, name: &str, state: &str) {
    let matches = nodes(role, view);
    let row = matches
        .iter()
        .find(|row| row["label"] == name)
        .unwrap_or_else(|| panic!("missing {role} {name}"));
    assert_eq!(row["toggled"], state, "{name}");
}

#[gpui::test]
fn tree_check_strategies_keeps_locked_children_and_switches_reporting(cx: &mut TestAppContext) {
    let view = mount("behaviors/tree-check-strategies", cx);
    assert!(
        nodes("Group", view)
            .iter()
            .any(|group| group["label"] == "Backup")
    );
    assert!(
        nodes("RadioGroup", view)
            .iter()
            .any(|group| group["label"] == "Strategy")
    );
    for (label, state) in [
        ("Leaf", "True"),
        ("Trunk", "False"),
        ("Branch", "False"),
        ("Independent", "False"),
    ] {
        assert_tree_check_state(view, "RadioButton", label, state);
    }
    for name in ["Photos", "beach.jpg", "city.jpg", "locked.jpg", "notes.txt"] {
        assert_tree_check_state(view, "CheckBox", name, "False");
    }

    click("check-photos", view);
    assert_eq!(LOGGED.take(), ["Value: beach.jpg, city.jpg"]);
    assert_tree_check_state(view, "CheckBox", "Photos", "Mixed");
    assert_tree_check_state(view, "CheckBox", "locked.jpg", "False");
    click("check-notes.txt", view);
    assert_eq!(LOGGED.take(), ["Value: beach.jpg, city.jpg, notes.txt"]);
    click("strategy-trunk", view);
    assert!(LOGGED.take().is_empty());
    click("check-locked.jpg", view);
    assert_eq!(LOGGED.take(), ["Value: beach.jpg, city.jpg, notes.txt"]);
    assert_tree_check_state(view, "CheckBox", "locked.jpg", "False");
    click("check-photos", view);
    assert_eq!(LOGGED.take(), ["Value: notes.txt"]);
    assert_tree_check_state(view, "CheckBox", "Photos", "False");
    click("strategy-branch", view);
    click("check-city.jpg", view);
    assert_eq!(LOGGED.take(), ["Value: city.jpg, notes.txt"]);
    click("strategy-independent", view);
    assert_tree_check_state(view, "RadioButton", "Independent", "True");
    assert_tree_check_state(view, "CheckBox", "city.jpg", "True");
    assert_tree_check_state(view, "CheckBox", "Photos", "False");
    assert!(LOGGED.take().is_empty());
    click("check-photos", view);
    assert_eq!(LOGGED.take(), ["Value: city.jpg, notes.txt, photos"]);
    assert_tree_check_state(view, "CheckBox", "Photos", "True");
    assert_tree_check_state(view, "CheckBox", "beach.jpg", "False");
}

#[gpui::test]
fn core_tree_checkboxes_reports_leaf_and_trunk_values_after_keyboard_activation(
    cx: &mut TestAppContext,
) {
    let view = mount("core/tree-checkboxes", cx);
    assert!(
        nodes("Group", view)
            .iter()
            .any(|group| group["label"] == "Files")
    );
    assert_tree_check_state(view, "RadioButton", "Leaf", "True");
    assert_tree_check_state(view, "CheckBox", "src", "False");
    for _ in 0..6 {
        press("tab", view);
        if focused(view)["label"] == "src" {
            break;
        }
    }
    assert_eq!(focused(view)["label"], "src");
    complete_key("space", view);
    assert_eq!(LOGGED.take(), ["Value: src/index.ts, src/util.ts"]);
    assert_tree_check_state(view, "CheckBox", "src", "True");

    click("strategy-trunk", view);
    assert_tree_check_state(view, "RadioButton", "Trunk", "True");
    assert_tree_check_state(view, "CheckBox", "index.ts", "True");
    assert!(LOGGED.take().is_empty());
    click("check-src", view);
    assert_eq!(LOGGED.take(), ["Value: none"]);
    click("check-src", view);
    assert_eq!(LOGGED.take(), ["Value: src"]);
    assert_tree_check_state(view, "CheckBox", "util.ts", "True");
    assert_tree_check_state(view, "CheckBox", "README.md", "False");
}

#[gpui::test]
fn tree_check_access_keeps_required_permission_when_a_group_is_cleared(cx: &mut TestAppContext) {
    let view = mount("behaviors/tree-check-access", cx);
    assert!(
        nodes("Group", view)
            .iter()
            .any(|group| group["label"] == "Editor permissions")
    );
    assert_eq!(nodes("CheckBox", view).len(), 13);
    assert!(tree_demo_has_label(view, "4 of 9 permissions"));
    assert_tree_check_state(view, "CheckBox", "Editor", "Mixed");
    assert_tree_check_state(view, "CheckBox", "Pages", "Mixed");
    for name in ["Editor", "Pages", "View pages"] {
        press("tab", view);
        assert_eq!(focused(view)["label"], name);
    }
    complete_key("space", view);
    click("access-pages.view", view);
    assert!(tree_demo_has_label(view, "4 of 9 permissions"));
    assert_tree_check_state(view, "CheckBox", "View pages", "True");

    click("access-pages", view);
    assert!(tree_demo_has_label(view, "6 of 9 permissions"));
    assert_tree_check_state(view, "CheckBox", "Pages", "True");
    assert_eq!(focused(view)["label"], "Pages");
    complete_key("space", view);
    assert!(tree_demo_has_label(view, "3 of 9 permissions"));
    assert_tree_check_state(view, "CheckBox", "Pages", "Mixed");
    assert_tree_check_state(view, "CheckBox", "View pages", "True");
    assert_tree_check_state(view, "CheckBox", "Edit pages", "False");

    click("access-editor", view);
    assert!(tree_demo_has_label(view, "9 of 9 permissions"));
    complete_key("enter", view);
    assert!(tree_demo_has_label(view, "1 of 9 permissions"));
    assert_tree_check_state(view, "CheckBox", "Editor", "Mixed");
    assert_tree_check_state(view, "CheckBox", "View pages", "True");
}

#[gpui::test]
fn tree_check_backup_navigates_and_checks_without_expanding_and_reports_trunk_paths(
    cx: &mut TestAppContext,
) {
    let view = mount("behaviors/tree-check-backup", cx);
    assert!(
        nodes("Tree", view)
            .iter()
            .any(|tree| tree["label"] == "Folders to back up")
    );
    assert!(tree_demo_has_label(view, "35.6 GB"));
    assert!(tree_demo_has_label(view, "In 2 folders"));
    assert_tree_check_state(view, "TreeItem", "Photos", "Mixed");
    assert_tree_check_state(view, "TreeItem", "2024", "True");

    press("tab", view);
    assert_eq!(focused(view)["label"], "Documents");
    assert_eq!(focused(view)["expanded"], false);
    press("right right", view);
    assert_eq!(focused(view)["label"], "Work");
    assert_eq!(focused(view)["toggled"], "True");
    assert_eq!(focused(view)["expanded"], false);
    press("space", view);
    assert_eq!(focused(view)["expanded"], false);
    assert_eq!(focused(view)["toggled"], "False");
    assert_tree_check_state(view, "TreeItem", "Documents", "Mixed");
    assert!(tree_demo_has_label(view, "31.6 GB"));
    assert!(tree_demo_has_label(view, "In 3 folders"));
    press("enter", view);
    assert!(tree_demo_has_label(view, "35.6 GB"));

    click("back-up-now", view);
    assert_eq!(LOGGED.take(), ["Backing up documents, photos/2024"]);
    click("arrow-documents", view);
    assert!(view.debug_bounds("backup-documents/work").is_none());
    assert_tree_check_state(view, "TreeItem", "Documents", "True");
    click("backup-documents", view);
    assert_tree_check_state(view, "TreeItem", "Documents", "False");
    assert!(view.debug_bounds("backup-documents/work").is_none());
    assert!(tree_demo_has_label(view, "31.2 GB"));
    assert!(tree_demo_has_label(view, "In 1 folder"));

    click("backup-photos/2024", view);
    assert!(tree_demo_has_label(view, "0.0 GB"));
    assert!(tree_demo_has_label(view, "Nothing selected"));
    click("back-up-now", view);
    assert!(LOGGED.take().is_empty());
}

#[gpui::test]
fn tree_check_backup_returns_to_the_parent_and_counts_an_entire_checked_branch(
    cx: &mut TestAppContext,
) {
    let view = mount("behaviors/tree-check-backup", cx);
    press("tab down", view);
    assert_eq!(focused(view)["label"], "Photos");
    assert!(tree_demo_has_label(view, "57.9 GB"));
    press("right", view);
    assert_eq!(focused(view)["label"], "2023");
    press("left left", view);
    assert_eq!(focused(view)["label"], "Photos");
    assert_eq!(focused(view)["expanded"], false);
    assert_eq!(focused(view)["toggled"], "Mixed");
    complete_key("space", view);
    assert_eq!(focused(view)["expanded"], false);
    assert_eq!(focused(view)["toggled"], "True");
    assert!(tree_demo_has_label(view, "62.3 GB"));
    press("tab", view);
    assert_eq!(focused(view)["label"], "Back Up Now");
    complete_key("enter", view);
    assert_eq!(LOGGED.take(), ["Backing up documents, photos"]);
}

#[gpui::test]
fn filmstrip_scenes_timecodes_and_movement_follow_the_selected_frame(cx: &mut TestAppContext) {
    let view = mount("behaviors/virtualizer-frames", cx);
    let check = |index: usize, stamp: &str, scene: &str, view: &mut VisualTestContext| {
        next_frame(view);
        assert!(
            nodes("Image", view)
                .iter()
                .any(|node| node["label"] == format!("Frame at {stamp}, {scene}")),
            "{stamp} {scene}"
        );
        let rows = nodes("ListBoxOption", view);
        let mut selected = rows.iter().filter(|node| node["selected"] == true);
        let row = selected.next().expect("one selected frame");
        assert!(selected.next().is_none());
        assert_eq!(row["label"], stamp);
        assert_eq!(row["position_in_set"], index + 1);
        assert_eq!(row["size_of_set"], 5400);
    };
    check(0, "00:00", "First Light", view);
    press("tab enter tab enter", view);
    check(300, "05:00", "Harbor at Dawn", view);
    press("tab", view);
    assert_eq!(focused(view)["label"], "Frames");
    press("shift-right left down ctrl-right", view);
    check(309, "05:09", "Harbor at Dawn", view);
    let bounds = view.debug_bounds("virtual-workbench").unwrap();
    let page = ((bounds.size.width / gpui::px(104.)) as usize)
        .saturating_sub(1)
        .max(1);
    press("pagedown", view);
    check(
        309 + page,
        &format!("05:{:02}", 9 + page),
        "Harbor at Dawn",
        view,
    );
    press("pageup end right", view);
    check(5399, "1:29:59", "End Credits", view);
    press("shift-tab enter", view);
    check(5399, "1:29:59", "End Credits", view);
    press("tab home right shift-tab shift-tab enter", view);
    check(1, "00:01", "First Light", view);
}

#[gpui::test]
fn filmstrip_wheel_preserves_selection_and_a_click_selects_the_visible_frame(
    cx: &mut TestAppContext,
) {
    let view = mount("behaviors/virtualizer-frames", cx);
    let list = view.debug_bounds("virtual-workbench").unwrap();
    let scroll = |view: &mut VisualTestContext| {
        view.simulate_event(gpui::ScrollEvent {
            position: list.center(),
            delta: gpui::ScrollDelta::Pixels(gpui::point(gpui::px(0.), gpui::px(-10400.))),
            modifiers: Modifiers::default(),
            touch_phase: gpui::TouchPhase::Moved,
            source: gpui::ScrollSource::Pointer,
        });
        next_frame(view);
        next_frame(view);
    };
    scroll(view);
    assert!(view.debug_bounds("frame-0").is_some());
    assert!(view.debug_bounds("frame-50").is_none());
    click("frame-101", view);
    next_frame(view);
    assert_eq!(focused(view)["label"], "Frames");
    assert!(listbox_demo_is_selected(view, "01:41"));
    assert!(
        nodes("Image", view)
            .iter()
            .any(|node| node["label"] == "Frame at 01:41, First Light")
    );
    scroll(view);
    assert!(view.debug_bounds("frame-201").is_some());
    assert!(view.debug_bounds("frame-101").is_some());
    assert!(view.debug_bounds("frame-0").is_none());
}

#[gpui::test]
fn server_log_filter_returns_to_first_match_and_keeps_correct_times_and_counts(
    cx: &mut TestAppContext,
) {
    let view = mount("behaviors/virtualizer-logs", cx);
    assert_eq!(nodes("RadioGroup", view)[0]["label"], "Show");
    assert_eq!(nodes("List", view)[0]["label"], "Log lines");
    assert_eq!(nodes("CheckBox", view)[0]["label"], "Wrap Lines");
    let rows = nodes("ListItem", view);
    assert!(rows.iter().any(|row| row["size_of_set"] == 5000
        && row["label"] == "09:00:05 Info GET /cart/1001 200 in 29ms"));
    press("tab tab tab", view);
    assert_eq!(focused(view)["label"], "Server log");
    press("end", view);
    next_frame(view);
    assert!(
        nodes("ListItem", view)
            .iter()
            .any(|row| row["position_in_set"] == 5000
                && row["label"].as_str().unwrap().starts_with("14:33:17 "))
    );
    press("shift-tab shift-tab right", view);
    next_frame(view);
    let first = |view: &mut VisualTestContext| {
        nodes("ListItem", view)
            .into_iter()
            .find(|r| r["position_in_set"] == 1)
            .unwrap()
    };
    let warning = first(view);
    assert_eq!(
        warning["label"],
        "09:00:24 Warn Memory at 82% of the worker's limit."
    );
    assert_eq!(warning["size_of_set"], 442);
    press("right", view);
    next_frame(view);
    let error = first(view);
    assert!(
        error["label"]
            .as_str()
            .unwrap()
            .starts_with("09:01:17 Error Payment request failed")
    );
    assert_eq!(error["size_of_set"], 135);
    assert!(
        error["description"]
            .as_str()
            .unwrap()
            .contains("at charge (billing/payments.ts:203:11)")
    );
    press("tab", view);
    assert_eq!(focused(view)["label"], "Wrap Lines");
    complete_key("space", view);
    assert_eq!(nodes("CheckBox", view)[0]["toggled"], "False");
    next_frame(view);
    assert!(first(view)["description"].is_null());
    let row = view.debug_bounds("log-line-19").unwrap();
    assert_eq!(row.size.height, gpui::px(29.));
    assert_eq!(
        row.bottom(),
        view.debug_bounds("log-line-56").unwrap().top()
    );
    complete_key("space", view);
    next_frame(view);
    assert_eq!(first(view)["description"], error["description"]);
    assert!(view.debug_bounds("log-line-19").unwrap().size.height > row.size.height);
}

#[gpui::test]
fn server_log_rewrap_keeps_the_first_visible_line_below_the_fixed_header(cx: &mut TestAppContext) {
    let view = mount("behaviors/virtualizer-logs", cx);
    let header = view.debug_bounds("log-header").unwrap();
    press("tab tab tab pagedown", view);
    next_frame(view);
    // A 300px page crosses at most eleven 29px rows. GPUI selectors must be static.
    let selector = [
        "log-line-1",
        "log-line-2",
        "log-line-3",
        "log-line-4",
        "log-line-5",
        "log-line-6",
        "log-line-7",
        "log-line-8",
        "log-line-9",
        "log-line-10",
        "log-line-11",
    ]
    .into_iter()
    .find(|id| {
        view.debug_bounds(id)
            .is_some_and(|b| b.top() <= header.bottom() && b.bottom() > header.bottom())
    })
    .expect("scrolled into the log");
    press("shift-tab", view);
    complete_key("space", view);
    assert_eq!(nodes("CheckBox", view)[0]["toggled"], "False");
    next_frame(view);
    assert_eq!(view.debug_bounds(selector).unwrap().top(), header.bottom());
    complete_key("space", view);
    next_frame(view);
    assert_eq!(view.debug_bounds(selector).unwrap().top(), header.bottom());
    assert_eq!(view.debug_bounds("log-header").unwrap(), header);
}

#[gpui::test]
fn virtualizer_demo_ledger_keeps_a_live_count_outside_the_scrolling_rows(cx: &mut TestAppContext) {
    let view = mount("behaviors/virtualizer", cx);
    let check = |position: usize, label: &str, view: &mut VisualTestContext| {
        next_frame(view);
        let rows = nodes("ListItem", view);
        assert!(rows.len() < 30);
        assert!(rows.iter().any(|row| row["position_in_set"] == position
            && row["size_of_set"] == 10000
            && row["label"] == label));
        assert_eq!(
            nodes("Status", view)[0]["label"],
            format!("{} of 10,000 rows in the page", rows.len())
        );
    };
    check(1, "Entry 1 $0.00", view);
    let footer = view.debug_bounds("ledger-output").unwrap();
    let list = view.debug_bounds("ledger").unwrap();
    assert_eq!(list.bottom(), footer.top());
    assert_eq!(footer.bottom() - list.top(), gpui::px(256.));
    press("tab end", view);
    check(10000, "Entry 10000 $820.81", view);
    assert_eq!(view.debug_bounds("ledger-output").unwrap(), footer);
}

#[gpui::test]
fn virtualizer_demo_days_scroll_across_the_year(cx: &mut TestAppContext) {
    let view = mount("behaviors/virtualizer-horizontal", cx);
    let dates = |view: &mut VisualTestContext| {
        nodes("ListItem", view)
            .into_iter()
            .map(|row| row["label"].clone())
            .collect::<Vec<_>>()
    };
    assert!(dates(view).iter().any(|d| d == "Jan 1"));
    assert_eq!(
        view.debug_bounds("Days").unwrap().size.height,
        gpui::px(64.)
    );
    press("tab end", view);
    next_frame(view);
    assert!(dates(view).iter().any(|d| d == "Dec 31"));
    assert!(!dates(view).iter().any(|d| d == "Jan 1"));
}

#[gpui::test]
fn virtualizer_demo_notes_remeasure_and_follow_keys_after_reversing(cx: &mut TestAppContext) {
    let view = mount("behaviors/virtualizer-measure", cx);
    let position = |view: &mut VisualTestContext| {
        nodes("ListItem", view)
            .into_iter()
            .find(|row| row["label"] == "1. Moved the launch review to Thursday.")
            .unwrap()["position_in_set"]
            .clone()
    };
    assert_eq!(position(view), 1);
    assert_eq!(
        view.debug_bounds("Notes").unwrap().size.height,
        gpui::px(256.)
    );
    let before = view.debug_bounds("note-1").unwrap().size.height;
    press("tab tab enter", view);
    next_frame(view);
    assert!(view.debug_bounds("note-1").unwrap().size.height > before);
    press("shift-tab enter", view);
    next_frame(view);
    assert_eq!(position(view), 500);
    assert!(
        nodes("ListItem", view)
            .iter()
            .all(|row| row["size_of_set"] == 500)
    );
    press("tab tab home", view);
    next_frame(view);
    assert!(
        nodes("ListItem", view)
            .iter()
            .any(|row| row["position_in_set"] == 1
                && row["label"].as_str().unwrap().starts_with("500. "))
    );
}

#[gpui::test]
fn virtualizer_demo_find_steps_between_acme_invoices(cx: &mut TestAppContext) {
    let view = mount("behaviors/virtualizer-find", cx);
    let current = |view: &mut VisualTestContext| {
        gpui_ui_sdk::testing::settle(view);
        let rows = nodes("ListItem", view);
        let mut found = rows
            .iter()
            .filter(|row| row["description"] == "Current match");
        let row = found.next().expect("Acme match");
        assert!(found.next().is_none());
        assert_eq!(row["size_of_set"], 10000);
        assert!(row["label"].as_str().unwrap().ends_with(" Acme"));
        row["position_in_set"].clone()
    };
    press("tab ctrl-f", view);
    gpui_ui_sdk::testing::settle(view);
    view.simulate_input("Acme");
    assert_eq!(current(view), 1);
    press("enter", view);
    assert_eq!(current(view), 9);
    press("shift-enter shift-enter", view);
    assert_eq!(current(view), 9993);
}
