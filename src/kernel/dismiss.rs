//! Dismissal subsets from `foundation/kernel/details.ts`.

use super::{ChangeReason, InputEvent};

macro_rules! subset {
    ($(#[$doc:meta])* $name:ident { $($variant:ident => $reason:literal),* $(,)? }) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, Eq, PartialEq)]
        pub enum $name {
            $(
                #[doc = concat!("The `", $reason, "` reason.")]
                #[doc(alias = $reason)]
                $variant,
            )*
        }

        impl From<$name> for ChangeReason {
            fn from(reason: $name) -> Self {
                match reason { $($name::$variant => Self::$variant,)* }
            }
        }

        impl std::str::FromStr for $name {
            type Err = ();

            fn from_str(reason: &str) -> Result<Self, Self::Err> {
                match reason { $($reason => Ok(Self::$variant),)* _ => Err(()) }
            }
        }

        impl AsRef<str> for $name {
            fn as_ref(&self) -> &str {
                ChangeReason::from(*self).as_str()
            }
        }

        impl TryFrom<ChangeReason> for $name {
            type Error = ChangeReason;

            fn try_from(reason: ChangeReason) -> Result<Self, ChangeReason> {
                match reason {
                    $(ChangeReason::$variant => Ok(Self::$variant),)*
                    _ => Err(reason),
                }
            }
        }
    };
}

subset! {
    /// Reasons for dismissing a layer, excluding explicit close controls.
    DismissReason {
        EscapeKey => "escape-key",
        OutsidePress => "outside-press",
        FocusOut => "focus-out",
        WindowBlur => "window-blur",
        Back => "back",
        Swipe => "swipe",
    }
}

subset! {
    /// A dismissal gesture that can be refused and reported to the app.
    DismissAttemptReason {
        EscapeKey => "escape-key",
        OutsidePress => "outside-press",
        Back => "back",
        Swipe => "swipe",
    }
}

/// What a refused dismissal reports. Focus changes are not gestures.
#[derive(Clone, Debug)]
pub struct DismissAttemptDetails<E = InputEvent> {
    /// The refused gesture.
    pub reason: DismissAttemptReason,
    /// Its native event, if available.
    pub event: Option<E>,
}

impl AsRef<str> for ChangeReason {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

/// Whether a change dismisses a layer.
#[doc(alias = "isDismissal")]
#[must_use]
pub fn is_dismissal(reason: impl AsRef<str>) -> bool {
    reason.as_ref().parse::<DismissReason>().is_ok()
}
