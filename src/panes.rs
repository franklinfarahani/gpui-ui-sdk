//! Waterfall timeline views.
mod waterfall;
use gpui::{AnyElement, IntoElement, Window};
use std::rc::Rc;
pub use waterfall::*;

/// Builds fresh element content for a pane on each render.
#[derive(Clone)]
pub struct PaneContent(Rc<PaneFactory>);

impl std::fmt::Debug for PaneContent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PaneContent").finish_non_exhaustive()
    }
}

type PaneFactory = dyn Fn(&mut Window, &mut gpui::App) -> AnyElement;

impl PaneContent {
    /// Wraps an element factory or a closure returning a GPUI entity.
    pub fn new<E: IntoElement>(
        render: impl Fn(&mut Window, &mut gpui::App) -> E + 'static,
    ) -> Self {
        Self(Rc::new(move |window, cx| {
            render(window, cx).into_any_element()
        }))
    }

    fn render(&self, window: &mut Window, cx: &mut gpui::App) -> AnyElement {
        (self.0)(window, cx)
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "panes")))]
mod tests {
    use super::*;
    use gpui::{Focusable, SharedString, TestAppContext};

    #[gpui::test]
    fn waterfall_expands_and_selects_a_nested_interval(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| {
            let mut request = WaterfallItem::new("request", "Request", 0., 5.);
            request
                .children
                .push(WaterfallItem::new("db", "Database", 1., 2.));
            Waterfall::new("Request timeline", vec![request], cx)
        });
        cx.simulate_accessibility_activation();
        cx.update(|window, app| view.read(app).focus_handle(app).focus(window, app));
        cx.simulate_keystrokes("right down enter");
        assert_eq!(
            view.read_with(cx, |view, _| view.selection().cloned()),
            Some(SharedString::from("db"))
        );
        let tree = cx.update(|window, _| window.debug_a11y_tree_json().unwrap());
        assert!(tree.contains("Database"));
        cx.simulate_keystrokes("left left");
        let tree = cx.update(|window, _| window.debug_a11y_tree_json().unwrap());
        assert!(!tree.contains("Database"));
    }
}
