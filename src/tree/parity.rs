// Regressions migrated from the styled Tree fixture.
use super::*;
use crate::{kernel::ChangeSource, testing::settle};
use gpui::prelude::FluentBuilder;
use gpui::{AppContext, IntoElement, KeyUpEvent, Keystroke, Modifiers, VisualTestContext};
use serde_json::json;

fn leaf(key: &'static str) -> TreeItemData {
    TreeItemData {
        value: key.into(),
        label: key.into(),
        ..Default::default()
    }
}

fn files() -> Vec<TreeItemData> {
    vec![
        TreeItemData {
            children: Some(vec![
                leaf("src/a"),
                TreeItemData {
                    label: "lib".into(),
                    children: Some(vec![leaf("src/lib/util.ts")]),
                    ..leaf("src/lib")
                },
            ]),
            ..leaf("src")
        },
        leaf("docs"),
        leaf("README.md"),
    ]
}

fn press(cx: &mut VisualTestContext, key: &'static str) {
    cx.simulate_keystrokes(key);
    cx.simulate_event(KeyUpEvent {
        keystroke: Keystroke::parse(key).unwrap(),
    });
}

fn has_focus(controller: &TreeController, key: &str, cx: &mut VisualTestContext) -> bool {
    cx.update(|window, _| {
        let tree = controller.0.instance().unwrap();
        tree.context
            .element("item", Some(key))
            .is_some_and(|part| part.focus().is_focused(window))
    })
}

fn keys(values: &[&str]) -> Vec<SharedString> {
    values
        .iter()
        .map(|value| SharedString::from((*value).to_owned()))
        .collect()
}

struct WindowedTree {
    options: TreeOptions,
    mounted: Vec<SharedString>,
}

impl gpui::Render for WindowedTree {
    fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl gpui::IntoElement {
        Tree::with_options(self.options.clone())
            .id("windowed-tree")
            .aria_label("Files")
            .children(
                self.options
                    .items
                    .iter()
                    .filter(|item| self.mounted.contains(&item.value))
                    .map(row),
            )
    }
}

#[gpui::test]
fn tree_virtual_navigation_reports_index_and_focuses_on_mount(cx: &mut TestAppContext) {
    let controller = create_tree_controller();
    let reports = Rc::new(RefCell::new(Vec::new()));
    let recorded = reports.clone();
    let (view, cx) = cx.add_window_view(|_, _| WindowedTree {
        options: TreeOptions {
            items: files(),
            controller: Some(controller.clone()),
            on_highlight: Some(Rc::new(move |value, details, _, _| {
                recorded.borrow_mut().push((value.clone(), details));
            })),
            ..Default::default()
        },
        mounted: keys(&["src"]),
    });
    settle(cx);
    cx.update(|window, app| controller.focus(Some("src"), window, app));
    cx.simulate_keystrokes("shift-down");
    let reported = reports.take();
    assert_eq!(reported[0].1.index, Some(1));
    assert!(
        matches!(&reported[0].1.event, Some(InputEvent::Key(event)) if event.keystroke.modifiers.shift)
    );
    cx.simulate_keystrokes("end");
    assert!(has_focus(&controller, "src", cx));
    assert_eq!(reports.borrow().len(), 1);
    assert_eq!(reports.borrow()[0].0, "README.md");
    assert_eq!(reports.borrow()[0].1.index, Some(2));
    assert!(
        matches!(&reports.borrow()[0].1.event, Some(InputEvent::Key(event)) if event.keystroke.key == "end")
    );
    view.update(cx, |view, cx| {
        view.mounted.push("README.md".into());
        cx.notify();
    });
    settle(cx);
    assert!(has_focus(&controller, "README.md", cx));
    assert!(
        controller
            .0
            .instance()
            .unwrap()
            .pending_focus
            .borrow()
            .is_none()
    );
    assert_eq!(reports.borrow().len(), 1);
}

#[gpui::test]
fn tree_controller_expands_collapses_and_reveals_in_ancestor_order(cx: &mut TestAppContext) {
    let controller = create_tree_controller();
    let (_, cx) = cx.add_window_view(|_, _| {
        DataTree(TreeOptions {
            controller: Some(controller.clone()),
            items: files(),
            default_value: keys(&["src/lib/util.ts"]),
            ..Default::default()
        })
    });
    settle(cx);
    cx.update(|window, app| controller.focus(None, window, app));
    assert!(has_focus(&controller, "src", cx));
    cx.update(|window, app| {
        assert!(controller.expand_all(Default::default(), window, app));
        assert_eq!(controller.get_expanded(), keys(&["src", "src/lib"]));
        assert!(controller.collapse_all(Default::default(), window, app));
        assert!(controller.get_expanded().is_empty());
        controller.reveal(&"src/lib/util.ts".into(), window, app);
    });
    settle(cx);
    assert_eq!(controller.get_expanded(), keys(&["src", "src/lib"]));
    assert!(has_focus(&controller, "src/lib/util.ts", cx));
    cx.update(|window, app| {
        assert!(controller.collapse("src".into(), Default::default(), window, app));
    });
    settle(cx);
    assert!(has_focus(&controller, "src", cx));
}

#[gpui::test]
fn tree_press_reports_input_source_once_after_selection_and_expansion(cx: &mut TestAppContext) {
    use crate::agent::Control;
    let controller = create_tree_controller();
    let events = Rc::new(RefCell::new(Vec::new()));
    let (_, cx) = cx.add_window_view(|_, _| {
        let action = events.clone();
        let selection = events.clone();
        let expanded = events.clone();
        DataTree(TreeOptions {
            controller: Some(controller.clone()),
            items: files(),
            on_action: Some(Rc::new(move |key, details, _, _| {
                action.borrow_mut().push((key.clone(), details.source));
                None
            })),
            on_value_change: Some(Rc::new(move |_, details, _, _| {
                selection
                    .borrow_mut()
                    .push(("Selected".into(), details.source));
            })),
            on_expanded_change: Some(Rc::new(move |_, details, _, _| {
                expanded
                    .borrow_mut()
                    .push(("Expanded".into(), details.source));
            })),
            ..Default::default()
        })
    });
    settle(cx);
    cx.update(|window, app| controller.focus(Some("src"), window, app));
    press(cx, "enter");
    settle(cx);
    assert_eq!(
        events.take(),
        [
            (SharedString::from("Selected"), ChangeSource::Keyboard),
            (SharedString::from("Expanded"), ChangeSource::Keyboard),
            (SharedString::from("src"), ChangeSource::Keyboard),
        ]
    );
    #[cfg(debug_assertions)]
    {
        let other = cx.debug_bounds("tree-item-docs").unwrap().center();
        cx.simulate_click(other, Modifiers::default());
        assert_eq!(
            events.take(),
            [
                (SharedString::from("Selected"), ChangeSource::Mouse),
                (SharedString::from("docs"), ChangeSource::Mouse),
            ]
        );
    }
    let agent = cx.update(|_, app| app.new(|_| TreeAgentBinding::new("Files", controller.clone())));
    agent.update(cx, |agent, cx| {
        agent.apply("press", &[json!("README.md")], cx).unwrap()
    });
    assert_eq!(
        events.take(),
        [
            (SharedString::from("Selected"), ChangeSource::Agent),
            (SharedString::from("README.md"), ChangeSource::Agent),
        ]
    );
}

