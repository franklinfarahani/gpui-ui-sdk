use super::*;
use gpui::{Context, Modifiers, Render, TestAppContext, div, prelude::*, px};

struct Fixture {
    tooltip: Tooltip,
    trigger: FocusHandle,
    content: FocusHandle,
    mode: Option<TooltipType>,
    toggleable: bool,
    close_on_press: bool,
}

impl Render for Fixture {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl gpui::IntoElement {
        self.tooltip.configure(
            TooltipOptions {
                r#type: self.mode,
                shortcut: Some("ctrl+h".into()),
                toggleable: self.toggleable,
                close_on_press: self.close_on_press,
                ..Default::default()
            },
            window,
            cx,
        );
        let trigger = TooltipTrigger::bind(
            Some(&self.tooltip),
            "help".into(),
            self.trigger.clone(),
            None,
            TooltipTriggerProps {
                label: Some("Open support".into()),
                text: Some("Help".into()),
                ..Default::default()
            },
            window,
            cx,
            |_| {
                div()
                    .id("help")
                    .role(gpui::Role::Button)
                    .debug_selector(|| "help-trigger".to_owned())
                    .h(px(35.))
                    .w(px(85.))
            },
        );
        let content = TooltipContent::bind(
            &self.tooltip,
            self.content.clone(),
            TooltipContentProps::default(),
            window,
            cx,
            |_| div().h(px(25.)).w(px(85.)).child("Help"),
        );
        div().pt_8().child(trigger).children(content)
    }
}

#[gpui::test]
fn a_toggleable_tooltip_opens_and_closes_on_press(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|window, cx| Fixture {
        tooltip: Tooltip::new(Default::default(), window, cx),
        trigger: cx.focus_handle().tab_stop(true),
        content: cx.focus_handle(),
        mode: None,
        toggleable: true,
        close_on_press: true,
    });
    let trigger = cx.debug_bounds("help-trigger").unwrap().center();
    cx.simulate_click(trigger, Modifiers::default());
    view.read_with(cx, |view, _| assert!(view.tooltip.api().is_open()));
    cx.simulate_click(trigger, Modifiers::default());
    view.read_with(cx, |view, _| assert!(!view.tooltip.api().is_open()));
}

#[gpui::test]
fn a_closed_tooltip_exposes_its_text_without_owning_expansion(cx: &mut TestAppContext) {
    for mode in [
        None,
        Some(TooltipType::Label),
        Some(TooltipType::Description),
    ] {
        let (_, cx) = cx.add_window_view(|window, cx| Fixture {
            tooltip: Tooltip::new(Default::default(), window, cx),
            trigger: cx.focus_handle().tab_stop(true),
            content: cx.focus_handle(),
            mode,
            toggleable: false,
            close_on_press: true,
        });
        cx.simulate_accessibility_activation();
        crate::testing::settle(cx);
        cx.update(|window, _| {
            let tree: serde_json::Value =
                serde_json::from_str(&window.debug_a11y_tree_json().unwrap()).unwrap();
            let button = tree["nodes"]
                .as_object()
                .unwrap()
                .values()
                .find(|row| row["aria"]["role"] == "Button")
                .unwrap();
            let aria = &button["aria"];
            assert!(aria["expanded"].is_null());
            assert_eq!(aria["keyboard_shortcut"], "Control+H");
            if mode == Some(TooltipType::Label) {
                assert_eq!(aria["label"], "Help");
                assert!(aria["description"].is_null());
            } else {
                assert_eq!(aria["label"], "Open support");
                assert_eq!(aria["description"], "Help");
            }
        });
    }
}
