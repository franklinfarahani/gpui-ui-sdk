use super::{control, field, formatted};
use crate::shared::styles;
use gpui::{App, FocusHandle, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    number::NumberStyle,
    number_input::{NumberInput, NumberInputDecrement, NumberInputGroup, NumberInputIncrement},
    tooltip::{Tooltip, TooltipContent, TooltipOptions, TooltipTrigger, TooltipTriggerProps},
};
use std::rc::Rc;

struct ColderHint {
    tooltip: Rc<Tooltip>,
    trigger: FocusHandle,
    content: FocusHandle,
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let colors = styles::colors();
    let hint = window.use_state(cx, |window, cx| ColderHint {
        tooltip: Rc::new(Tooltip::new(TooltipOptions::default(), window, cx)),
        trigger: cx.focus_handle(),
        content: cx.focus_handle(),
    });
    let hint = hint.read(cx);
    let tooltip = hint.tooltip.clone();
    let trigger_focus = hint.trigger.clone();
    let content_focus = hint.content.clone();
    field(
        "Temperature",
        NumberInput::new()
            .default_value(-2.)
            .min(-20.)
            .max(40.)
            .format(formatted(NumberStyle::Unit("celsius".into())))
            .child(
                NumberInputGroup::new()
                    .flex()
                    .gap(px(8.))
                    .child(NumberInputDecrement::new().aria_label("Colder").render(
                        move |props, state, window, cx| {
                            let hint = if state.at_bound {
                                "As cold as it goes"
                            } else {
                                "Colder"
                            };
                            let trigger = TooltipTrigger::bind(
                                Some(&tooltip),
                                "colder-hint".into(),
                                trigger_focus,
                                None,
                                TooltipTriggerProps {
                                    label: Some("Colder".into()),
                                    text: Some(hint.into()),
                                    ..Default::default()
                                },
                                window,
                                cx,
                                |_| {
                                    div()
                                        .id("colder-tooltip-target")
                                        .debug_selector(|| "colder-tooltip-target".into())
                                        .child(props.apply(div().p_2().child("−")))
                                },
                            );
                            let popup = TooltipContent::bind(
                                &tooltip,
                                content_focus,
                                Default::default(),
                                window,
                                cx,
                                move |_| {
                                    div()
                                        .p_2()
                                        .rounded_md()
                                        .bg(colors.ink)
                                        .text_color(colors.paper)
                                        .child(hint)
                                },
                            );
                            div().relative().child(trigger).children(popup)
                        },
                    ))
                    .child(
                        div()
                            .id("temperature-demo-editor")
                            .debug_selector(|| "temperature-demo-editor".into())
                            .w(px(112.))
                            .child(control("Temperature").w_full()),
                    )
                    .child(NumberInputIncrement::new().aria_label("Warmer").with_state(
                        |button, state| button.child(if state.at_bound { "Max" } else { "+" }),
                    )),
            ),
        None,
    )
}

#[cfg(test)]
#[gpui::test]
fn colder_hover_mounts_the_hint_and_end_moves_temperature_to_its_limit(
    cx: &mut gpui::TestAppContext,
) {
    let clock = cx.executor();
    let view = crate::tests::mount("number-input/render", cx);
    let colder = view.debug_bounds("colder-tooltip-target").unwrap().center();
    view.simulate_mouse_move(colder, None, Default::default());
    view.run_until_parked();
    clock.advance_clock(std::time::Duration::from_secs(1));
    view.run_until_parked();
    assert!(!crate::tests::nodes("Tooltip", view).is_empty());
    crate::tests::click("temperature-demo-editor", view);
    crate::tests::press("end", view);
    assert!(
        crate::tests::nodes("SpinButton", view)
            .iter()
            .any(|spin| spin["numeric_value"] == 40.)
    );
}