#[cfg(debug_assertions)]
#[gpui::test]
fn tree_value_reports_single_or_multiple_pointer_selection(cx: &mut TestAppContext) {
    for mode in [TreeMode::Single, TreeMode::Multiple] {
        let controller = create_tree_controller();
        let (_, cx) = cx.add_window_view(|_, _| {
            DataTree(TreeOptions {
                items: files(),
                mode,
                controller: Some(controller.clone()),
                ..Default::default()
            })
        });
        settle(cx);
        let other = cx.debug_bounds("tree-item-docs").unwrap().center();
        cx.simulate_click(other, Modifiers::default());
        assert_eq!(controller.get_value(), keys(&["docs"]));
        if mode == TreeMode::Multiple {
            let src = cx.debug_bounds("tree-item-src").unwrap().center();
            cx.simulate_click(src, Modifiers::default());
            assert_eq!(controller.get_value(), keys(&["docs", "src"]));
        }
    }
}

#[gpui::test]
fn tree_initial_current_row_opens_ancestors_and_is_the_keyboard_stop(cx: &mut TestAppContext) {
    let controller = create_tree_controller();
    let (_, cx) = cx.add_window_view(|_, _| {
        DataTree(TreeOptions {
            controller: Some(controller.clone()),
            current: Some("src/lib/util.ts".into()),
            items: files(),
            ..Default::default()
        })
    });
    settle(cx);
    assert_eq!(controller.get_expanded(), keys(&["src", "src/lib"]));
    cx.update(|window, app| window.focus_next(app));
    assert!(has_focus(&controller, "src/lib/util.ts", cx));
}

#[gpui::test]
fn tree_navigation_skips_collapsed_children_and_reverses_horizontal_arrows_in_rtl(
    cx: &mut TestAppContext,
) {
    let controller = create_tree_controller();
    let (_, cx) = cx.add_window_view(|_, _| {
        DataTree(TreeOptions {
            controller: Some(controller.clone()),
            rtl: true,
            items: files(),
            ..Default::default()
        })
    });
    settle(cx);
    cx.update(|window, app| controller.focus(None, window, app));
    cx.simulate_keystrokes("down");
    assert!(has_focus(&controller, "docs", cx));
    cx.simulate_keystrokes("up left");
    settle(cx);
    cx.simulate_keystrokes("left");
    assert!(has_focus(&controller, "src/a", cx));
    cx.simulate_keystrokes("right right");
    assert!(has_focus(&controller, "src", cx));
    assert!(controller.get_expanded().is_empty());
}

#[gpui::test]
fn tree_automatic_activation_tracks_vertical_horizontal_and_typeahead_focus(
    cx: &mut TestAppContext,
) {
    let controller = create_tree_controller();
    let (_, cx) = cx.add_window_view(|_, _| {
        DataTree(TreeOptions {
            controller: Some(controller.clone()),
            activation: TreeActivation::Automatic,
            items: files(),
            ..Default::default()
        })
    });
    settle(cx);
    cx.update(|window, app| controller.focus(None, window, app));
    cx.simulate_keystrokes("down");
    assert_eq!(controller.get_value(), keys(&["docs"]));
    cx.simulate_keystrokes("up right");
    settle(cx);
    cx.simulate_keystrokes("right");
    assert_eq!(controller.get_value(), keys(&["src/a"]));
    cx.simulate_keystrokes("r");
    assert!(has_focus(&controller, "README.md", cx));
    assert_eq!(controller.get_value(), keys(&["README.md"]));
}

#[gpui::test]
fn tree_space_emits_one_check_change_and_preserves_disabled_leaves(cx: &mut TestAppContext) {
    let controller = create_tree_controller();
    let checked = Rc::new(RefCell::new(Vec::new()));
    let log = checked.clone();
    let (_, cx) = cx.add_window_view(|_, _| {
        DataTree(TreeOptions {
            controller: Some(controller.clone()),
            checkable: true,
            mode: TreeMode::None,
            check_strategy: TreeCheckStrategy::Leaf,
            items: vec![TreeItemData {
                children: Some(vec![
                    TreeItemData {
                        disabled: true,
                        ..leaf("disabled")
                    },
                    leaf("enabled"),
                ]),
                ..leaf("root")
            }],
            on_checked_change: Some(Rc::new(move |keys, _, _, _| {
                log.borrow_mut().push(keys.to_vec())
            })),
            ..Default::default()
        })
    });
    settle(cx);
    cx.update(|window, app| controller.focus(None, window, app));
    press(cx, "space");
    assert_eq!(*checked.borrow(), [keys(&["enabled"])]);
    assert_eq!(
        controller.checked_state(&"root".into()),
        TreeCheckedState::Indeterminate
    );
    assert_eq!(
        controller.checked_state(&"disabled".into()),
        TreeCheckedState::Unchecked
    );
    assert!(controller.get_value().is_empty());
    cx.simulate_keystrokes("right");
    settle(cx);
    cx.simulate_keystrokes("right");
    press(cx, "space");
    assert_eq!(checked.borrow().len(), 1);
    cx.simulate_keystrokes("left");
    press(cx, "space");
    assert_eq!(
        checked.borrow().last().unwrap(),
        &Vec::<SharedString>::new()
    );
}

#[gpui::test]
fn tree_native_accessibility_reports_hierarchy_and_active_row(cx: &mut TestAppContext) {
    let controller = create_tree_controller();
    let (_, cx) = cx.add_window_view(|_, _| {
        DataTree(TreeOptions {
            items: files(),
            mode: TreeMode::None,
            current: Some("src/lib".into()),
            controller: Some(controller.clone()),
            ..Default::default()
        })
    });
    cx.simulate_accessibility_activation();
    settle(cx);
    cx.update(|window, app| controller.focus(None, window, app));
    settle(cx);
    let tree: serde_json::Value = cx
        .update(|window, _| serde_json::from_str(&window.debug_a11y_tree_json().unwrap()).unwrap());
    let active = tree["gpui_focus"].as_str().unwrap();
    let row = &tree["nodes"][active]["aria"];
    assert_eq!(row["label"], "lib");
    assert_eq!(row["role"], "TreeItem");
    assert_eq!(row["level"], 2);
    assert_eq!(row["position_in_set"], 2);
    assert_eq!(row["size_of_set"], 2);
    assert_eq!(row["expanded"], false);
    assert!(row.get("selected").is_none());
    let readme = tree["nodes"]
        .as_object()
        .unwrap()
        .values()
        .find(|node| node["aria"]["label"] == "README.md")
        .unwrap();
    assert_eq!(readme["aria"]["position_in_set"], 3);
    assert!(readme["aria"].get("expanded").is_none());
}

#[gpui::test]
fn tree_collapse_recovers_focus_and_emits_the_new_highlight(cx: &mut TestAppContext) {
    let controller = create_tree_controller();
    let events = Rc::new(RefCell::new(Vec::new()));
    let (_, cx) = cx.add_window_view(|_, _| {
        let expanded = events.clone();
        let highlighted = events.clone();
        DataTree(TreeOptions {
            items: files(),
            controller: Some(controller.clone()),
            default_value: keys(&["src/lib"]),
            default_expanded: keys(&["src"]),
            on_expanded_change: Some(Rc::new(move |value, _, _, _| {
                assert!(value.is_empty());
                expanded.borrow_mut().push(SharedString::from("collapse"));
            })),
            on_highlight: Some(Rc::new(move |value, _, _, _| {
                highlighted.borrow_mut().push(value.clone())
            })),
            ..Default::default()
        })
    });
    settle(cx);
    cx.update(|window, app| controller.focus(None, window, app));
    assert!(has_focus(&controller, "src/lib", cx));
    cx.update(|window, app| {
        controller.collapse("src".into(), Default::default(), window, app);
    });
    settle(cx);
    assert!(has_focus(&controller, "src", cx));
    assert_eq!(*events.borrow(), keys(&["collapse", "src"]));
    assert_eq!(controller.get_value(), keys(&["src/lib"]));
}

