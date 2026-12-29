//! GPUI exposes traversal, but no iterator over tab stops or DOM sibling nodes.
//! Keep the stops bracketing the opener so removal can still use its position.
use gpui::{App, FocusHandle, WeakFocusHandle, Window};

#[derive(Clone)]
pub(super) struct Neighbours {
    opener: WeakFocusHandle,
    next: Option<WeakFocusHandle>,
    previous: Option<WeakFocusHandle>,
}

impl Neighbours {
    pub(super) fn capture(opener: &FocusHandle, window: &mut Window, cx: &mut App) -> Option<Self> {
        if !opener.is_rendered(window) {
            return None;
        }
        let adjacent = |reverse, window: &mut Window, cx: &mut App| {
            adjacent(opener, reverse, window, cx).map(|focus| focus.downgrade())
        };
        Some(Self {
            opener: opener.downgrade(),
            next: adjacent(false, window, cx),
            previous: adjacent(true, window, cx),
        })
    }

    pub(super) fn resolve(
        &self,
        strict: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<FocusHandle> {
        if let Some(opener) = self
            .opener
            .upgrade()
            .filter(|handle| handle.is_rendered(window))
        {
            return adjacent(&opener, false, window, cx)
                .or_else(|| adjacent(&opener, true, window, cx));
        }
        let rendered =
            |weak: &WeakFocusHandle| weak.upgrade().filter(|handle| handle.is_rendered(window));
        let next = self.next.as_ref().and_then(rendered);
        let previous = self.previous.as_ref().and_then(rendered);
        // Unmount must not steal focus from a replacement page. Confirm the
        // gap closed, including when the opener was the first or last stop.
        if strict {
            if self.next.is_some() != next.is_some()
                || self.previous.is_some() != previous.is_some()
            {
                return None;
            }
            if let Some(previous) = &previous {
                if adjacent(previous, false, window, cx) != next {
                    return None;
                }
            } else if let Some(next) = &next
                && adjacent(next, true, window, cx).is_some()
            {
                return None;
            }
        }
        next.or(previous)
    }
}

fn adjacent(
    opener: &FocusHandle,
    reverse: bool,
    window: &mut Window,
    cx: &mut App,
) -> Option<FocusHandle> {
    let advance = if reverse {
        Window::focus_prev
    } else {
        Window::focus_next
    };
    let original = window.focused(cx);
    // Traversal wraps at the window edge. From no focus the same operation
    // yields the wrap destination, which isn't a neighbour in that direction.
    window.blur(cx);
    advance(window, cx);
    let edge = window.focused(cx);
    opener.focus(window, cx);
    let result = loop {
        let before = window.focused(cx);
        advance(window, cx);
        let after = window.focused(cx);
        if after == edge || after == before || after.as_ref() == Some(opener) {
            break None;
        }
        if !opener.contains_focused(window, cx) {
            break after;
        }
    };
    if let Some(original) = original {
        original.focus(window, cx);
    } else {
        window.blur(cx);
    }
    result
}
