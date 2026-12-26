// Adapted from the UI SDK OTP Input examples (Apache-2.0).
use crate::shared::styles;
use gpui::{prelude::*, px};
use gpui_ui_sdk::{
    field::{Field, FieldLabel},
    otp_input::*,
};

demos!(
    basic,
    alphanumeric,
    complete,
    controlled,
    form,
    four_digits,
    invalid,
    pattern,
    render,
    rtl,
    separator
);

fn field(label: &'static str) -> Field {
    styles::field(Field::new()).child(styles::field_label(FieldLabel::new()).child(label))
}

fn code(input: OtpInput, count: usize, group_size: usize) -> OtpInput {
    slots(input, count, group_size, false)
}

fn slots(input: OtpInput, count: usize, group_size: usize, uppercase: bool) -> OtpInput {
    let colors = styles::colors();
    let mut root = input
        .max_length(count)
        .relative()
        .flex()
        .items_center()
        .gap_1()
        .child(OtpInputControl::new().absolute().inset_0().opacity(0.));
    for start in (0..count).step_by(group_size) {
        if start > 0 {
            root = root.child(OtpInputSeparator::new().text_color(colors.muted).child("−"));
        }
        root = root.child(OtpInputGroup::new().flex().children(
            (start..count.min(start + group_size)).map(|index| {
                OtpInputSlot::new(index)
                    .w(px(32.))
                    .h(px(40.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_text()
                    .rounded_md()
                    .border_1()
                    .with_state(move |slot, state| {
                        slot.border_color(if state.active {
                            colors.ink
                        } else {
                            colors.line
                        })
                        .when(state.active && state.r#char.is_some(), |s| {
                            s.bg(colors.surface_2)
                        })
                        .child(
                            state
                                .r#char
                                .map(|c| {
                                    if uppercase { c.to_ascii_uppercase() } else { c }.to_string()
                                })
                                .unwrap_or_else(|| {
                                    if state.has_fake_caret {
                                        "|".into()
                                    } else {
                                        String::new()
                                    }
                                }),
                        )
                    })
            }),
        ));
    }
    root
}

fn reason(reason: OTPInputValueChangeReason) -> &'static str {
    use OTPInputValueChangeReason::*;
    match reason {
        InputChange => "input-change",
        Imperative => "imperative",
        Paste => "paste",
        Undo => "undo",
        Redo => "redo",
        Reset => "reset",
        Restore => "restore",
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        shared::LOGGED,
        tests::{mount, press},
    };
    use gpui::TestAppContext;

    #[gpui::test]
    fn otp_completion_requires_a_full_accepted_code(cx: &mut TestAppContext) {
        let view = mount("otp-input/complete", cx);
        press("tab", view);
        view.simulate_input("12345");
        assert!(LOGGED.take().is_empty());
        view.simulate_input("6");
        view.run_until_parked();
        assert_eq!(LOGGED.take(), ["Checking 123456 (input-change)"]);
        press("backspace", view);
        assert!(LOGGED.take().is_empty());
    }

    #[gpui::test]
    fn controlled_otp_keeps_previous_digits_across_frames(cx: &mut TestAppContext) {
        let view = mount("otp-input/controlled", cx);
        press("tab", view);
        for digit in ["1", "2"] {
            view.simulate_input(digit);
            view.run_until_parked();
        }
        assert_eq!(LOGGED.take(), ["1 (input-change)", "12 (input-change)"]);
    }
}