#[gpui::test]
fn arrows_expand_and_space_checks_without_selecting(cx: &mut TestAppContext) {
    let controller = create_tree_controller();
    let (_, cx) = cx.add_window_view(|_, _| {
        DataTree(TreeOptions {
            items: files(),
            controller: Some(controller.clone()),
            checkable: true,
            ..Default::default()
        })
    });
    settle(cx);
    cx.update(|window, app| controller.focus(None, window, app));
    cx.simulate_keystrokes("right");
    settle(cx);
    cx.simulate_keystrokes("right");
    press(cx, "space");
    assert!(has_focus(&controller, "src/a", cx));
    assert_eq!(controller.get_checked(), keys(&["src/a"]));
    assert_eq!(
        controller.checked_state(&"src".into()),
        TreeCheckedState::Indeterminate
    );
    assert!(controller.get_value().is_empty());
    press(cx, "enter");
    cx.simulate_keystrokes("left left");
    assert!(has_focus(&controller, "src", cx));
    assert_eq!(controller.get_value(), keys(&["src/a"]));
    assert!(controller.get_expanded().is_empty());
}

#[cfg(debug_assertions)]
struct CheckFixture(TreeOptions);

#[cfg(debug_assertions)]
impl gpui::Render for CheckFixture {
    fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl gpui::IntoElement {
        use gpui::{Styled, px};
        Tree::with_options(self.0.clone()).child(
            TreeItem::with_props(TreeItemProps {
                value: "src".into(),
                branch: true,
                ..Default::default()
            })
            .child(
                TreeLabel::with_props(())
                    .flex()
                    .h(px(32.))
                    .gap_2()
                    .child(
                        TreeCheckbox::with_props(())
                            .id("branch-check")
                            .w(px(20.))
                            .child("□"),
                    )
                    .child("src"),
            )
            .child(
                TreeGroup::with_props(Default::default())
                    .children(self.0.items[0].children.as_ref().unwrap().iter().map(row)),
            ),
        )
    }
}

#[cfg(debug_assertions)]
#[gpui::test]
fn checkbox_click_does_not_press_the_row(cx: &mut TestAppContext) {
    let controller = create_tree_controller();
    let (_, cx) = cx.add_window_view(|_, _| {
        CheckFixture(TreeOptions {
            items: files(),
            controller: Some(controller.clone()),
            checkable: true,
            ..Default::default()
        })
    });
    cx.simulate_accessibility_activation();
    let check_row = |cx: &mut gpui::VisualTestContext, expected: &str| {
        settle(cx);
        cx.update(|window, _| {
            let tree: serde_json::Value =
                serde_json::from_str(&window.debug_a11y_tree_json().unwrap()).unwrap();
            let nodes = tree["nodes"].as_object().unwrap();
            let row = nodes
                .values()
                .find(|node| node["aria"]["role"] == "TreeItem")
                .unwrap();
            assert_eq!(row["aria"]["toggled"], expected);
            assert!(
                !nodes
                    .values()
                    .any(|node| node["aria"]["role"] == "CheckBox")
            );
        });
    };
    check_row(cx, "False");
    let checkbox = cx
        .debug_bounds("branch-check")
        .or_else(|| cx.debug_bounds("tree-checkbox"))
        .unwrap()
        .center();
    cx.simulate_click(checkbox, Modifiers::default());
    check_row(cx, "True");
    assert_eq!(
        controller.get_checked(),
        keys(&["src/a", "src/lib/util.ts"])
    );
    assert!(controller.get_value().is_empty());
    assert!(controller.get_expanded().is_empty());
    let row = cx.debug_bounds("tree-item-src").unwrap();
    let pos = gpui::point(row.right() - gpui::px(2.), row.center().y);
    cx.simulate_click(pos, Modifiers::default());
    assert_eq!(controller.get_value(), keys(&["src"]));
    assert_eq!(controller.get_expanded(), keys(&["src"]));
}

struct FieldTree {
    options: TreeOptions,
    disabled: bool,
}

impl gpui::Render for FieldTree {
    fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl gpui::IntoElement {
        crate::field::Field::new()
            .name("fruit")
            .disabled(self.disabled)
            .child(
                Tree::with_options(self.options.clone())
                    .aria_label("Fruit")
                    .children(self.options.items.iter().map(row)),
            )
    }
}

#[gpui::test]
fn tree_view_field_disable_preserves_owner_state(cx: &mut TestAppContext) {
    use crate::agent::Control;
    use crate::foundation::forms::Control as _;
    let controller = create_tree_controller();
    let (view, cx) = cx.add_window_view(|_, _| FieldTree {
        options: TreeOptions {
            items: files(),
            controller: Some(controller.clone()),
            default_value: keys(&["src"]),
            ..Default::default()
        },
        disabled: false,
    });
    settle(cx);
    let binding =
        cx.update(|_, app| app.new(|_| TreeAgentBinding::new("Fruit", controller.clone())));
    for (field_disabled, tree_disabled) in
        [(true, false), (false, true), (true, true), (false, false)]
    {
        view.update(cx, |view, cx| {
            view.disabled = field_disabled;
            view.options.disabled = tree_disabled;
            cx.notify();
        });
        settle(cx);
        assert_eq!(controller.get_value(), keys(&["src"]));
        let tree = controller.0.instance().unwrap();
        assert_eq!(tree.disabled(), field_disabled || tree_disabled);
        if field_disabled || tree_disabled {
            binding.update(cx, |binding, cx| {
                assert!(binding.inspect().actions.is_empty());
                assert!(binding.apply("setValue", &[json!("docs")], cx).is_err());
            });
        }
    }
    binding.update(cx, |binding, cx| {
        binding.apply("setValue", &[json!("docs")], cx).unwrap();
    });
    assert_eq!(controller.get_value(), keys(&["docs"]));
}

