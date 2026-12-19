//! Select mounted in a test window.

use gpui::{Entity, TestAppContext, VisualContext, VisualTestContext};
#[cfg(debug_assertions)]
use gpui::{Modifiers, point, px};
use gpui_ui_sdk::{Select, navigation::Item};

fn setup(cx: &mut TestAppContext) -> (Entity<Select>, &mut VisualTestContext) {
    let (view, cx) = cx.add_window_view(|window, cx| {
        let mut items = ["Ada", "Grace", "Giorgio", "Émilie"].map(Item::new);
        items[1].disabled = true;
        Select::new("Assignee", items.into(), Some(0), window, cx)
    });
    cx.focus(&view);
    (view, cx)
}

#[gpui::test]
fn preview_cancel_commit_and_typeahead(cx: &mut TestAppContext) {
    let (view, cx) = setup(cx);
    cx.simulate_keystrokes("down down");
    view.read_with(cx, |s, _| {
        assert_eq!(s.highlighted(), Some(2));
        assert_eq!(s.selected(), Some(0));
    });
    cx.simulate_keystrokes("escape");
    view.read_with(cx, |s, _| assert_eq!(s.highlighted(), None));
    cx.simulate_keystrokes("end");
    view.read_with(cx, |v, _| {
        assert_eq!((v.highlighted(), v.selected()), (Some(3), Some(0)))
    });
    cx.simulate_keystrokes("enter");
    view.read_with(cx, |v, _| assert_eq!(v.highlighted(), None));
    view.read_with(cx, |s, _| assert_eq!(s.selected(), Some(3)));
    cx.simulate_keystrokes("g");
    view.read_with(cx, |s, _| assert_eq!(s.selected(), Some(2)));
    cx.simulate_keystrokes("enter e");
    view.read_with(cx, |s, _| {
        assert_eq!(s.highlighted(), Some(3));
        assert_eq!(s.selected(), Some(2));
    });
    cx.simulate_keystrokes("tab");
    view.read_with(cx, |s, _| assert_eq!(s.highlighted(), None));
}

#[gpui::test]
fn space_extends_a_matching_prefix_or_commits_the_highlight(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|window, cx| {
        let items = ["Ada", "Giorgio", "New York", "New Orleans"].map(Item::new);
        Select::new("Destination", items.into(), None, window, cx)
    });
    cx.focus(&view);
    cx.simulate_keystrokes("down g space");
    view.read_with(cx, |s, _| {
        assert_eq!(s.selected(), Some(1));
        assert_eq!(s.highlighted(), None);
    });
    cx.simulate_keystrokes("down n e w space o");
    view.read_with(cx, |s, _| {
        assert_eq!(s.selected(), Some(1));
        assert_eq!(s.highlighted(), Some(3));
    });
}

#[gpui::test]
fn disabled_and_empty_options_are_inert(cx: &mut TestAppContext) {
    let (view, cx) =
        cx.add_window_view(|window, cx| Select::new("Empty", vec![], None, window, cx));
    cx.focus(&view);
    cx.simulate_keystrokes("down enter home up a");
    view.read_with(cx, |s, _| {
        assert_eq!(s.highlighted(), None);
        assert_eq!(s.selected(), None);
    });
}

#[cfg(debug_assertions)]
#[gpui::test]
fn pointer_selection_and_outside_dismissal(cx: &mut TestAppContext) {
    let (view, cx) = setup(cx);
    let trigger = cx.debug_bounds("select-trigger").unwrap().center();
    cx.simulate_click(trigger, Modifiers::default());
    let disabled = cx.debug_bounds("select-option-1").unwrap().center();
    cx.simulate_click(disabled, Modifiers::default());
    view.read_with(cx, |s, _| assert_eq!(s.selected(), Some(0)));
    let option = cx.debug_bounds("select-option-2").unwrap().center();
    cx.simulate_click(option, Modifiers::default());
    view.read_with(cx, |s, _| {
        assert_eq!(s.selected(), Some(2));
        assert_eq!(s.highlighted(), None);
    });
    cx.simulate_click(trigger, Modifiers::default());
    cx.simulate_click(point(px(20.), px(400.)), Modifiers::default());
    view.read_with(cx, |s, _| assert_eq!(s.highlighted(), None));
}

#[gpui::test]
fn accessible_selection_stays_committed_while_the_user_previews_another_row(
    cx: &mut TestAppContext,
) {
    let (view, cx) = setup(cx);
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    cx.simulate_accessibility_activation();
    cx.simulate_keystrokes("down end");
    let tree = cx.update(|window, _| window.debug_a11y_tree_json().unwrap());
    assert!(tree.contains("\"role\": \"ComboBox\""), "{tree}");
    assert!(tree.contains("\"role\": \"ListBoxOption\""), "{tree}");
    assert!(tree.contains("\"expanded\": true"), "{tree}");
    assert!(tree.contains("\"selected\": true"), "{tree}");
    let tree: serde_json::Value = serde_json::from_str(&tree).unwrap();
    let focused = &tree["nodes"][tree["gpui_focus"].as_str().unwrap()]["aria"];
    assert_eq!(focused["label"], "Émilie");
    assert_eq!(focused["selected"], false);
    assert!(
        tree["nodes"]
            .as_object()
            .unwrap()
            .values()
            .any(|node| node["aria"]["label"] == "Ada" && node["aria"]["selected"] == true)
    );
    cx.update(|window, cx| window.blur(cx));
    cx.run_until_parked();
    view.read_with(cx, |s, _| {
        assert_eq!(s.highlighted(), None);
        assert_eq!(s.selected(), Some(0));
    });
}
