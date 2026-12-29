use super::*;
use gpui::{Context, Render, TestAppContext, prelude::*, px};

struct View(SegmentedControlOptions);

impl Render for View {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        SegmentedControl::with_options(self.0.clone())
            .flex()
            .flex_col()
            .h(px(72.))
            .child(SegmentedControlItem::new("a").h(px(24.)).child("A"))
            .child(
                SegmentedControlItem::new("b")
                    .disabled(true)
                    .h(px(24.))
                    .child("B"),
            )
            .child(SegmentedControlItem::new("c").h(px(24.)).child("C"))
            .child(SegmentedControlIndicator::new().follow_hover(true))
    }
}

#[gpui::test]
fn segmented_group_publishes_orientation_and_checks_the_radio_reached(cx: &mut TestAppContext) {
    let controller = create_segmented_control_controller();
    let (_, visual) = cx.add_window_view(|_, _| {
        View(SegmentedControlOptions {
            controller: Some(controller.clone()),
            default_value: Some(Some("a".into())),
            orientation: SegmentedControlOrientation::Vertical,
            ..Default::default()
        })
    });
    visual.update(|window, cx| controller.focus(window, cx));
    visual.simulate_keystrokes("right");
    assert_eq!(controller.get_value().as_deref(), Some("c"));
    let instance = controller.0.instance().unwrap();
    assert_eq!(instance.direction.get(), SegmentedControlDirection::Down);
    visual.simulate_accessibility_activation();
    let tree = visual
        .update(|window, _| window.debug_a11y_tree_json())
        .unwrap();
    assert!(
        tree.contains("Vertical") && tree.contains("RadioGroup"),
        "{tree}"
    );
}

#[gpui::test]
fn segmented_control_arrows_wrap_unless_loop_is_false(cx: &mut TestAppContext) {
    for loop_option in [None, Some(false), Some(true)] {
        let controller = create_segmented_control_controller();
        let (_, visual) = cx.add_window_view(|_, _| {
            View(SegmentedControlOptions {
                controller: Some(controller.clone()),
                default_value: Some(Some("c".into())),
                r#loop: loop_option,
                ..Default::default()
            })
        });
        visual.update(|window, cx| controller.focus(window, cx));
        visual.simulate_keystrokes("right");
        let expected = if loop_option == Some(false) { "c" } else { "a" };
        assert_eq!(controller.get_value().as_deref(), Some(expected));
    }
}

#[gpui::test]
fn segmented_focus_skips_the_disabled_checked_option(cx: &mut TestAppContext) {
    let controller = create_segmented_control_controller();
    let (_, visual) = cx.add_window_view(|_, _| {
        View(SegmentedControlOptions {
            controller: Some(controller.clone()),
            default_value: Some(Some("b".into())),
            ..Default::default()
        })
    });
    visual.update(|window, cx| {
        controller.focus(window, cx);
        let instance = controller.0.instance().unwrap();
        let first = instance.context.parts().get("item", "a").unwrap();
        assert!(first.focus().is_focused(window));
        assert!(!controller.set_value(Some("b".into()), Default::default(), cx));
    });
}

#[gpui::test]
fn read_only_segmented_control_moves_focus_without_changing_selection(cx: &mut TestAppContext) {
    let controller = create_segmented_control_controller();
    let (_, visual) = cx.add_window_view(|_, _| {
        View(SegmentedControlOptions {
            controller: Some(controller.clone()),
            default_value: Some(Some("a".into())),
            read_only: true,
            ..Default::default()
        })
    });
    visual.update(|window, cx| controller.focus(window, cx));
    visual.simulate_keystrokes("down");
    let instance = controller.0.instance().unwrap();
    visual.update(|window, _| {
        assert!(
            instance
                .context
                .parts()
                .get("item", "c")
                .unwrap()
                .focus()
                .is_focused(window)
        )
    });
    assert_eq!(controller.get_value().as_deref(), Some("a"));
}

struct ToolbarView {
    toolbar: crate::toolbar::ToolbarController,
    controller: SegmentedControlController,
    disabled: bool,
}