#[gpui::test]
fn tree_root_and_fieldset_disable_pointer_and_agent_actions(app: &mut TestAppContext) {
    use crate::field::FieldSet;
    use crate::{
        agent::{Access, Agent},
        page::AgentStep,
    };
    use gpui::{Styled, div, px};
    use std::cell::Cell;

    struct Availability {
        options: TreeOptions,
        fieldset_disabled: bool,
    }

    impl gpui::Render for Availability {
        fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
            let disabled = self.options.disabled || self.fieldset_disabled;
            FieldSet::new().disabled(self.fieldset_disabled).child(
                Tree::with_options(self.options.clone())
                    .aria_label("Files")
                    .render(move |mut props, state, _, _| {
                        assert_eq!(state.disabled, disabled);
                        assert_eq!(props.attrs_mut().disabled, disabled);
                        props.apply(div().w(px(100.)).h(px(32.)))
                    })
                    .child(
                        TreeItem::with_props(TreeItemProps {
                            value: "a".into(),
                            ..Default::default()
                        })
                        .render(move |mut props, state, _, _| {
                            assert_eq!(state.disabled, disabled);
                            assert_eq!(props.attrs_mut().disabled, disabled);
                            props.apply(div().w(px(100.)).h(px(32.)))
                        })
                        .child(
                            TreeLabel::with_props(())
                                .with_state(move |label, state| {
                                    assert_eq!(state.disabled, disabled);
                                    label
                                })
                                .child("Docs"),
                        ),
                    ),
            )
        }
    }

    let controller = create_tree_controller();
    let changes = Rc::new(Cell::new(0));
    let (view, cx) = app.add_window_view(|_, _| Availability {
        options: TreeOptions {
            controller: Some(controller.clone()),
            on_value_change: Some(Rc::new({
                let changes = changes.clone();
                move |_, _, _, _| changes.set(changes.get() + 1)
            })),
            ..Default::default()
        },
        fieldset_disabled: false,
    });
    cx.update(|window, _| window.activate_window());
    let binding = cx.new(|_| TreeAgentBinding::new("Files", controller.clone()));
    let agent = cx.new(|cx| {
        let mut agent = Agent::default();
        agent.track(&binding, Access::Interactive, cx);
        agent
    });
    let select = |value| AgentStep {
        r#ref: "Files".into(),
        action: "setValue".into(),
        args: vec![value],
    };

    for (root_disabled, fieldset_disabled) in [
        (false, false),
        (true, false),
        (false, false),
        (false, true),
        (false, false),
    ] {
        let disabled = root_disabled || fieldset_disabled;
        view.update(cx, |view, cx| {
            view.options.disabled = root_disabled;
            view.fieldset_disabled = fieldset_disabled;
            cx.notify();
        });
        settle(cx);
        let before = changes.get();
        let api = controller.0.instance().unwrap();
        let item = api.context.element("item", Some("a")).unwrap();
        cx.simulate_click(item.bounds().unwrap().center(), Modifiers::none());
        settle(cx);
        assert_eq!(
            controller.get_value(),
            if disabled { vec![] } else { keys(&["a"]) }
        );
        agent.update(cx, |agent, cx| {
            let snapshot = agent.snapshot(cx);
            assert_eq!(snapshot.len(), 1);
            let state = &snapshot[0].state;
            assert_eq!(state.properties["disabled"], disabled);
            if disabled {
                assert!(state.actions.is_empty());
                assert!(agent.act(&[select(json!("a"))], cx).is_err());
            } else {
                assert!(state.actions.contains(&"setValue"));
                agent.act(&[select(json!(null))], cx).unwrap();
                assert!(controller.get_value().is_empty());
                agent.act(&[select(json!("a"))], cx).unwrap();
                assert_eq!(controller.get_value(), keys(&["a"]));
                agent.act(&[select(json!(null))], cx).unwrap();
            }
        });
        assert!(controller.get_value().is_empty());
        assert_eq!(changes.get(), before + if disabled { 0 } else { 4 });
    }
}

type ReorderModel = Rc<RefCell<crate::drag_and_drop::TreeReorder<SharedString>>>;

fn outline(values: &[(&str, usize)]) -> Vec<crate::drag_and_drop::TreeReorderRow<SharedString>> {
    values
        .iter()
        .map(|(key, depth)| crate::drag_and_drop::TreeReorderRow {
            key: SharedString::from((*key).to_owned()),
            depth: *depth,
        })
        .collect()
}

struct FlatOutline {
    options: TreeOptions,
    parent_keys: Rc<RefCell<Vec<String>>>,
    visible_draft: bool,
}

impl gpui::Render for FlatOutline {
    fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl gpui::IntoElement {
        use gpui::{InteractiveElement, Styled, div, px};
        let options = self.options.clone();
        let rows = if self.visible_draft {
            self.options
                .reorder
                .as_ref()
                .unwrap()
                .borrow_mut()
                .rows()
                .to_vec()
        } else {
            let data = tree_data_nodes(&options.items);
            let tree = create_tree_collection(data.into_iter().map(|(node, _)| node)).unwrap();
            tree.visible(&options.default_expanded)
                .iter()
                .map(|key| crate::drag_and_drop::TreeReorderRow {
                    depth: tree.level(key) - 1,
                    key: key.clone(),
                })
                .collect()
        };
        let items = tree_data_nodes(&options.items);
        let presented: Vec<_> = rows
            .iter()
            .map(|row| {
                let item = items
                    .iter()
                    .find(|(node, _)| node.key == row.key)
                    .unwrap()
                    .1;
                (row.clone(), item.label.clone(), item.children.is_some())
            })
            .collect();
        let heard = self.parent_keys.clone();
        div()
            .on_key_down(move |event, _, _| heard.borrow_mut().push(event.keystroke.key.clone()))
            .child(
                Tree::with_options(options)
                    .id("flat-outline")
                    .aria_label("Notes")
                    .children(presented.into_iter().map(|(row, label, branch)| {
                        TreeItem::with_props(TreeItemProps {
                            value: row.key,
                            label: Some(label.clone()),
                            branch,
                            ..Default::default()
                        })
                        .w(px(320.))
                        .h(px(32.))
                        .pl(px(row.depth as f32 * 24.))
                        .child(label)
                    })),
            )
    }
}

fn form_model(
    rows: Vec<crate::drag_and_drop::TreeReorderRow<SharedString>>,
    options: crate::drag_and_drop::TreeReorderOptions<SharedString>,
) -> ReorderModel {
    Rc::new(RefCell::new(
        crate::drag_and_drop::create_tree_reorder(rows, options).unwrap(),
    ))
}

#[gpui::test]
fn tree_reorder_consumes_modified_and_printable_keys_while_grabbed(cx: &mut TestAppContext) {
    let model = form_model(
        outline(&[
            ("src", 0),
            ("src/a", 1),
            ("src/lib", 1),
            ("src/lib/util.ts", 2),
            ("docs", 0),
            ("README.md", 0),
        ]),
        Default::default(),
    );
    let controller = create_tree_controller();
    let heard = Rc::new(RefCell::new(Vec::new()));
    let (_, cx) = cx.add_window_view(|_, _| FlatOutline {
        options: TreeOptions {
            items: files(),
            controller: Some(controller.clone()),
            reorder: Some(model.clone()),
            ..Default::default()
        },
        parent_keys: heard.clone(),
        visible_draft: false,
    });
    settle(cx);
    cx.update(|window, app| controller.focus(None, window, app));
    cx.simulate_keystrokes("ctrl-z");
    assert_eq!(heard.take(), ["z"]);
    cx.simulate_keystrokes("space ctrl-z x escape");
    assert!(heard.borrow().is_empty());
    assert!(model.borrow().grabbed().is_none());
}

#[gpui::test]
fn tree_focus_leaving_grabbed_row_restores_the_original_outline(cx: &mut TestAppContext) {
    let original = outline(&[
        ("src", 0),
        ("src/a", 1),
        ("src/lib", 1),
        ("src/lib/util.ts", 2),
        ("docs", 0),
        ("README.md", 0),
    ]);
    let model = form_model(original.clone(), Default::default());
    let controller = create_tree_controller();
    let (_, cx) = cx.add_window_view(|_, _| FlatOutline {
        options: TreeOptions {
            items: files(),
            default_expanded: keys(&["src"]),
            controller: Some(controller.clone()),
            reorder: Some(model.clone()),
            ..Default::default()
        },
        parent_keys: Rc::default(),
        visible_draft: false,
    });
    settle(cx);
    cx.update(|window, app| controller.focus(Some("src/a"), window, app));
    cx.simulate_keystrokes("space down");
    assert_ne!(model.borrow_mut().rows(), original);
    cx.update(|window, app| controller.reveal(&"docs".into(), window, app));
    settle(cx);
    assert!(has_focus(&controller, "docs", cx));
    assert!(model.borrow().grabbed().is_none());
    assert_eq!(model.borrow_mut().rows(), original);
}

