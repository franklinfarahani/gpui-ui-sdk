//! Outside presses close on down. The page has until release to take focus.
use super::*;
use crate::popups::PopupFocusTarget;

pub(super) struct OutsideReturn {
    content_session: u64,
    sheet: bool,
    target: Option<FocusHandle>,
    before: Option<gpui::WeakFocusHandle>,
    _fallback: Task<()>,
}

fn page_has_focus(panel: &FocusHandle, window: &Window, cx: &App) -> bool {
    window
        .focused(cx)
        .is_some_and(|focus| focus.is_rendered(window) && !panel.contains(&focus, window))
}

impl Menu {
    pub(super) fn defer_outside_return(
        &self,
        return_on_release: bool,
        setting: Option<PopupFocusTarget>,
        cx: &mut Context<Self>,
    ) {
        let panel = self.focus.clone();
        let content_session = self.content_session;
        let sheet = self.resolved_sheet;
        let before = self.focus_before.clone();
        let state = Rc::downgrade(&self.state);
        let window = self.window;
        // The owner setter has no Window. Start observing release only
        // once the close is applied, even if the pointer is already up.
        cx.defer(move |cx| {
            _ = window.update(cx, |_, window, cx| {
                let Some(owner) = state.upgrade() else { return };
                if page_has_focus(&panel, window, cx) {
                    return;
                }
                // The closing panel still occupies the previous frame.
                // A different menu can already own focus before its first
                // paint. Only clear focus held by this closing panel.
                if let Some(held) = window
                    .focused(cx)
                    .filter(|held| panel.contains(held, window))
                {
                    let menu = state.clone();
                    window.defer(cx, move |window, cx| {
                        if held.is_focused(window) && menu.upgrade().is_some_and(|m| !m.open.get())
                        {
                            window.blur(cx);
                        }
                    });
                }
                if !return_on_release || matches!(setting, Some(PopupFocusTarget::None)) {
                    return;
                }
                let timer = cx.background_executor().timer(Duration::from_secs(1));
                let fallback = window.spawn(cx, async move |cx| {
                    timer.await;
                    if let Some(owner) = state.upgrade() {
                        _ = cx.update(|window, cx| owner.finish_outside_press(window, cx));
                    }
                });
                let target = match setting {
                    Some(PopupFocusTarget::Handle(handle)) => Some(handle),
                    _ => None,
                };
                owner.outside_return.replace(Some(OutsideReturn {
                    content_session,
                    sheet,
                    target,
                    before,
                    _fallback: fallback,
                }));
            });
        });
    }
}

impl MenuState {
    pub(super) fn finish_outside_press(&self, window: &mut Window, cx: &mut App) {
        let Some(request) = self.outside_return.take() else {
            return;
        };
        // Release handlers can still move focus. Core also allows return
        // when the very same content has reopened and still holds focus.
        let owner = self.entity.clone();
        window.defer(cx, move |window, cx| {
            let Some(owner) = owner.upgrade() else { return };
            let menu = owner.read(cx);
            let panel = menu.focus.clone();
            if page_has_focus(&panel, window, cx)
                || (panel.contains_focused(window, cx)
                    && (menu.content_session != request.content_session
                        || menu.resolved_sheet != request.sheet))
            {
                return;
            }
            let (trigger, disabled) = menu.return_trigger(cx);
            return_from_panel(
                &panel,
                request.target,
                request.before,
                trigger,
                disabled,
                window,
                cx,
            );
        });
    }
}