impl Render for ToolbarView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        use crate::toolbar::{Toolbar, ToolbarButton};
        let segment = |key: &'static str| SegmentedControlItem::new(key).child(key);
        Toolbar::new()
            .id("tool-palette")
            .controller(self.toolbar.clone())
            .disabled(self.disabled)
            .child(ToolbarButton::new().key("undo").child("Undo"))
            .child(
                SegmentedControl::new()
                    .id("tool-selection")
                    .controller(&self.controller)
                    .required(true)
                    .default_value("draw")
                    .child(segment("select"))
                    .child(segment("draw"))
                    .child(segment("erase")),
            )
            .child(ToolbarButton::new().key("redo").child("Redo"))
    }
}

#[gpui::test]
fn segmented_items_join_toolbar_arrows_and_keep_activation_separate(cx: &mut TestAppContext) {
    let controller = create_segmented_control_controller();
    let toolbar = crate::toolbar::create_toolbar_controller();
    let mut visual = crate::testing::mount(cx, |_, _| ToolbarView {
        toolbar: toolbar.clone(),
        controller: controller.clone(),
        disabled: false,
    });
    let tree = visual.accessibility_tree().unwrap();
    assert_eq!(tree["frame"]["tab_stop_count"], 1);
    let (first, expected) = visual.context().update(|window, cx| {
        window.focus_next(cx);
        let first = window.focused(cx);
        toolbar.focus(window, cx);
        (first, window.focused(cx))
    });
    assert_eq!(first, expected);
    visual.keys("right");
    let instance = controller.0.instance().unwrap();
    let select = instance.context.parts().get("item", "select").unwrap();
    assert!(visual.read(|_, window, _| select.focus().is_focused(window)));
    assert_eq!(controller.get_value().as_deref(), Some("draw"));
    visual.keys("space");
    assert_eq!(controller.get_value().as_deref(), Some("select"));
    visual.keys("right right");
    let erase = instance.context.parts().get("item", "erase").unwrap();
    assert!(visual.read(|_, window, _| erase.focus().is_focused(window)));
    assert_eq!(controller.get_value().as_deref(), Some("select"));
    visual.keys("enter");
    assert_eq!(controller.get_value().as_deref(), Some("erase"));
    visual.keys("right");
    assert!(!visual.read(|_, window, _| erase.focus().is_focused(window)));
    visual.keys("left");
    assert!(visual.read(|_, window, _| erase.focus().is_focused(window)));
}

#[gpui::test]
fn toolbar_roves_across_nested_groups_with_repeated_local_segment_keys(cx: &mut TestAppContext) {
    use crate::toolbar::{Toolbar, ToolbarGroup};

    struct Groups([SegmentedControlController; 2]);
    impl Render for Groups {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let group = |outer, controller| {
                ToolbarGroup::new().id(outer).child(
                    SegmentedControl::new()
                        .id("tools")
                        .controller(controller)
                        .child(
                            SegmentedControlItem::new("draw")
                                .id("draw")
                                .w(px(60.))
                                .h(px(28.))
                                .child("Draw"),
                        ),
                )
            };
            Toolbar::new()
                .id("repeated-control-keys")
                .flex()
                .child(group("left-tools", &self.0[0]))
                .child(
                    ToolbarGroup::new()
                        .id("nested-tools")
                        .child(group("right-tools", &self.0[1])),
                )
        }
    }

    let controllers = std::array::from_fn(|_| create_segmented_control_controller());
    let mut view = crate::testing::mount(cx, |_, _| Groups(controllers.clone()));
    let handles = controllers.each_ref().map(|controller| {
        controller
            .0
            .instance()
            .unwrap()
            .context
            .parts()
            .get("item", "draw")
            .unwrap()
            .focus()
            .clone()
    });
    assert_ne!(handles[0], handles[1]);
    view.context()
        .update(|window, cx| handles[0].focus(window, cx));
    view.keys("right");
    assert!(
        view.read(|_, window, _| handles[1].is_focused(window)),
        "expected focus to advance to the second group after Right"
    );
    assert_eq!(
        view.accessibility_tree().unwrap()["frame"]["tab_stop_count"],
        1
    );
    view.keys("space");
    assert_eq!(controllers[0].get_value(), None);
    assert_eq!(controllers[1].get_value().as_deref(), Some("draw"));
}