#[gpui::test]
fn tree_reorder_moves_the_subtree_in_the_draft_and_emits_once_on_drop(cx: &mut TestAppContext) {
    use crate::drag_and_drop::{TreeReorderOptions, TreeReorderReason};

    let original = outline(&[
        ("src", 0),
        ("src/a", 1),
        ("src/lib", 1),
        ("src/lib/util.ts", 2),
        ("docs", 0),
        ("README.md", 0),
    ]);
    let commits = Rc::new(RefCell::new(Vec::new()));
    let recorded = commits.clone();
    let model = form_model(
        original,
        TreeReorderOptions {
            set: Some(Box::new(move |rows, change| {
                recorded.borrow_mut().push((rows.to_vec(), change.clone()));
                true
            })),
            ..Default::default()
        },
    );
    let controller = create_tree_controller();
    let (_, cx) = cx.add_window_view(|_, _| FlatOutline {
        options: TreeOptions {
            items: files(),
            default_expanded: keys(&["src", "src/lib"]),
            controller: Some(controller.clone()),
            reorder: Some(model.clone()),
            ..Default::default()
        },
        parent_keys: Rc::default(),
        visible_draft: true,
    });
    settle(cx);
    cx.update(|window, app| controller.focus(Some("src"), window, app));
    cx.simulate_keystrokes("space down");
    settle(cx);
    assert_eq!(
        model.borrow_mut().rows(),
        outline(&[
            ("docs", 0),
            ("src", 0),
            ("src/a", 1),
            ("src/lib", 1),
            ("src/lib/util.ts", 2),
            ("README.md", 0)
        ])
    );
    assert!(commits.borrow().is_empty());
    cx.simulate_keystrokes("space");
    settle(cx);
    let commits = commits.borrow();
    assert_eq!(commits.len(), 1);
    assert_eq!(commits[0].0, model.borrow_mut().rows());
    assert_eq!(commits[0].1.key, "src");
    assert_eq!(commits[0].1.parent, None);
    assert_eq!(commits[0].1.index, 1);
    assert_eq!(commits[0].1.reason, TreeReorderReason::MoveKey);
    assert!(matches!(&commits[0].1.event, Some(crate::kernel::InputEvent::Key(key)) if key.keystroke.key == "space"));
    assert!(model.borrow().grabbed().is_none());
}

#[cfg(debug_assertions)]
#[gpui::test]
fn tree_escape_during_pointer_drag_restores_rows_and_ignores_drop(cx: &mut TestAppContext) {
    use gpui::{MouseButton, point, px};

    let original = outline(&[
        ("src", 0),
        ("src/a", 1),
        ("src/lib", 1),
        ("src/lib/util.ts", 2),
        ("docs", 0),
        ("README.md", 0),
    ]);
    let model = form_model(original.clone(), Default::default());
    let controller = create_tree_controller();
    let (_, cx) = cx.add_window_view(|_, _| FlatOutline {
        options: TreeOptions {
            items: files(),
            controller: Some(controller.clone()),
            reorder: Some(model.clone()),
            ..Default::default()
        },
        parent_keys: Rc::default(),
        visible_draft: false,
    });
    settle(cx);
    let from = cx.debug_bounds("tree-item-docs").unwrap().center();
    let end = point(from.x + px(26.), from.y);
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    settle(cx);
    cx.simulate_mouse_move(
        point(from.x + px(8.), from.y),
        MouseButton::Left,
        Modifiers::default(),
    );
    cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
    settle(cx);
    assert_eq!(model.borrow().grabbed().map(AsRef::as_ref), Some("docs"));
    assert_eq!(
        model
            .borrow_mut()
            .rows()
            .iter()
            .find(|row| row.key == "docs")
            .unwrap()
            .depth,
        1
    );
    cx.simulate_keystrokes("escape");
    cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    assert!(model.borrow().grabbed().is_none());
    assert_eq!(model.borrow_mut().rows(), original);
}

struct ObservedTree {
    options: TreeOptions,
    observed: Rc<RefCell<HashMap<SharedString, TreeItemState>>>,
}

impl gpui::Render for ObservedTree {
    fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
        fn observed_row(
            item: &TreeItemData,
            observed: &Rc<RefCell<HashMap<SharedString, TreeItemState>>>,
        ) -> AnyElement {
            let key = item.value.clone();
            let sink = observed.clone();
            TreeItem::with_props(TreeItemProps {
                value: key.clone(),
                label: Some(item.label.clone()),
                branch: item.children.is_some(),
                ..Default::default()
            })
            .with_state(move |part, state| {
                sink.borrow_mut().insert(key.clone(), state.clone());
                part
            })
            .child(TreeLabel::with_props(()).child(item.label.clone()))
            .when_some(item.children.as_ref(), |part, children| {
                part.child(
                    TreeGroup::with_props(Default::default())
                        .children(children.iter().map(|child| observed_row(child, observed))),
                )
            })
            .into_any_element()
        }

        self.observed.borrow_mut().clear();
        Tree::with_options(self.options.clone())
            .id("observed-tree")
            .aria_label("Files")
            .children(
                self.options
                    .items
                    .iter()
                    .map(|item| observed_row(item, &self.observed)),
            )
    }
}

#[gpui::test]
fn tree_item_observers_receive_expansion_selection_check_and_collapse(cx: &mut TestAppContext) {
    let controller = create_tree_controller();
    let observed = Rc::new(RefCell::new(HashMap::new()));
    let (_, cx) = cx.add_window_view(|_, _| ObservedTree {
        options: TreeOptions {
            items: files(),
            checkable: true,
            mode: TreeMode::Multiple,
            controller: Some(controller.clone()),
            ..Default::default()
        },
        observed: observed.clone(),
    });
    settle(cx);
    assert!(
        !observed
            .borrow()
            .contains_key(&SharedString::from("src/lib"))
    );
    cx.update(|window, app| {
        controller.expand("src".into(), Default::default(), window, app);
        controller.expand("src/lib".into(), Default::default(), window, app);
    });
    settle(cx);
    assert!(observed.borrow()[&SharedString::from("src")].expanded);
    assert!(
        observed
            .borrow()
            .contains_key(&SharedString::from("src/lib/util.ts"))
    );
    cx.update(|window, app| {
        controller.set_value(keys(&["src/lib"]), Default::default(), window, app);
        controller.set_checked(keys(&["src/lib/util.ts"]), Default::default(), window, app);
    });
    settle(cx);
    assert!(observed.borrow()[&SharedString::from("src/lib")].selected);
    assert_eq!(
        observed.borrow()[&SharedString::from("src/lib/util.ts")].checked,
        TreeCheckedState::Checked
    );
    cx.update(|window, app| {
        controller.collapse("src".into(), Default::default(), window, app);
    });
    settle(cx);
    assert!(!observed.borrow()[&SharedString::from("src")].expanded);
    assert!(
        !observed
            .borrow()
            .contains_key(&SharedString::from("src/lib"))
    );
}

