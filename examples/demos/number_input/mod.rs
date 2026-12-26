use crate::shared::styles;
use gpui::{AnyElement, App, Div, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    button::{Button, ButtonActionDetails},
    field::{Field, FieldDescription, FieldLabel},
    number::{NumberFormatOptions, NumberStyle},
    number_input::{
        NumberInput, NumberInputControl, NumberInputDecrement, NumberInputGroup,
        NumberInputIncrement,
    },
};

demos!(
    basic, controlled, controller, field, form, format, locale, min_max, render, scrub, step, wheel
);

fn input_group(label: &'static str) -> NumberInputGroup {
    let colors = styles::colors();
    NumberInputGroup::new()
        .flex()
        .items_center()
        .w_full()
        .h(px(32.))
        .rounded_md()
        .border_1()
        .border_color(colors.line)
        .child(decrement("Decrease"))
        .child(control(label))
        .child(increment("Increase"))
}

fn decrement(label: &'static str) -> NumberInputDecrement {
    NumberInputDecrement::new()
        .aria_label(label)
        .w(px(32.))
        .h(px(30.))
        .flex()
        .justify_center()
        .items_center()
        .with_state(|part, state| {
            if state.disabled {
                part.opacity(0.45)
            } else {
                part
            }
        })
        .child("−")
}

fn increment(label: &'static str) -> NumberInputIncrement {
    NumberInputIncrement::new()
        .aria_label(label)
        .w(px(32.))
        .h(px(30.))
        .flex()
        .justify_center()
        .items_center()
        .with_state(|part, state| {
            if state.disabled {
                part.opacity(0.45)
            } else {
                part
            }
        })
        .child("+")
}

fn control(label: &'static str) -> NumberInputControl {
    NumberInputControl::new()
        .flex_1()
        .min_w_0()
        .px(px(4.))
        .aria_label(label)
}

fn field(label: &'static str, input: NumberInput, help: Option<&'static str>) -> Div {
    div().child(
        Field::new()
            .flex()
            .flex_col()
            .gap(px(5.))
            .child(FieldLabel::new().child(label))
            .child(input)
            .children(help.map(|help| FieldDescription::new().text_size(px(12.)).child(help))),
    )
}

fn example_field(label: &'static str, input: NumberInput, help: Option<&'static str>) -> Div {
    field(label, input.child(input_group(label)), help)
}

fn formatted(style: NumberStyle) -> NumberFormatOptions {
    NumberFormatOptions {
        style,
        ..Default::default()
    }
}

fn button(
    id: &'static str,
    label: &'static str,
    click: impl Fn(&ButtonActionDetails, &mut Window, &mut App) + 'static,
) -> AnyElement {
    styles::button(Button::new().id(id), false)
        .on_click(click)
        .child(label)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use crate::shared::LOGGED;
    use crate::tests::{mount, nodes, press};
    use gpui::TestAppContext;

    #[gpui::test]
    fn number_input_basic_steps_from_its_labeled_tab_stop(cx: &mut TestAppContext) {
        let cx = mount("number-input/basic", cx);
        assert!(
            nodes("SpinButton", cx)
                .iter()
                .any(|aria| aria["label"] == "Quantity")
        );
        assert!(
            nodes("Button", cx)
                .iter()
                .any(|aria| aria["label"] == "Increase")
        );
        press("tab up", cx);
        assert!(
            nodes("SpinButton", cx)
                .iter()
                .any(|aria| aria["numeric_value"] == 2.)
        );
    }

    #[gpui::test]
    fn number_input_controlled_demo_applies_a_keyboard_proposal(cx: &mut TestAppContext) {
        let cx = mount("number-input/controlled", cx);
        press("tab tab tab up", cx);
        assert!(
            nodes("SpinButton", cx)
                .iter()
                .any(|aria| aria["numeric_value"] == 5.)
        );
    }

    #[gpui::test]
    fn formatted_number_and_external_field_submit_canonical_values(cx: &mut TestAppContext) {
        let cx = mount("number-input/form", cx);
        press("tab tab up tab up tab tab enter", cx);
        let logs = LOGGED.take();
        let values = logs
            .last()
            .and_then(|entry| entry.strip_prefix("Submitted "))
            .expect("order submission");
        assert!(values.split('&').any(|entry| entry == "quantity=2"));
        assert!(values.split('&').any(|entry| entry == "tip=5"));
        assert!(values.split('&').any(|entry| entry == "gift-cards=1"));
    }
}
