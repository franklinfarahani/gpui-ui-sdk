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
            default_value: Some("a".into()),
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
fn segmented_focus_skips_the_disabled_checked_option(cx: &mut TestAppContext) {
    let controller = create_segmented_control_controller();
    let (_, visual) = cx.add_window_view(|_, _| {
        View(SegmentedControlOptions {
            controller: Some(controller.clone()),
            default_value: Some("b".into()),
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
            default_value: Some("a".into()),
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
            default_value: Some("a".into()),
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