#[cfg(debug_assertions)]
#[gpui::test]
fn tree_alt_click_expands_and_collapses_nested_branches(cx: &mut TestAppContext) {
    struct AltTree(TreeOptions);
    impl gpui::Render for AltTree {
        fn render(
            &mut self,
            _: &mut Window,
            _: &mut gpui::Context<Self>,
        ) -> impl gpui::IntoElement {
            Tree::with_options(self.0.clone())
                .id("alternate-tree")
                .child(
                    TreeItem::with_props(TreeItemProps {
                        value: "src".into(),
                        branch: true,
                        ..Default::default()
                    })
                    .child(
                        TreeIndicator::with_props(())
                            .id("src-indicator")
                            .child("Expand src"),
                    )
                    .child(
                        TreeGroup::with_props(Default::default())
                            .children(self.0.items[0].children.as_ref().unwrap().iter().map(row)),
                    ),
                )
                .children(self.0.items[1..].iter().map(row))
        }
    }
    let controller = create_tree_controller();
    let (_, cx) = cx.add_window_view(|_, _| {
        AltTree(TreeOptions {
            items: files(),
            controller: Some(controller.clone()),
            ..Default::default()
        })
    });
    settle(cx);
    let alt = Modifiers {
        alt: true,
        ..Default::default()
    };
    let first = cx
        .debug_bounds("src-indicator")
        .or_else(|| cx.debug_bounds("tree-indicator"))
        .unwrap()
        .center();
    cx.simulate_click(first, alt);
    settle(cx);
    assert_eq!(controller.get_expanded(), keys(&["src", "src/lib"]));
    cx.update(|window, app| controller.focus(Some("src/lib"), window, app));
    cx.simulate_keystrokes("alt-left");
    assert_eq!(controller.get_expanded(), keys(&["src"]));
    cx.update(|window, app| controller.focus(Some("src"), window, app));
    cx.simulate_keystrokes("alt-right");
    assert_eq!(controller.get_expanded(), keys(&["src", "src/lib"]));
    cx.simulate_click(first, alt);
    settle(cx);
    assert!(controller.get_expanded().is_empty());
    assert!(controller.get_value().is_empty());
}

#[gpui::test]
fn controlled_tree_echo_keeps_range_anchor_and_deep_expansion(cx: &mut TestAppContext) {
    let controller = create_tree_controller();
    let proposals = Rc::new(RefCell::new(Vec::new()));
    let recorded = proposals.clone();
    let expansions = Rc::new(RefCell::new(Vec::new()));
    let recorded_expansion = expansions.clone();
    let (view, cx) = cx.add_window_view(|_, _| {
        DataTree(TreeOptions {
            items: files(),
            mode: TreeMode::Multiple,
            value: Some(Vec::new()),
            expanded: Some(keys(&["src"])),
            controller: Some(controller.clone()),
            on_expanded_change: Some(Rc::new(move |value, _, _, _| {
                recorded_expansion.replace(value.to_vec());
            })),
            on_value_change: Some(Rc::new(move |value, _, _, _| {
                recorded.replace(value.to_vec());
            })),
            ..Default::default()
        })
    });
    settle(cx);
    cx.update(|window, app| controller.focus(Some("src"), window, app));
    for key in ["shift-down", "shift-down", "shift-up"] {
        cx.simulate_keystrokes(key);
        let mut value = proposals.take();
        value.sort();
        view.update(cx, |view, cx| {
            view.0.value = Some(value);
            cx.notify();
        });
        settle(cx);
    }
    assert_eq!(controller.get_value(), keys(&["src", "src/a"]));
    cx.update(|window, app| {
        controller.expand_all(Default::default(), window, app);
    });
    let requested = expansions.take();
    assert_eq!(requested, keys(&["src", "src/lib"]));
    view.update(cx, |view, cx| {
        view.0.expanded = Some(requested);
        view.0.items = lazy_items(true);
        cx.notify();
    });
    settle(cx);
    let requested = expansions.take();
    assert!(requested.contains(&"remote".into()));
    view.update(cx, |view, cx| {
        view.0.expanded = Some(requested);
        cx.notify();
    });
    settle(cx);
    assert!(controller.is_expanded(&"remote".into()));
}

#[gpui::test]
fn keyboard_reorder_cancels_and_commits_nesting(cx: &mut TestAppContext) {
    let original = outline(&[
        ("src", 0),
        ("src/a", 1),
        ("src/lib", 1),
        ("src/lib/util.ts", 2),
        ("docs", 0),
        ("README.md", 0),
    ]);
    let model = form_model(
        original.clone(),
        crate::drag_and_drop::TreeReorderOptions {
            max_depth: Some(Box::new(|| 2)),
            ..Default::default()
        },
    );
    let controller = create_tree_controller();
    let (_, cx) = cx.add_window_view(|_, _| FlatOutline {
        options: TreeOptions {
            items: files(),
            controller: Some(controller.clone()),
            reorder: Some(model.clone()),
            ..Default::default()
        },
        parent_keys: Rc::default(),
        visible_draft: false,
    });
    settle(cx);
    cx.update(|window, app| controller.focus(Some("docs"), window, app));
    cx.simulate_keystrokes("space right escape");
    assert_eq!(model.borrow_mut().rows(), original);
    cx.simulate_keystrokes("space right space");
    let mut moved = model.borrow_mut();
    assert_eq!(
        moved
            .rows()
            .iter()
            .find(|row| row.key == "docs")
            .unwrap()
            .depth,
        1
    );
    assert!(moved.grabbed().is_none());
}

#[cfg(debug_assertions)]
#[gpui::test]
fn pointer_tree_reorder_uses_row_middles_and_indent_steps(cx: &mut TestAppContext) {
    use crate::drag_and_drop::{TreeReorderOptions, TreeReorderReason};
    use gpui::{MouseButton, point, px};
    let items = vec![
        leaf("inbox"),
        TreeItemData {
            children: Some(vec![
                TreeItemData {
                    children: Some(vec![leaf("copy")]),
                    ..leaf("site")
                },
                leaf("app"),
            ]),
            ..leaf("projects")
        },
        leaf("archive"),
    ];
    let commits = Rc::new(RefCell::new(Vec::new()));
    let log = commits.clone();
    let model = form_model(
        outline(&[
            ("inbox", 0),
            ("projects", 0),
            ("site", 1),
            ("copy", 2),
            ("app", 1),
            ("archive", 0),
        ]),
        TreeReorderOptions {
            set: Some(Box::new(move |_, change| {
                log.borrow_mut().push(change.clone());
                true
            })),
            ..Default::default()
        },
    );
    let (_, cx) = cx.add_window_view(|_, _| FlatOutline {
        options: TreeOptions {
            items,
            default_expanded: keys(&["projects", "site"]),
            reorder: Some(model.clone()),
            ..Default::default()
        },
        parent_keys: Rc::default(),
        visible_draft: false,
    });
    settle(cx);
    let from = cx.debug_bounds("tree-item-archive").unwrap().center();
    let copy = cx.debug_bounds("tree-item-copy").unwrap().center();
    let y = copy.y + px(4.);
    let two = point(from.x + px(48.), y);
    let one = point(from.x + px(24.), y);
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    settle(cx);
    cx.simulate_mouse_move(
        point(from.x + px(8.), from.y),
        MouseButton::Left,
        Modifiers::default(),
    );
    cx.simulate_mouse_move(two, MouseButton::Left, Modifiers::default());
    settle(cx);
    let draft = |depth| {
        let mut model = model.borrow_mut();
        let rows = model.rows();
        let index = rows.iter().position(|row| row.key == "archive").unwrap();
        assert_eq!(rows[index - 1].key, "copy");
        assert_eq!(rows[index].depth, depth);
        assert_eq!(rows[index + 1].key, "app");
    };
    draft(2);
    cx.simulate_mouse_move(one, MouseButton::Left, Modifiers::default());
    settle(cx);
    draft(1);
    cx.simulate_mouse_up(one, MouseButton::Left, Modifiers::default());
    let commits = commits.borrow();
    assert_eq!(commits.len(), 1);
    assert_eq!(commits[0].key, "archive");
    assert_eq!(commits[0].parent.as_deref(), Some("projects"));
    assert_eq!(commits[0].index, 1);
    assert_eq!(commits[0].reason, TreeReorderReason::Drag);
    assert!(matches!(&commits[0].event, Some(crate::kernel::InputEvent::MouseMove(event)) if event.position == one));
}

