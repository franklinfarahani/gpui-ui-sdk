use gpui::{App, FocusHandle, Subscription, Window};
use std::{cell::RefCell, rc::Rc};

/// A removed focus part, including its last bound properties.
#[derive(Debug)]
pub struct LostFocus<P> {
    /// Stable part key.
    pub key: String,
    /// The last properties supplied when binding the part.
    pub props: P,
    /// Focus handle for the removed subtree.
    pub el: FocusHandle,
}

type FocusFallback<P> = dyn Fn(&LostFocus<P>, &Window, &App) -> Option<FocusHandle>;

struct RecoveryState<P> {
    parts: Vec<(LostFocus<P>, [Subscription; 2])>,
    holder: Option<FocusHandle>,
    fallback: Box<FocusFallback<P>>,
}

impl<P> std::fmt::Debug for RecoveryState<P> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RecoveryState")
            .field("holder", &self.holder)
            .finish_non_exhaustive()
    }
}

/// Tracks focus ownership across removal and rebinding of native parts.
#[derive(Debug)]
pub struct FocusRecovery<P>(Rc<RefCell<RecoveryState<P>>>);

/// Creates a recovery group with a caller-supplied fallback resolver.
#[doc(alias = "createFocusRecovery")]
pub fn create_focus_recovery<P: 'static>(
    fallback: impl Fn(&LostFocus<P>, &Window, &App) -> Option<FocusHandle> + 'static,
) -> FocusRecovery<P> {
    FocusRecovery(Rc::new(RefCell::new(RecoveryState {
        parts: Vec::new(),
        holder: None,
        fallback: Box::new(fallback),
    })))
}

impl<P: 'static> FocusRecovery<P> {
    /// Registers a part or replaces its last properties.
    pub fn bind(
        &self,
        key: impl Into<String>,
        props: P,
        handle: FocusHandle,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focused = Rc::downgrade(&self.0);
        let blurred = focused.clone();
        let on_focus = window.on_focus_in(&handle, cx, move |window, cx| {
            if let Some(state) = focused.upgrade() {
                FocusRecovery(state).record_focus(window, cx);
            }
        });
        let on_blur = window.on_focus_out(&handle, cx, move |_, window, cx| {
            if !focus_lost(window, cx)
                && let Some(state) = blurred.upgrade()
            {
                FocusRecovery(state).record_focus(window, cx);
            }
        });
        let mut state = self.0.borrow_mut();
        state.parts.retain(|(part, _)| part.el != handle);
        state.parts.push((
            LostFocus {
                key: key.into(),
                props,
                el: handle,
            },
            [on_focus, on_blur],
        ));
        drop(state);
        if !focus_lost(window, cx) {
            self.record_focus(window, cx);
        }
    }

    /// Samples the innermost bound focus owner. Call on focus transitions
    /// while the parts are still rendered.
    pub fn record_focus(&self, window: &Window, cx: &App) {
        let mut state = self.0.borrow_mut();
        let mut innermost: Option<FocusHandle> = None;
        for (part, _) in &state.parts {
            if part.el.contains_focused(window, cx)
                && innermost
                    .as_ref()
                    .is_none_or(|parent| parent.contains(&part.el, window))
            {
                innermost = Some(part.el.clone());
            }
        }
        state.holder = innermost;
    }

    /// Removes a part and defers recovery. Rebinding the handle, or moving
    /// focus to another rendered item, takes precedence over the fallback.
    pub fn unbind(&self, handle: &FocusHandle, window: &Window, cx: &mut App) {
        let lost = {
            let mut state = self.0.borrow_mut();
            let Some(index) = state.parts.iter().position(|(part, _)| &part.el == handle) else {
                return;
            };
            let held = if focus_lost(window, cx) {
                state.holder.as_ref() == Some(handle)
            } else {
                handle.contains_focused(window, cx)
                    && state
                        .holder
                        .as_ref()
                        .is_none_or(|holder| holder == handle || !handle.contains(holder, window))
            };
            if state.holder.as_ref() == Some(handle) {
                state.holder = None;
            }
            let (lost, _) = state.parts.remove(index);
            if !held {
                return;
            }
            lost
        };
        let state = self.0.clone();
        after_redraw(window, move |window, cx| {
            let mut state = state.borrow_mut();
            let active = window.focused(cx);
            if state.parts.iter().any(|(part, _)| part.el == lost.el)
                && lost.el.contains_focused(window, cx)
            {
                state.holder = Some(lost.el);
                return;
            }
            if active.is_some_and(|active| {
                active.is_rendered(window) && !lost.el.contains(&active, window)
            }) {
                return;
            }
            let target = (state.fallback)(&lost, window, cx);
            drop(state);
            if let Some(target) = target.filter(|handle| handle.is_rendered(window)) {
                target.focus(window, cx);
            }
        });
    }
}

/// Reports whether GPUI focus has fallen off the rendered tree.
pub(crate) fn focus_lost(window: &Window, cx: &App) -> bool {
    window
        .focused(cx)
        .is_none_or(|handle| !handle.is_rendered(window))
}

/// Restores a resolved handle after the current update and after the next frame
/// if focus is missing or rests on an ancestor of the target.
#[doc(alias = "keepFocus")]
pub fn keep_focus(
    target: impl Fn(&Window, &App) -> Option<FocusHandle> + 'static,
    window: &Window,
    cx: &mut App,
) {
    let restore = move |window: &mut Window, cx: &mut App| {
        let Some(target) = target(window, cx).filter(|handle| handle.is_rendered(window)) else {
            return;
        };
        if !target.is_focused(window)
            && (focus_lost(window, cx)
                || window
                    .focused(cx)
                    .is_some_and(|active| active.contains(&target, window)))
        {
            target.focus(window, cx);
        }
    };
    let restore = Rc::new(restore);
    let deferred = restore.clone();
    window.defer(cx, move |window, cx| deferred(window, cx));
    after_redraw(window, move |window, cx| restore(window, cx));
}

fn after_redraw(window: &Window, callback: impl FnOnce(&mut Window, &mut App) + 'static) {
    window.on_next_frame(move |window, _| window.on_next_frame(callback));
}