#[gpui::test]
fn segmented_items_remain_focusable_in_disabled_toolbar(cx: &mut TestAppContext) {
    let controller = create_segmented_control_controller();
    let toolbar = crate::toolbar::create_toolbar_controller();
    let mut visual = crate::testing::mount(cx, |_, _| ToolbarView {
        toolbar: toolbar.clone(),
        controller: controller.clone(),
        disabled: true,
    });
    visual
        .context()
        .update(|window, cx| toolbar.focus(window, cx));
    visual.keys("right space enter");
    let instance = controller.0.instance().unwrap();
    let select = instance.context.parts().get("item", "select").unwrap();
    assert!(visual.read(|_, window, _| select.focus().is_focused(window)));
    assert!(instance.disabled());
    assert!(!instance.required());
    assert_eq!(controller.get_value().as_deref(), Some("draw"));
}

#[gpui::test]
fn orientation_changes_reach_root_and_indicator(cx: &mut TestAppContext) {
    use crate::kernel::{BaseSlotProps, define_primitive};
    cx.update(|cx| {
        let make = define_primitive::<SegmentedControlApi>();
        let instance = make.create("segments", SegmentedControlOptions::default());
        let root = instance
            .part::<(), SegmentedControlState>("root", BaseSlotProps::default(), Rc::new(()), cx)
            .unwrap();
        let indicator = instance
            .part::<SegmentedControlIndicatorProps, SegmentedControlIndicatorState>(
                "indicator",
                BaseSlotProps::default(),
                Rc::default(),
                cx,
            )
            .unwrap();
        assert_eq!(
            crate::kernel::part_state(&root).orientation,
            SegmentedControlOrientation::Horizontal
        );
        assert_eq!(
            crate::kernel::part_state(&indicator).orientation,
            SegmentedControlOrientation::Horizontal
        );
        instance.set_options(SegmentedControlOptions {
            orientation: SegmentedControlOrientation::Vertical,
            ..Default::default()
        });
        assert_eq!(
            crate::kernel::part_state(&root).orientation,
            SegmentedControlOrientation::Vertical
        );
        assert_eq!(
            crate::kernel::part_state(&indicator).orientation,
            SegmentedControlOrientation::Vertical
        );
    });
}

#[gpui::test]
fn segmented_indicator_tracks_hover_without_changing_value(cx: &mut TestAppContext) {
    let controller = create_segmented_control_controller();
    let mut visual = crate::testing::mount(cx, |_, _| {
        View(SegmentedControlOptions {
            controller: Some(controller.clone()),
            default_value: Some(Some("a".into())),
            ..Default::default()
        })
    });
    let instance = controller.0.instance().unwrap();
    let selected = instance.geometry.get().expect("selected item was measured");
    let other = instance
        .context
        .parts()
        .get("item", "c")
        .unwrap()
        .bounds()
        .unwrap();
    visual.hover(other.center());
    assert!(instance.geometry.get().unwrap().origin.y > selected.origin.y);
    assert_eq!(controller.get_value().as_deref(), Some("a"));
    visual.hover(gpui::point(px(10.), px(160.)));
    assert_eq!(instance.geometry.get(), Some(selected));
}

#[gpui::test]
fn segmented_rtl_and_unavailable_form_items(cx: &mut TestAppContext) {
    let controller = create_segmented_control_controller();
    let (_, visual) = cx.add_window_view(|_, _| {
        View(SegmentedControlOptions {
            controller: Some(controller.clone()),
            default_value: Some(Some("a".into())),
            rtl: true,
            r#loop: Some(false),
            required: true,
            name: Some("choice".into()),
            ..Default::default()
        })
    });
    visual.update(|window, cx| controller.focus(window, cx));
    // Horizontal arrows skip the disabled item in both directions.
    visual.simulate_keystrokes("left");
    assert_eq!(controller.get_value().as_deref(), Some("c"));
    visual.simulate_keystrokes("right");
    assert_eq!(controller.get_value().as_deref(), Some("a"));
    visual.simulate_keystrokes("left");
    assert_eq!(controller.get_value().as_deref(), Some("c"));
    visual.update(|_, cx| {
        let instance = controller.0.instance().unwrap();
        let entries = || {
            let mut data = FormData::default();
            Control::entries(instance.as_ref(), &mut data);
            data
        };
        assert_eq!(
            entries()
                .get("choice")
                .and_then(crate::forms::FormValue::as_text)
                .map(|v| v.as_str()),
            Some("c")
        );
        assert!(Control::validity(instance.as_ref()).is_valid());
        assert!(controller.set_value(Some("absent".into()), Default::default(), cx));
        assert!(entries().iter().next().is_none());
        assert!(!Control::validity(instance.as_ref()).is_valid());
        instance.set_options(SegmentedControlOptions {
            value: Some(Some("b".into())),
            name: Some("choice".into()),
            required: true,
            ..Default::default()
        });
        assert!(entries().iter().next().is_none());
        assert!(!Control::validity(instance.as_ref()).is_valid());
    });
}

