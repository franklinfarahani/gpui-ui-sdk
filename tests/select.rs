//! Select mounted in a test window.

use gpui::{Context, Entity, TestAppContext, VisualTestContext, Window, div, prelude::*};
#[cfg(debug_assertions)]
use gpui::{Modifiers, point, px};
use gpui_ui_sdk::select::*;

struct Fixture {
    label: &'static str,
    names: Vec<&'static str>,
    disabled: Option<usize>,
    initial: Option<usize>,
    controller: SelectController<usize>,
    highlight: Option<usize>,
}

impl Fixture {
    fn highlighted(&self) -> Option<usize> {
        self.highlight.filter(|_| self.controller.is_open())
    }
    fn selected(&self) -> Option<usize> {
        self.controller.get_value()
    }
}

impl Render for Fixture {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let owner = cx.weak_entity();
        div().size_full().child(
            Select::of::<usize>()
                .controller(&self.controller)
                .default_value(self.initial)
                .on_highlight(move |_, event, _, cx| {
                    let _ = owner.update(cx, |view, _| view.highlight = event.index);
                })
                .child(
                    SelectTrigger::new()
                        .aria_label(self.label)
                        .child(SelectValue::new().placeholder(self.label)),
                )
                .child(
                    SelectContent::new().children(self.names.iter().enumerate().map(
                        |(index, &name)| {
                            SelectItem::new(index)
                                .label(name)
                                .disabled(self.disabled == Some(index))
                                .child(name)
                        },
                    )),
                ),
        )
    }
}

fn mount<'a>(
    cx: &'a mut TestAppContext,
    label: &'static str,
    names: Vec<&'static str>,
    disabled: Option<usize>,
    initial: Option<usize>,
) -> (Entity<Fixture>, &'a mut VisualTestContext) {
    let controller = SelectController::new();
    let (view, cx) = cx.add_window_view(|_, _| Fixture {
        label,
        names,
        disabled,
        initial,
        controller: controller.clone(),
        highlight: None,
    });
    cx.run_until_parked();
    cx.update(|window, cx| controller.focus(window, cx));
    (view, cx)
}

fn setup(cx: &mut TestAppContext) -> (Entity<Fixture>, &mut VisualTestContext) {
    mount(
        cx,
        "Assignee",
        vec!["Ada", "Grace", "Giorgio", "Émilie"],
        Some(1),
        Some(0),
    )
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
    let (view, cx) = mount(
        cx,
        "Destination",
        vec!["Ada", "Giorgio", "New York", "New Orleans"],
        None,
        None,
    );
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
    let (view, cx) = mount(cx, "Empty", vec![], None, None);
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
    let disabled = cx.debug_bounds("select-item-1").unwrap().center();
    cx.simulate_click(disabled, Modifiers::default());
    view.read_with(cx, |s, _| assert_eq!(s.selected(), Some(0)));
    let option = cx.debug_bounds("select-item-2").unwrap().center();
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