#[gpui::test]
fn tree_checked_strategies_report_and_toggle_branches(cx: &mut TestAppContext) {
    type Strategy = TreeCheckStrategy;
    for (strategy, expected) in [
        (Strategy::Leaf, &["src/a", "src/lib/util.ts"][..]),
        (
            Strategy::Branch,
            &["src", "src/a", "src/lib", "src/lib/util.ts"],
        ),
        (Strategy::Trunk, &["src"]),
        (Strategy::Independent, &["src"]),
    ] {
        let controller = create_tree_controller();
        let (_, cx) = cx.add_window_view(|_, _| {
            let mut items = files();
            items.push(TreeItemData {
                children: Some(Vec::new()),
                ..leaf("empty")
            });
            DataTree(TreeOptions {
                items,
                controller: Some(controller.clone()),
                checkable: true,
                check_strategy: strategy,
                mode: TreeMode::None,
                default_expanded: keys(&["src"]),
                ..Default::default()
            })
        });
        settle(cx);
        cx.update(|window, app| controller.focus(Some("src"), window, app));
        press(cx, "space");
        assert_eq!(controller.get_checked(), keys(expected));
        assert_eq!(
            controller.checked_state(&"src".into()),
            TreeCheckedState::Checked
        );
        assert_eq!(
            controller.checked_state(&"src/a".into()),
            if strategy == Strategy::Independent {
                TreeCheckedState::Unchecked
            } else {
                TreeCheckedState::Checked
            }
        );
        press(cx, "space");
        assert!(controller.get_checked().is_empty());
        cx.update(|window, app| {
            controller.set_checked(keys(&["empty"]), Default::default(), window, app);
        });
        assert_eq!(
            controller.checked_state(&"empty".into()),
            TreeCheckedState::Checked
        );
        if strategy == Strategy::Independent {
            cx.update(|window, app| {
                controller.set_checked(keys(&["src"]), Default::default(), window, app);
                controller.focus(Some("src/a"), window, app);
            });
            press(cx, "space");
            assert_eq!(controller.get_checked(), keys(&["src", "src/a"]));
            cx.update(|window, app| controller.focus(Some("src"), window, app));
            press(cx, "space");
            assert_eq!(controller.get_checked(), keys(&["src/a"]));
        } else {
            cx.update(|window, app| {
                controller.set_checked(keys(&["src/a", "docs"]), Default::default(), window, app);
            });
            assert_eq!(
                controller.checked_state(&"src".into()),
                TreeCheckedState::Indeterminate
            );
            press(cx, "space");
            assert!(controller.get_checked().contains(&"docs".into()));
            assert_eq!(
                controller.checked_state(&"src".into()),
                TreeCheckedState::Checked
            );
        }
    }
}

#[test]
fn tree_collection_unknown_key_has_no_node_children_or_position() {
    let data = files();
    let tree =
        create_tree_collection(tree_data_nodes(&data).into_iter().map(|(node, _)| node)).unwrap();
    let key = "missing".into();
    assert!(!tree.has(&key));
    assert!(tree.children(Some(&key)).is_empty());
    assert_eq!(tree.position(&key), crate::lists::TreePosition::default());
    assert_eq!(tree.level(&key), 1);
}

#[gpui::test]
fn tree_committed_drop_stays_visible_until_owner_applies_saved_rows(cx: &mut TestAppContext) {
    use crate::drag_and_drop::TreeReorderOptions;
    let original = outline(&[
        ("src", 0),
        ("src/a", 1),
        ("src/lib", 1),
        ("src/lib/util.ts", 2),
        ("docs", 0),
        ("README.md", 0),
    ]);
    let dropped = outline(&[
        ("docs", 0),
        ("src", 0),
        ("src/a", 1),
        ("src/lib", 1),
        ("src/lib/util.ts", 2),
        ("README.md", 0),
    ]);
    let authoritative = Rc::new(RefCell::new(original.clone()));
    let applied = authoritative.clone();
    let commits = Rc::new(RefCell::new(Vec::new()));
    let recorded = commits.clone();
    let model = form_model(
        original.clone(),
        TreeReorderOptions {
            key: Some(Box::new(move || authoritative.borrow().clone())),
            set: Some(Box::new(move |rows, _| {
                recorded.borrow_mut().push(rows.to_vec());
                true
            })),
            ..Default::default()
        },
    );
    let controller = create_tree_controller();
    let (view, cx) = cx.add_window_view(|_, _| FlatOutline {
        options: TreeOptions {
            items: files(),
            default_expanded: keys(&["src", "src/lib"]),
            controller: Some(controller.clone()),
            reorder: Some(model.clone()),
            ..Default::default()
        },
        parent_keys: Rc::default(),
        visible_draft: true,
    });
    settle(cx);
    cx.update(|window, app| controller.focus(Some("src"), window, app));
    cx.simulate_keystrokes("space down space");
    settle(cx);
    assert_eq!(*applied.borrow(), original);
    assert_eq!(model.borrow_mut().rows(), dropped);
    assert_eq!(commits.borrow().as_slice(), std::slice::from_ref(&dropped));
    #[cfg(debug_assertions)]
    assert!(
        cx.debug_bounds("tree-item-docs").unwrap().top()
            < cx.debug_bounds("tree-item-src").unwrap().top()
    );
    applied.replace(dropped.clone());
    view.update(cx, |_, cx| cx.notify());
    settle(cx);
    assert_eq!(model.borrow_mut().rows(), dropped);
    assert_eq!(commits.borrow().len(), 1);
}

#[gpui::test]
fn deferred_tree_step_requests_controlled_selection_when_child_renders(cx: &mut TestAppContext) {
    let controller = create_tree_controller();
    let requests = Rc::new(RefCell::new(Vec::new()));
    let recorded = requests.clone();
    let (view, cx) = cx.add_window_view(|_, _| {
        DataTree(TreeOptions {
            items: lazy_items(false),
            activation: TreeActivation::Automatic,
            value: Some(Vec::new()),
            controller: Some(controller.clone()),
            on_value_change: Some(Rc::new(move |value, details, _, _| {
                recorded.borrow_mut().push((value.to_vec(), details.reason));
            })),
            ..Default::default()
        })
    });
    settle(cx);
    cx.update(|window, app| controller.focus(Some("remote"), window, app));
    cx.simulate_keystrokes("right right");
    assert!(requests.borrow().is_empty());
    view.update(cx, |view, cx| {
        view.0.items = lazy_items(true);
        cx.notify();
    });
    settle(cx);
    assert!(has_focus(&controller, "child", cx));
    assert!(controller.get_value().is_empty());
    assert_eq!(
        *requests.borrow(),
        [(keys(&["child"]), TreeValueChangeReason::ListNavigation)]
    );
    view.update(cx, |view, cx| {
        view.0.value = Some(keys(&["child"]));
        cx.notify();
    });
    settle(cx);
    assert_eq!(controller.get_value(), keys(&["child"]));
    assert_eq!(requests.borrow().len(), 1);
}