#[gpui::test]
fn segmented_control_remembers_the_last_delivered_reset_default(cx: &mut TestAppContext) {
    struct EmptyView;
    impl Render for EmptyView {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            gpui::div()
        }
    }
    let (_, visual) = cx.add_window_view(|_, _| EmptyView);
    visual.update(|window, cx| {
        let requests = Rc::new(std::cell::RefCell::new(Vec::new()));
        let sent = requests.clone();
        let controlled = crate::kernel::define_primitive::<SegmentedControlApi>().create(
            "controlled-reset",
            SegmentedControlOptions {
                value: Some(Some("a".into())),
                default_value: Some(None),
                on_value_change: Some(Rc::new(move |value, _| {
                    sent.borrow_mut().push(value.clone())
                })),
                ..Default::default()
            },
        );
        Control::reset(controlled.as_ref(), window, cx);
        assert_eq!(*requests.borrow(), [None]);
        let instance = crate::kernel::define_primitive::<SegmentedControlApi>().create(
            "reset-check",
            SegmentedControlOptions {
                default_value: Some(Some("a".into())),
                ..Default::default()
            },
        );
        instance.set_options(SegmentedControlOptions {
            default_value: Some(Some("c".into())),
            ..Default::default()
        });
        instance.set_options(SegmentedControlOptions::default());
        Control::reset(instance.as_ref(), window, cx);
        assert_eq!(instance.get_value(), Some("c".into()));
        instance.set_options(SegmentedControlOptions {
            default_value: Some(None),
            ..Default::default()
        });
        instance.set_options(SegmentedControlOptions::default());
        Control::reset(instance.as_ref(), window, cx);
        assert_eq!(instance.get_value(), None);
    });
}

#[gpui::test]
fn segmented_items_keep_arrow_navigation_when_the_toolbar_mounts_later(cx: &mut TestAppContext) {
    struct LateToolbar {
        controller: SegmentedControlController,
        joined: bool,
    }

    impl Render for LateToolbar {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let group = SegmentedControl::new()
                .id("tools")
                .controller(&self.controller)
                .default_value("draw")
                .children(
                    ["select", "draw", "erase"]
                        .map(|key| SegmentedControlItem::new(key).child(key)),
                );
            if self.joined {
                crate::toolbar::Toolbar::new()
                    .id("late-toolbar")
                    .child(group)
                    .into_any_element()
            } else {
                group.into_any_element()
            }
        }
    }
    let controller = create_segmented_control_controller();
    let mut view = crate::testing::mount(cx, |_, _| LateToolbar {
        controller: controller.clone(),
        joined: false,
    });
    assert_eq!(controller.get_value().as_deref(), Some("draw"));
    let root = view.root().clone();
    root.update(view.context(), |view, cx| {
        view.joined = true;
        cx.notify();
    });
    view.settle();
    let instance = controller.0.instance().unwrap();
    let item = |key| instance.context.parts().get("item", key).unwrap();
    view.context()
        .update(|window, cx| item("select").focus().focus(window, cx));
    view.keys("right");
    assert!(view.read(|_, window, _| item("draw").focus().is_focused(window)));
    assert_eq!(
        view.accessibility_tree().unwrap()["frame"]["tab_stop_count"],
        1
    );
    view.keys("right");
    assert!(view.read(|_, window, _| item("erase").focus().is_focused(window)));
    assert_eq!(controller.get_value().as_deref(), Some("draw"));
}
