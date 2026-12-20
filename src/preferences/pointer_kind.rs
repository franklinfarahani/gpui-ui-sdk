use super::follow;
use gpui::{App, AppContext, ClickEvent, Entity, StatefulInteractiveElement, Subscription};

/// Precision of a pointing device.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum PointerPrecision {
    /// A precise pointer such as a mouse.
    #[doc(alias = "fine")]
    Fine,
    /// An imprecise pointer such as a finger.
    #[doc(alias = "coarse")]
    Coarse,
    /// No pointer available.
    #[doc(alias = "none")]
    None,
    /// Capability unavailable.
    #[default]
    #[doc(alias = "unknown")]
    Unknown,
}

/// Pointer hover capability.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum PointerHover {
    /// Can hover.
    #[doc(alias = "hover")]
    Hover,
    /// Cannot hover.
    #[doc(alias = "none")]
    None,
    /// Capability unavailable.
    #[default]
    #[doc(alias = "unknown")]
    Unknown,
}

/// Primary and aggregate pointer capabilities.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct PointerKindState {
    /// Primary pointer precision.
    pub pointer: PointerPrecision,
    /// Primary pointer hover.
    pub hover: PointerHover,
    /// Best available pointer precision.
    #[doc(alias = "anyPointer")]
    pub any_pointer: PointerPrecision,
    /// Whether any available pointer supports hover.
    #[doc(alias = "anyHover")]
    pub any_hover: PointerHover,
}

impl PointerKindState {
    /// Records that the window received a GPUI mouse event.
    fn observe_mouse(&mut self) {
        self.any_pointer = PointerPrecision::Fine;
        self.any_hover = PointerHover::Hover;
        if matches!(
            self.pointer,
            PointerPrecision::None | PointerPrecision::Unknown
        ) {
            self.pointer = PointerPrecision::Fine;
        }
        if self.hover == PointerHover::Unknown {
            self.hover = PointerHover::Hover;
        }
    }

    /// Records a GPUI touch tap while preserving a known fine pointer.
    fn observe_touch(&mut self) {
        if matches!(
            self.any_pointer,
            PointerPrecision::None | PointerPrecision::Unknown
        ) {
            self.any_pointer = PointerPrecision::Coarse;
        }
        if self.any_hover == PointerHover::Unknown {
            self.any_hover = PointerHover::None;
        }
        if matches!(
            self.pointer,
            PointerPrecision::None | PointerPrecision::Unknown
        ) {
            self.pointer = PointerPrecision::Coarse;
            self.hover = PointerHover::None;
        }
    }
}

/// Options for observing pointing devices over a native surface.
#[derive(Clone, Copy, Debug, Default)]
pub struct PointerKindOptions {
    /// Capabilities known before the first pointer event.
    pub initial: PointerKindState,
}

/// Typed projection onto a store field followed by a pointer kind.
#[diagnostic::on_unimplemented(
    message = "implement PointerKindStore to read and write the pointer-kind field"
)]
pub trait PointerKindStore: 'static {
    /// Returns the current value of the field.
    fn get(&self) -> PointerKindState;
    /// Replaces the field value.
    fn set(&self, state: PointerKindState);
}

/// Observable primary and aggregate pointer capabilities.
#[derive(Debug)]
pub struct PointerKind {
    /// Capabilities known before native pointer input.
    #[doc(alias = "initialState")]
    pub initial_state: PointerKindState,
    state: PointerKindState,
}

/// Creates pointer capability state. Use [`PointerKind::bind`] to observe a surface.
#[doc(alias = "createPointerKind")]
pub fn create_pointer_kind(options: PointerKindOptions, cx: &mut App) -> Entity<PointerKind> {
    cx.new(|_| PointerKind {
        initial_state: options.initial,
        state: options.initial,
    })
}

impl PointerKind {
    /// Returns the capabilities observed so far.
    #[must_use]
    pub fn get(&self) -> PointerKindState {
        self.state
    }

    /// Hears changes until the returned native subscription drops.
    pub fn subscribe(
        source: &Entity<Self>,
        mut listener: impl FnMut(PointerKindState, &mut App) + 'static,
        cx: &mut App,
    ) -> Subscription {
        cx.observe(source, move |source, cx| {
            listener(source.read(cx).get(), cx)
        })
    }

    /// Writes the current state on deferred attachment and follows later changes.
    /// Dropping the subscription before attachment leaves the field untouched.
    pub fn follow(
        source: &Entity<Self>,
        store: impl PointerKindStore,
        cx: &mut App,
    ) -> crate::kernel::Subscription {
        follow(
            source,
            |kind, _| kind.get(),
            Self::subscribe,
            move |state| {
                if store.get() != state {
                    store.set(state);
                }
            },
            cx,
        )
    }

