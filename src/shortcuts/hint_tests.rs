use super::*;
use crate::popover::{
    Popover, PopoverShortcut, PopoverShortcutProps, PopoverTrigger, PopoverTriggerProps,
};
use gpui::{
    Context, FocusHandle, IntoElement, ParentElement, Render, Styled, TestAppContext, div, px,
};
use std::cell::RefCell;

struct HintFixture {
    popup: Popover,
    keys: Option<gpui::SharedString>,
    registry: Entity<Shortcuts>,
    focus: FocusHandle,
    custom_child: bool,
    mounted: bool,
    rendered_text: Rc<RefCell<Option<String>>>,
}

impl Render for HintFixture {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.mounted {
            return div();
        }

        let props = PopoverTriggerProps {
            shortcut: self.keys.clone(),
            label: Some("Share report".into()),
            ..Default::default()
        };
        let text = self.rendered_text.clone();
        let custom_child = self.custom_child;
        let hint = PopoverShortcut::bind(
            Some(&props),
            PopoverShortcutProps::default(),
            cx,
            move |state| {
                let displayed = if custom_child {
                    "Custom shortcut help".to_owned()
                } else {
                    state.text
                };
                text.replace(Some(displayed.clone()));
                div()
                    .debug_selector(|| "shortcut-visible-text".into())
                    .size(px(24.))
                    .child(displayed)
                    .into_any_element()
            },
        );
        let trigger = PopoverTrigger::bind(
            Some(&self.popup),
            "share-report".into(),
            self.focus.clone(),
            None,
            props,
            window,
            cx,
            |_| div().w(px(120.)).h(px(28.)).child("Share report"),
        );
        div().child(trigger).children(hint)
    }
}

#[gpui::test]
fn mounted_trigger_and_visible_shortcut_share_keys_and_release_together(cx: &mut TestAppContext) {
    let rendered_text = Rc::new(RefCell::new(None));
    let (view, visual) = cx.add_window_view(|window, cx| HintFixture {
        popup: Popover::new(Default::default(), window, cx),
        keys: None,
        registry: SHORTCUTS(window, cx),
        focus: cx.focus_handle(),
        custom_child: false,
        mounted: true,
        rendered_text: rendered_text.clone(),
    });
    crate::popups::LAST_HINT_HIDDEN.set(None);
    visual.simulate_accessibility_activation();
    crate::testing::settle(visual);
    assert!(visual.debug_bounds("shortcut-visible-text").is_none());
    assert_eq!(crate::popups::LAST_HINT_HIDDEN.get(), None);
    view.read_with(visual, |view, cx| {
        assert_eq!(view.registry.read(cx).registration_count(), 0);
    });

    view.update(visual, |view, cx| {
        view.keys = Some("mod+k".into());
        cx.notify();
    });
    crate::testing::settle(visual);
    assert!(visual.debug_bounds("shortcut-visible-text").is_some());
    assert_eq!(crate::popups::LAST_HINT_HIDDEN.take(), Some(true));
    visual.update(|window, cx| {
        let platform = if is_apple(cx) {
            ShortcutPlatform::Apple
        } else {
            ShortcutPlatform::Other
        };
        assert_eq!(
            rendered_text.borrow().as_deref(),
            Some(format_shortcut("mod+k", platform).as_str()),
        );
        let tree: serde_json::Value =
            serde_json::from_str(&window.debug_a11y_tree_json().unwrap()).unwrap();
        let trigger = tree["nodes"]
            .as_object()
            .unwrap()
            .values()
            .find(|node| {
                node["aria"]["role"] == "Button" && node["aria"]["label"] == "Share report"
            })
            .unwrap();
        assert_eq!(
            trigger["aria"]["keyboard_shortcut"],
            aria_keyshortcuts("mod+k", platform)
        );
    });
    view.read_with(visual, |view, cx| {
        assert_eq!(view.registry.read(cx).registration_count(), 1);
    });

    view.update(visual, |view, cx| {
        view.custom_child = true;
        cx.notify();
    });
    crate::testing::settle(visual);
    assert_eq!(
        rendered_text.borrow().as_deref(),
        Some("Custom shortcut help")
    );
    assert!(visual.debug_bounds("shortcut-visible-text").is_some());
    assert_eq!(crate::popups::LAST_HINT_HIDDEN.take(), Some(true));

    view.update(visual, |view, cx| {
        view.mounted = false;
        cx.notify();
    });
    crate::testing::settle(visual);
    assert!(visual.debug_bounds("shortcut-visible-text").is_none());
    view.read_with(visual, |view, cx| {
        assert_eq!(view.registry.read(cx).registration_count(), 0);
    });
}
