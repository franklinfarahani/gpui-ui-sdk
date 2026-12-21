use super::*;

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

        impl From<$ty> for ChangeReason {
            fn from(reason: $ty) -> Self {
                match reason {
                    $($ty::$variant => Self::$variant),+
                }
            }
        }

        impl $ty {
            /// Interprets an interaction reason if it belongs to this vocabulary.
            #[must_use]
            pub fn from_native(reason: ChangeReason) -> Option<Self> {
                match reason {
                    $(ChangeReason::$variant => Some(Self::$variant),)+
                    _ => None,
                }
            }
        }
    };
}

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
