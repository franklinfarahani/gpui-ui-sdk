use gpui::{App, FocusHandle, Subscription, Window};
use std::{cell::RefCell, rc::Rc};

/// Advance from a disabled opener, skipping descendants still present during exit.
/// If every stop belongs to the closing surface, release focus instead of looping.
pub(crate) fn focus_past_closing_surface(surface: &FocusHandle, window: &mut Window, cx: &mut App) {
    let origin = window.focused(cx);
    let mut first_inside = None;
    loop {
        let before = window.focused(cx);
        window.focus_next(cx);
        let after = window.focused(cx);
        if after == origin || after == before || after == first_inside {
            window.blur(cx);
            return;
        }
        if !surface.contains_focused(window, cx) {
            return;
        }
        first_inside = first_inside.or(after);
    }
}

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
    fn record_focus(&self, window: &Window, cx: &App) {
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
        if !focus_lost(window, cx) {
            // A newly registered focus listener may not have observed a
            // descendant focused in the same update as its binding.
            self.record_focus(window, cx);
        }
        let lost = {
            let mut state = self.0.borrow_mut();
            let Some(index) = state.parts.iter().position(|(part, _)| &part.el == handle) else {
                return;
            };
            let held = state.holder.as_ref() == Some(handle);
            if held {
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

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "focus")))]
mod tests {
    use super::*;
    use gpui::{Context, InteractiveElement, ParentElement, Render, TestAppContext, div};

    #[gpui::test]
    fn keep_focus_leaves_a_newly_disabled_button_mounted(cx: &mut TestAppContext) {
        use crate::button::Button;

        struct Buttons {
            disabled: bool,
            first: Rc<RefCell<Option<FocusHandle>>>,
            next: Rc<RefCell<Option<FocusHandle>>>,
        }

        impl Render for Buttons {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl gpui::IntoElement {
                div().children(
                    [
                        ("First", self.disabled, self.first.clone()),
                        ("Next", false, self.next.clone()),
                    ]
                    .map(|(id, disabled, handle)| {
                        Button::new().id(id).child(id).disabled(disabled).render(
                            move |props, state, _, _| {
                                assert_eq!(state.disabled, disabled);
                                handle
                                    .replace(props.focus.as_ref().map(|(focus, _)| focus.clone()));
                                props.apply(div())
                            },
                        )
                    }),
                )
            }
        }

        for disable in [false, true] {
            let (view, cx) = cx.add_window_view(|_, _| Buttons {
                disabled: false,
                first: Default::default(),
                next: Default::default(),
            });
            crate::testing::settle(cx);
            let first = view.update_in(cx, |view, window, cx| {
                let first = view.first.borrow().clone().unwrap();
                first.focus(window, cx);
                first
            });
            crate::testing::settle(cx);
            view.update_in(cx, |view, window, cx| {
                assert!(first.is_focused(window));
                view.disabled = disable;
                let next = view.next.clone();
                keep_focus(move |_, _| next.borrow().clone(), window, cx);
                cx.notify();
            });
            crate::testing::settle(cx);
            cx.update(|window, cx| {
                let view = view.read(cx);
                assert_eq!(view.first.borrow().is_none(), disable);
                assert_eq!(first.is_focused(window), !disable);
                assert_eq!(
                    view.next.borrow().as_ref().unwrap().is_focused(window),
                    disable
                );
            });
        }
    }

    struct Nested {
        outer: FocusHandle,
        inner: FocusHandle,
        editor: FocusHandle,
        fallback: FocusHandle,
        other: FocusHandle,
        recovery: FocusRecovery<usize>,
        show: bool,
    }

    impl Render for Nested {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl gpui::IntoElement {
            div()
                .child(div().track_focus(&self.fallback))
                .child(div().track_focus(&self.other))
                .children(self.show.then(|| {
                    div().track_focus(&self.outer).child(
                        div()
                            .track_focus(&self.inner)
                            .child(div().track_focus(&self.editor)),
                    )
                }))
        }
    }

    #[gpui::test]
    fn nested_part_removal_restores_its_fallback_unless_another_control_takes_focus(
        cx: &mut TestAppContext,
    ) {
        for external_focus in [false, true] {
            let losses = Rc::new(RefCell::new(Vec::new()));
            let (view, cx) = cx.add_window_view(|_, cx| {
                let fallback = cx.focus_handle();
                let target = fallback.clone();
                let losses = losses.clone();
                Nested {
                    outer: cx.focus_handle(),
                    inner: cx.focus_handle(),
                    editor: cx.focus_handle(),
                    other: cx.focus_handle(),
                    fallback,
                    recovery: create_focus_recovery(move |lost, _, _| {
                        losses.borrow_mut().push((lost.key.clone(), lost.props));
                        Some(target.clone())
                    }),
                    show: true,
                }
            });
            crate::testing::settle(cx);
            view.update_in(cx, |view, window, cx| {
                // Bind the deeper part first so insertion order cannot decide ownership.
                view.recovery
                    .bind("inner", 2, view.inner.clone(), window, cx);
                view.recovery
                    .bind("outer", 1, view.outer.clone(), window, cx);
                view.editor.focus(window, cx);
            });
            crate::testing::settle(cx);
            view.update_in(cx, |view, window, cx| {
                assert!(view.editor.is_focused(window));
                view.recovery.unbind(&view.outer, window, cx);
                view.recovery.unbind(&view.inner, window, cx);
                view.show = false;
                if external_focus {
                    view.other.focus(window, cx);
                }
                cx.notify();
            });
            crate::testing::settle(cx);
            cx.update(|window, cx| {
                let view = view.read(cx);
                if external_focus {
                    assert!(view.other.is_focused(window));
                    assert!(losses.borrow().is_empty());
                } else {
                    assert!(view.fallback.is_focused(window));
                    assert_eq!(losses.borrow().as_slice(), &[("inner".to_owned(), 2)]);
                }
            });
        }
    }
}