#[gpui::test]
fn tree_expanded_proposals_deduplicate_in_first_occurrence_order(cx: &mut TestAppContext) {
    let controller = create_tree_controller();
    let changes = Rc::new(RefCell::new(Vec::new()));
    let observed = changes.clone();
    let (_, cx) = cx.add_window_view(|_, _| {
        DataTree(TreeOptions {
            items: files(),
            controller: Some(controller.clone()),
            on_expanded_change: Some(Rc::new(move |value, details, _, _| {
                observed.borrow_mut().push((value.to_vec(), details.reason));
            })),
            ..Default::default()
        })
    });
    settle(cx);
    cx.update(|window, cx| {
        let repeated = keys(&["src/lib", "src", "src/lib", "src"]);
        let options = TreeChangeOptions::default();
        assert!(controller.set_expanded(repeated.clone(), options.clone(), window, cx));
        assert_eq!(controller.get_expanded(), keys(&["src/lib", "src"]));
        assert!(!controller.set_expanded(repeated, options, window, cx));
    });
    assert_eq!(
        *changes.borrow(),
        [(
            keys(&["src/lib", "src"]),
            TreeExpandedChangeReason::Imperative
        )]
    );
}

#[gpui::test]
fn hidden_tree_group_retains_children_for_a_search_expansion(cx: &mut TestAppContext) {
    let controller = create_tree_controller();
    let attempts = Rc::new(std::cell::Cell::new(0));
    let calls = attempts.clone();
    let (_, cx) = cx.add_window_view(|_, _| {
        DataTree(TreeOptions {
            items: files(),
            controller: Some(controller.clone()),
            hidden_until_found: true,
            on_expanded_change: Some(Rc::new(move |expanded, details, _, _| {
                assert_eq!(details.reason, TreeExpandedChangeReason::FindInPage);
                assert_eq!(expanded, ["src"]);
                if calls.replace(calls.get() + 1) == 0 {
                    details.cancel();
                }
            })),
            ..Default::default()
        })
    });
    settle(cx);
    let api = controller.0.instance().unwrap();
    assert!(api.context.parts().get("item", "src/a").is_some());
    for accept in [false, true] {
        cx.update(|window, cx| {
            assert_eq!(
                controller.expand(
                    "src".into(),
                    TreeChangeOptions {
                        reason: Some(TreeExpandedChangeReason::FindInPage),
                        event: None
                    },
                    window,
                    cx
                ),
                accept
            )
        });
        settle(cx);
        assert_eq!(api.is_expanded(&"src".into()), accept);
    }
    assert_eq!(attempts.get(), 2);
}

#[gpui::test]
fn tree_group_retention_overrides_follow_live_options(cx: &mut TestAppContext) {
    struct RetainedTree {
        options: TreeOptions,
        group: TreeGroupProps,
    }

    impl gpui::Render for RetainedTree {
        fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
            Tree::with_options(self.options.clone())
                .id("retained-tree")
                .child(
                    TreeItem::with_props(TreeItemProps {
                        value: "src".into(),
                        branch: true,
                        ..Default::default()
                    })
                    .child(
                        TreeGroup::with_props(self.group.clone()).child(
                            TreeItem::with_props(TreeItemProps {
                                value: "src/a".into(),
                                ..Default::default()
                            })
                            .child(gpui::div().child("a")),
                        ),
                    ),
                )
        }
    }

    let controller = create_tree_controller();
    let (view, cx) = cx.add_window_view(|_, _| RetainedTree {
        options: TreeOptions {
            controller: Some(controller.clone()),
            items: files(),
            ..Default::default()
        },
        group: TreeGroupProps::default(),
    });
    cx.simulate_accessibility_activation();
    settle(cx);
    let api = controller.0.instance().unwrap();
    for (findable, own_findable, own_keep, present) in [
        (false, None, None, false),
        (true, None, None, true),
        (true, Some(false), None, false),
        (true, Some(false), Some(true), true),
        (false, Some(true), Some(false), true),
        (false, None, None, false),
    ] {
        view.update(cx, |view, cx| {
            view.options.hidden_until_found = findable;
            view.group.hidden_until_found = own_findable;
            view.group.keep_mounted = own_keep;
            cx.notify();
        });
        settle(cx);
        assert!(!controller.is_expanded(&"src".into()));
        assert_eq!(
            api.context.parts().get("item", "src/a").is_some(),
            present,
            "root {findable:?}, group {own_findable:?}, kept {own_keep:?}",
        );
    }
    cx.update(|window, cx| {
        assert!(controller.expand("src".into(), Default::default(), window, cx));
    });
    settle(cx);
    assert!(api.context.parts().get("item", "src/a").is_some());
    let tree: serde_json::Value = cx
        .update(|window, _| serde_json::from_str(&window.debug_a11y_tree_json().unwrap()).unwrap());
    assert!(tree["nodes"].as_object().unwrap().values()
        .any(|node| node["aria"]["role"] == "Group"));
}

#[gpui::test]
fn tree_branch_announcement_requires_focused_apple_row_and_uses_bound_label(
    cx: &mut TestAppContext,
) {
    use crate::platform::{ShortcutPlatform, set_platform};

    struct AnnouncingTree {
        options: TreeOptions,
        icon_label: bool,
    }

    impl gpui::Render for AnnouncingTree {
        fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
            let label = TreeLabel::with_props(()).aria_label("Source folder");
            let label = if self.icon_label {
                label
            } else {
                label.child(" Visible  label ")
            };
            Tree::with_options(self.options.clone())
                .id("announcing-tree")
                .child(
                    TreeItem::with_props(TreeItemProps {
                        value: "src".into(),
                        label: Some("Item fallback".into()),
                        branch: true,
                        ..Default::default()
                    })
                    .child(label),
                )
        }
    }

    let controller = create_tree_controller();
    let announcements = Rc::new(RefCell::new(Vec::new()));
    let observed = announcements.clone();
    let (view, cx) = cx.add_window_view(|_, _| AnnouncingTree {
        options: TreeOptions {
            controller: Some(controller.clone()),
            items: files(),
            announcement: Some(Rc::new(move |change| {
                observed.borrow_mut().push(change.clone());
                None
            })),
            ..Default::default()
        },
        icon_label: false,
    });
    settle(cx);
    cx.update(|window, cx| {
        set_platform(cx, ShortcutPlatform::Apple);
        assert!(controller.expand("src".into(), Default::default(), window, cx));
        assert!(announcements.borrow().is_empty());
        controller.focus(Some("src"), window, cx);
        set_platform(cx, ShortcutPlatform::Other);
        assert!(controller.collapse("src".into(), Default::default(), window, cx));
        assert!(announcements.borrow().is_empty());
        set_platform(cx, ShortcutPlatform::Apple);
        assert!(controller.expand("src".into(), Default::default(), window, cx));
    });
    view.update(cx, |view, cx| {
        view.icon_label = true;
        cx.notify();
    });
    settle(cx);
    cx.update(|window, cx| {
        assert!(controller.collapse("src".into(), Default::default(), window, cx));
    });
    assert_eq!(
        *announcements.borrow(),
        [
            TreeAnnouncement {
                r#type: TreeAnnouncementType::Expanded,
                value: "src".into(),
                label: "Visible label".into(),
            },
            TreeAnnouncement {
                r#type: TreeAnnouncementType::Collapsed,
                value: "src".into(),
                label: "Source folder".into(),
            },
        ]
    );
}
