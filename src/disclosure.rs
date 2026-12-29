//! Upstream `foundation/disclosure/disclosure.ts`.
//!
//! Use `create_pending_reason(reason)` to track the source of a controlled
//! change. Native panels use the motion binding. GPUI has no browser
//! find-in-page or HTML hidden attributes.

use std::time::Duration;
use web_time::Instant;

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

    #[cfg(all(
        test,
        any(not(sdk_focus), sdk_focus = "accordion", sdk_focus = "disclosure")
    ))]
    pub(crate) fn expire(&mut self) {
        self.asked.as_mut().unwrap().1 -= Duration::from_millis(100);
    }

    /// Consumes the reason once if fewer than 100 milliseconds have elapsed.
    pub fn take(&mut self) -> Reason {
        self.asked
            .take()
            .filter(|(_, asked_at)| asked_at.elapsed() < Duration::from_millis(100))
            .map_or_else(|| self.none.clone(), |(reason, _)| reason)
    }
}

/// A native panel has no computed CSS duration. The owner can opt in to
/// measuring and animating the child. Retained content stays hidden after exit.
pub(crate) fn render_panel<S: crate::parts::PartSpec>(
    mount: crate::parts::Mount<S>,
    panel: &gpui::Entity<PanelBinding>,
    retain: bool,
    animated: bool,
    window: &mut Window,
    cx: &mut App,
) -> gpui::AnyElement {
    use crate::motion::PresencePhase;
    use gpui::{InteractiveElement, IntoElement, ParentElement, Styled};
    let id = ("disclosure-panel", panel.entity_id());
    let phase = panel.read(cx).phase(cx);
    if phase == PresencePhase::Hidden {
        if !retain {
            return gpui::Empty.into_any_element();
        }
        // Retention includes children supplied by with_state and render. Keep
        // the animated wrapper's id so their keyed GPUI state survives closing.
        let hidden = mount.build_retained(window, cx);
        return if animated {
            gpui::div()
                .id(id)
                .absolute()
                .child(hidden)
                .into_any_element()
        } else {
            hidden
        };
    }
    if !animated && phase == PresencePhase::Shown {
        return mount.build(window, cx);
    }
    if phase != PresencePhase::Shown {
        window.request_animation_frame();
    }
    let content = mount.build(window, cx);
    panel
        .read(cx)
        .element(id, content, cx)
        .unwrap_or_else(|| gpui::Empty.into_any_element())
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
        reason.expire();
        assert_eq!(reason.take(), "none");
        reason.set("find");
        assert_eq!(reason.take(), "find");
    }
}
