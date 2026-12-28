//! Outside presses close on down. The page has until release to take focus.
use super::*;
use crate::popups::PopupFocusTarget;

pub(super) struct OutsideReturn {
    panel: FocusHandle,
    target: Option<FocusHandle>,
    trigger: Option<FocusHandle>,
    inline: bool,
    disabled: bool,
    _fallback: Task<()>,
}

// Inline context areas and their children are descendants of the GPUI
// group that carries panel focus. They belong to the page, not the panel.
fn page_has_focus(
    panel: &FocusHandle,
    trigger: Option<&FocusHandle>,
    window: &Window,
    cx: &App,
) -> bool {
    window.focused(cx).is_some_and(|focus| {
        focus.is_rendered(window)
            && (!panel.contains(&focus, window)
                || trigger.is_some_and(|area| area.contains(&focus, window)))
    })
}

impl Menu {
    pub(super) fn defer_outside_return(
        &self,
        return_on_release: bool,
        setting: Option<PopupFocusTarget>,
        trigger: Option<FocusHandle>,
        disabled: bool,
        cx: &mut Context<Self>,
    ) {
        let inline = !self.external_triggers && self.context_area.is_none();
        let panel = self.focus.clone();
        let state = Rc::downgrade(&self.state);
        let window = self.window;
        // The owner setter has no Window. Start observing release only
        // once the close is applied, even if the pointer is already up.
        cx.defer(move |cx| {
            _ = window.update(cx, |_, window, cx| {
                let Some(owner) = state.upgrade() else { return };
                if page_has_focus(&panel, trigger.as_ref(), window, cx) {
                    return;
                }
                // GPUI keeps the closed panel in the dispatch tree. Let all
                // closing layers check ownership before clearing that focus.
                if let Some(held) = window.focused(cx) {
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
                    panel,
                    target,
                    trigger,
                    inline,
                    disabled,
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
        window.defer(cx, move |window, cx| {
            let panel = request.panel;
            if page_has_focus(&panel, request.trigger.as_ref(), window, cx) {
                return;
            }
            if let Some(target) =
                crate::popups::first_return_target(request.target, Some(&panel), window)
                    .or_else(|| request.trigger.filter(|handle| handle.is_rendered(window)))
            {
                target.focus(window, cx);
            } else if request.inline && panel.is_rendered(window) {
                // Inline buttons share their handle with the panel.
                panel.focus(window, cx);
                if request.disabled {
                    crate::focus::focus_past_closing_surface(&panel, window, cx);
                }
            }
        });
    }
}