    /// Observes native mouse movement and touch taps on a GPUI element.
    pub fn bind<E: StatefulInteractiveElement>(surface: E, kind: Entity<Self>) -> E {
        let mouse = kind.clone();
        surface
            .on_mouse_move(move |_, _, cx| {
                mouse.update(cx, |kind, cx| {
                    let before = kind.state;
                    kind.state.observe_mouse();
                    if before != kind.state {
                        cx.notify();
                    }
                });
            })
            .on_click(move |event, _, cx| {
                kind.update(cx, |kind, cx| {
                    let before = kind.state;
                    match event {
                        ClickEvent::Touch(_) => kind.state.observe_touch(),
                        ClickEvent::Mouse(_) => kind.state.observe_mouse(),
                        ClickEvent::Keyboard(_) => {}
                    }
                    if before != kind.state {
                        cx.notify();
                    }
                });
            })
    }
}

/// Guesses the primary device from a `Sec-CH-UA-Mobile` hint.
#[must_use]
#[doc(alias = "pointerKindOf")]
pub fn pointer_kind_of(hint: Option<&str>) -> PointerKindState {
    let (pointer, hover) = match hint.map(str::trim) {
        Some("?1") => (PointerPrecision::Coarse, PointerHover::None),
        Some("?0") => (PointerPrecision::Fine, PointerHover::Hover),
        _ => return PointerKindState::default(),
    };
    PointerKindState {
        pointer,
        hover,
        ..PointerKindState::default()
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "preferences")))]
mod tests {
    use super::*;

    #[test]
    fn mobile_hint_seeds_only_primary_pointer_capabilities() {
        let mobile = pointer_kind_of(Some(" ?1 "));
        assert_eq!(mobile.pointer, PointerPrecision::Coarse);
        assert_eq!(mobile.hover, PointerHover::None);
        assert_eq!(mobile.any_pointer, PointerPrecision::Unknown);
        assert_eq!(mobile.any_hover, PointerHover::Unknown);
        assert_eq!(pointer_kind_of(Some("?0")).pointer, PointerPrecision::Fine);
        assert_eq!(
            pointer_kind_of(Some("unknown")),
            PointerKindState::default()
        );
        assert_eq!(pointer_kind_of(None), PointerKindState::default());
    }

    #[gpui::test]
    fn pointer_follow_defers_writing_until_attached(cx: &mut gpui::TestAppContext) {
        use std::{cell::Cell, rc::Rc};
        struct Projection(Rc<Cell<PointerKindState>>);
        impl PointerKindStore for Projection {
            fn get(&self) -> PointerKindState {
                self.0.get()
            }

            fn set(&self, value: PointerKindState) {
                self.0.set(value);
            }
        }

        let untouched = pointer_kind_of(Some("?1"));
        let canceled = Rc::new(Cell::new(untouched));
        let active = Rc::new(Cell::new(untouched));
        let (_kind, _guard) = cx.update(|cx| {
            let kind = create_pointer_kind(PointerKindOptions::default(), cx);
            kind.update(cx, |kind, cx| {
                kind.state.observe_mouse();
                cx.notify();
            });
            drop(PointerKind::follow(&kind, Projection(canceled.clone()), cx));
            let guard = PointerKind::follow(&kind, Projection(active.clone()), cx);
            assert_eq!(canceled.get(), untouched);
            assert_eq!(active.get(), untouched);
            (kind, guard)
        });
        assert_eq!(canceled.get(), untouched);
        assert_eq!(active.get().pointer, PointerPrecision::Fine);
    }

    #[gpui::test]
    fn pointer_kind_keeps_initial_state_and_hears_observed_devices(cx: &mut gpui::TestAppContext) {
        use std::{cell::RefCell, rc::Rc};
        let initial = pointer_kind_of(Some("?1"));
        let events = Rc::new(RefCell::new(Vec::new()));
        let (kind, sub) = cx.update(|cx| {
            let kind = create_pointer_kind(PointerKindOptions { initial }, cx);
            assert_eq!(kind.read(cx).get(), initial);
            let seen = events.clone();
            let sub =
                PointerKind::subscribe(&kind, move |state, _| seen.borrow_mut().push(state), cx);
            (kind, sub)
        });
        kind.update(cx, |kind, cx| {
            kind.state.observe_touch();
            cx.notify();
        });
        kind.update(cx, |kind, cx| {
            kind.state.observe_mouse();
            cx.notify();
        });
        let seen = events.borrow();
        assert_eq!(seen.len(), 2);
        assert_eq!(seen[0].any_pointer, PointerPrecision::Coarse);
        assert_eq!(seen[1].pointer, PointerPrecision::Coarse);
        assert_eq!(seen[1].any_pointer, PointerPrecision::Fine);
        assert_eq!(seen[1].any_hover, PointerHover::Hover);
        drop(seen);
        drop(sub);
        kind.update(cx, |kind, cx| {
            assert_eq!(kind.initial_state, initial);
            cx.notify();
        });
        assert_eq!(events.borrow().len(), 2);
    }
}
