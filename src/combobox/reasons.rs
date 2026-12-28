use super::*;

pub(super) fn native<R: Into<ChangeReason>>(options: ComboboxChangeOptions<R>) -> ChangeOptions {
    ChangeOptions {
        reason: options.reason.map(Into::into),
        event: options.event,
    }
}

// The native popup and editor share one reason vocabulary internally.
// A component listener sees only the reasons of its own operation.
pub(crate) trait ListenerReason {
    fn from_interaction(reason: ChangeReason) -> Self;
}

pub(super) fn interaction<R: ListenerReason>(
    details: crate::kernel::EventDetails<ChangeReason, InputEvent>,
) -> crate::kernel::EventDetails<R, InputEvent> {
    crate::kernel::EventDetails {
        reason: R::from_interaction(details.reason),
        event: details.event,
        source: details.source,
    }
}

pub(super) fn notify<R: ListenerReason>(
    open: &bool,
    details: &mut ChangeDetails<ChangeReason, InputEvent>,
    callback: &OnChange<bool, R>,
) {
    if dispatch(
        open,
        interaction(details.interaction.clone()),
        callback.as_ref(),
    ) {
        details.cancel();
    }
}

macro_rules! reasons {
    ($ty:ident, $doc:literal, $($variant:ident => $alias:literal),+ $(,)?) => {
        #[doc = $doc]
        #[derive(Clone, Copy, Debug, Eq, PartialEq)]
        pub enum $ty {
            $(
                #[doc = concat!("The `", $alias, "` reason.")]
                #[doc(alias = $alias)]
                $variant,
            )+
        }

        impl $crate::combobox::ListenerReason for $ty {
            fn from_interaction(reason: ChangeReason) -> Self {
                match reason {
                    $(ChangeReason::$variant => Self::$variant,)+
                    _ => unreachable!("unexpected {} for {}", reason.as_str(), stringify!($ty)),
                }
            }
        }

        impl AsRef<str> for $ty {
            fn as_ref(&self) -> &str {
                ChangeReason::from(*self).as_str()
            }
        }

        impl From<$ty> for ChangeReason {
            fn from(reason: $ty) -> Self {
                match reason {
                    $($ty::$variant => Self::$variant),+
                }
            }
        }
    };
}

pub(crate) use reasons as suggestion_reasons;

reasons!(ComboboxValueChangeReason, "Why a combobox's selected value changed.",
    ItemPress => "item-press", InputChange => "input-change", ClearPress => "clear-press",
    RemovePress => "remove-press", EscapeKey => "escape-key", Reset => "reset",
    Restore => "restore", Imperative => "imperative",
);

reasons!(ComboboxQueryChangeReason, "Why the combobox input text changed.",
    TriggerPress => "trigger-press", InputChange => "input-change", ItemPress => "item-press",
    ClearPress => "clear-press", EscapeKey => "escape-key", ClosePress => "close-press",
    OutsidePress => "outside-press", FocusOut => "focus-out", WindowBlur => "window-blur",
    Back => "back", Swipe => "swipe", Reset => "reset", AnchorHidden => "anchor-hidden",
    Imperative => "imperative",
);

reasons!(ComboboxOpenChangeReason, "Why the suggestion popup opened or closed.",
    TriggerPress => "trigger-press", InputChange => "input-change", ItemPress => "item-press",
    OutsidePress => "outside-press", EscapeKey => "escape-key", ClosePress => "close-press",
    FocusOut => "focus-out", WindowBlur => "window-blur", Back => "back", Swipe => "swipe",
    AnchorHidden => "anchor-hidden", Imperative => "imperative",
);

reasons!(ComboboxDismissReason, "Refused native dismissal gestures.",
    OutsidePress => "outside-press", EscapeKey => "escape-key", Back => "back", Swipe => "swipe",
);
