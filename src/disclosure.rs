//! Upstream `foundation/disclosure/disclosure.ts`.
//!
//! Use `create_pending_reason(reason)` to track the source of a controlled
//! change. Native panels use the motion binding. GPUI has no browser
//! find-in-page or HTML hidden attributes.

use std::time::{Duration, Instant};

use gpui::{App, FocusHandle, Window};

pub use crate::motion::{PanelBinding, bind_panel, supports_hidden_until_found};

/// The source of a controlled change while its acknowledgement is pending.
#[derive(Debug)]
pub struct PendingReason<Reason> {
    none: Reason,
    asked: Option<(Reason, Instant)>,
}

/// Starts tracking controlled changes with the supplied fallback reason.
#[must_use]
#[doc(alias = "createPendingReason")]
pub fn create_pending_reason<Reason>(none: Reason) -> PendingReason<Reason> {
    PendingReason { none, asked: None }
}

impl<Reason: Clone> PendingReason<Reason> {
    /// Records a reason for the next option delivery.
    pub fn set(&mut self, reason: Reason) {
        self.asked = Some((reason, Instant::now()));
    }

    /// Consumes the reason once if fewer than 100 milliseconds have elapsed.
    pub fn take(&mut self) -> Reason {
        self.asked
            .take()
            .filter(|(_, asked_at)| asked_at.elapsed() < Duration::from_millis(100))
            .map_or_else(|| self.none.clone(), |(reason, _)| reason)
    }
}

/// Focuses a pressed trigger if it does not already hold native focus.
#[doc(alias = "focusPressedTrigger")]
pub fn focus_pressed_trigger(focus: Option<&FocusHandle>, window: &mut Window, cx: &mut App) {
    if let Some(focus) = focus.filter(|focus| !focus.is_focused(window)) {
        focus.focus(window, cx);
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "disclosure")))]
mod tests {
    use super::*;

    #[test]
    fn pending_reason_is_consumed_once_and_expires() {
        let mut reason = create_pending_reason("none");
        assert_eq!(reason.take(), "none");
        reason.set("trigger");
        assert_eq!(reason.take(), "trigger");
        assert_eq!(reason.take(), "none");
        reason.set("trigger");
        reason.asked.as_mut().unwrap().1 -= Duration::from_millis(100);
        assert_eq!(reason.take(), "none");
        reason.set("find");
        assert_eq!(reason.take(), "find");
    }
}
