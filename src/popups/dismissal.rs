//! Shared close policy, from foundation/popups/dismissal.ts.
//! Only intentional gestures reach the attempt callback.
use crate::kernel::{ChangeReason, DismissAttemptReason, is_dismissal};

pub(crate) enum Refusal {
    Attempt,
    Silent,
}

pub(crate) fn allows(
    reason: ChangeReason,
    dismissible: bool,
    refusal: Option<Refusal>,
    attempt: impl FnOnce(DismissAttemptReason),
) -> bool {
    let refusal =
        refusal.or_else(|| (!dismissible && is_dismissal(reason)).then_some(Refusal::Attempt));
    match refusal {
        None => true,
        Some(Refusal::Silent) => false,
        Some(Refusal::Attempt) => {
            if let Ok(reason) = DismissAttemptReason::try_from(reason) {
                attempt(reason);
            }
            false
        }
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "popups")))]
mod tests {
    use super::*;
    use ChangeReason::*;

    #[test]
    fn dismissal_policy_distinguishes_gestures_focus_changes_and_explicit_closes() {
        let mut attempts = Vec::new();
        for reason in [
            EscapeKey,
            OutsidePress,
            FocusOut,
            WindowBlur,
            Back,
            Swipe,
            ClosePress,
        ] {
            assert!(allows(reason, true, None, |r| attempts.push(r)));
        }
        assert!(attempts.is_empty());
        for reason in [EscapeKey, OutsidePress, Back, Swipe, FocusOut, WindowBlur] {
            assert!(!allows(reason, false, None, |r| attempts.push(r)));
        }
        for reason in [TriggerPress, ClosePress, ItemPress, Imperative, ParentClose] {
            assert!(allows(reason, false, None, |r| attempts.push(r)));
        }
        assert_eq!(
            attempts,
            [
                DismissAttemptReason::EscapeKey,
                DismissAttemptReason::OutsidePress,
                DismissAttemptReason::Back,
                DismissAttemptReason::Swipe
            ]
        );
    }

    #[test]
    fn refusal_rules_override_the_default_and_distinguish_silent_closes() {
        let mut events = Vec::new();
        for (reason, expected) in [
            (OutsidePress, false),
            (ClosePress, false),
            (EscapeKey, true),
        ] {
            let refusal = match reason {
                OutsidePress => Some(Refusal::Attempt),
                ClosePress => Some(Refusal::Silent),
                _ => None,
            };
            assert_eq!(allows(reason, true, refusal, |r| events.push(r)), expected);
        }
        assert_eq!(events, [DismissAttemptReason::OutsidePress]);
    }
}
