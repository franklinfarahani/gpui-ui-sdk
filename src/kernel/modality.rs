//! Upstream counterparts `foundation/kernel/modality.ts` and `events.ts`.
//!
//! Use `source_of(None, window)` for the current window's input modality.
//! GPUI supplies typed input events and tracks IME composition in the editor.

use gpui::Window;

use super::{ChangeReason, ChangeSource, InputEvent};
use crate::text::TextField;

/// Returns the source of an event, or the window's last input modality.
///
/// GPUI events lack DOM trust and pointer pressure metadata. Use the
/// interaction's explicit source when GPUI delivers accessibility activation
/// separately from a native input event.
#[doc(alias = "sourceOf")]
#[must_use]
pub fn source_of(event: Option<&InputEvent>, window: &Window) -> ChangeSource {
    if let Some(event) = event {
        return event.source();
    }
    if window.last_input_was_keyboard() {
        ChangeSource::Keyboard
    } else if window.last_input_was_touch() {
        ChangeSource::Touch
    } else {
        ChangeSource::Mouse
    }
}

// Hover is an opening reason in GPUI. A virtual press is keyboard use.
pub(crate) fn pointer_modality(source: ChangeSource, reason: Option<ChangeReason>) -> bool {
    reason == Some(ChangeReason::TriggerHover)
        || matches!(
            source,
            ChangeSource::Mouse | ChangeSource::Touch | ChangeSource::Pen
        )
}

pub(crate) fn modality_key(stroke: &gpui::Keystroke) -> bool {
    !stroke.modifiers.control
        && !stroke.modifiers.platform
        && !matches!(stroke.key.as_str(), "meta" | "control" | "alt" | "shift")
}

pub(crate) fn pointer_moved(
    previous: Option<gpui::Point<gpui::Pixels>>,
    position: gpui::Point<gpui::Pixels>,
) -> bool {
    previous.is_some_and(|previous| {
        let delta = position - previous;
        f32::from(delta.x).hypot(f32::from(delta.y)) > 2.
    })
}

/// Whether keyboard input is the current modality for focus styling.
///
/// GPUI tracks modality at the window level. Code that explicitly moves or
/// restores focus must handle the provenance of that focus change itself.
#[doc(alias = "isFocusFromKeyboard")]
#[must_use]
pub fn is_focus_from_keyboard(window: &Window) -> bool {
    window.last_input_was_keyboard()
}

/// Whether the input method is editing marked text in the field.
///
/// GPUI key events carry no IME flag or browser key code, so callers read
/// composition from the editor that receives the native input method callbacks.
#[doc(alias = "isComposing")]
#[must_use]
pub fn is_composing<const PASSWORD: bool>(field: &TextField<PASSWORD>) -> bool {
    field.is_composing()
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "kernel")))]
mod tests {
    use gpui::{
        EntityInputHandler, KeyDownEvent, Keystroke, MouseButton, TestAppContext, point, px,
    };

    use super::*;
    use crate::text::TextInput;

    #[test]
    fn hover_mouse_touch_and_pen_use_pointer_modality_but_virtual_and_key_presses_do_not() {
        assert!(pointer_modality(
            ChangeSource::Programmatic,
            Some(ChangeReason::TriggerHover)
        ));
        for source in [ChangeSource::Mouse, ChangeSource::Touch, ChangeSource::Pen] {
            assert!(pointer_modality(source, None));
        }
        for source in [ChangeSource::Keyboard, ChangeSource::Virtual] {
            assert!(!pointer_modality(source, None));
        }
    }

    #[gpui::test]
    fn explicit_event_wins_over_window_modality(cx: &mut TestAppContext) {
        let (_, cx) = cx.add_window_view(|window, cx| TextInput::new("Name", window, cx));
        let event = InputEvent::Key(KeyDownEvent {
            keystroke: Keystroke::parse("enter").unwrap(),
            is_held: false,
            prefer_character_input: false,
        });
        cx.simulate_keystrokes("tab");
        cx.update(|window, _| {
            assert!(is_focus_from_keyboard(window));
            assert_eq!(source_of(None, window), ChangeSource::Keyboard);
        });
        cx.simulate_mouse_down(
            point(px(10.), px(10.)),
            MouseButton::Left,
            Default::default(),
        );
        cx.update(|window, _| {
            assert!(!is_focus_from_keyboard(window));
            assert_eq!(source_of(None, window), ChangeSource::Mouse);
            assert_eq!(source_of(Some(&event), window), ChangeSource::Keyboard);
        });
    }

    #[gpui::test]
    fn composition_follows_native_marked_text(cx: &mut TestAppContext) {
        let (field, cx) = cx.add_window_view(|window, cx| TextInput::new("Name", window, cx));
        field.update_in(cx, |field, window, cx| {
            assert!(!is_composing(field));
            field.replace_and_mark_text_in_range(None, "未", None, window, cx);
            assert!(is_composing(field));
            field.replace_text_in_range(None, "日本", window, cx);
            assert!(!is_composing(field));
        });
    }
}
