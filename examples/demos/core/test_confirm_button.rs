// Adapted from UI SDK's confirm-button testing example (Apache-2.0).
use crate::shared::styles;
use gpui::{
    App, Context, KeyUpEvent, Keystroke, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    Pixels, PlatformInput, Point, Render, Window, div, prelude::*,
};
use gpui_ui_sdk::{
    button::{Button, ButtonType},
    checkbox::{Checkbox, CheckboxIndicator},
    kernel::{ChangeReason, ChangeSource},
    label::Label,
};
use std::{cell::Cell, rc::Rc};

pub(super) type Target = Rc<Cell<Option<Point<Pixels>>>>;
pub(super) type Check = (&'static str, Option<bool>);

pub(super) fn labeled_checkbox(text: &'static str, checkbox: Checkbox) -> Label {
    styles::check_label(Label::new())
        .py_1()
        .child(
            styles::checkbox(checkbox.aria_label(text))
                .focus_visible(styles::search_focus)
                .child(styles::checkbox_indicator(
                    CheckboxIndicator::new().child(styles::check_icon()),
                )),
        )
        .child(text)
}

pub(super) fn target(element: impl IntoElement, at: Target) -> gpui::Div {
    div()
        .on_children_prepainted(move |children, _, _| {
            at.set(children.first().map(|bounds| bounds.center()));
        })
        .child(element)
}

pub(super) fn snapshot(window: &Window) -> Option<serde_json::Value> {
    window
        .debug_a11y_tree_json()
        .and_then(|tree| serde_json::from_str(&tree).ok())
}

pub(super) fn has_label(window: &Window, role: &str, label: &str) -> Option<bool> {
    let tree = snapshot(window)?;
    let nodes = tree["nodes"].as_object()?;
    Some(
        nodes
            .values()
            .any(|node| node["aria"]["role"] == role && node["aria"]["label"] == label),
    )
}

pub(super) fn hover(window: &mut Window, cx: &mut App, position: Point<Pixels>) {
    window.dispatch_event(
        PlatformInput::MouseMove(MouseMoveEvent {
            position,
            ..Default::default()
        }),
        cx,
    );
}

pub(super) fn click(window: &mut Window, cx: &mut App, position: Point<Pixels>) {
    hover(window, cx, position);
    window.dispatch_event(
        PlatformInput::MouseDown(MouseDownEvent {
            position,
            button: MouseButton::Left,
            click_count: 1,
            ..Default::default()
        }),
        cx,
    );
    window.dispatch_event(
        PlatformInput::MouseUp(MouseUpEvent {
            position,
            button: MouseButton::Left,
            click_count: 1,
            ..Default::default()
        }),
        cx,
    );
}

pub(super) fn key(window: &mut Window, cx: &mut App, name: &'static str) {
    if let Ok(keystroke) = Keystroke::parse(name) {
        dispatch_key(window, cx, keystroke);
    }
}

pub(super) fn type_text(window: &mut Window, cx: &mut App, text: &str) {
    for letter in text.chars() {
        let text = letter.to_string();
        dispatch_key(
            window,
            cx,
            Keystroke {
                key: text.clone(),
                key_char: Some(text),
                modifiers: Default::default(),
            },
        );
    }
}

fn dispatch_key(window: &mut Window, cx: &mut App, keystroke: Keystroke) {
    window.dispatch_keystroke(keystroke.clone(), cx);
    window.dispatch_event(PlatformInput::KeyUp(KeyUpEvent { keystroke }), cx);
}

pub(super) fn after_frame(window: &mut Window, next: impl FnOnce(&mut Window, &mut App) + 'static) {
    window.on_next_frame(move |window, cx| {
        // Deliver input outside the paint callback, after editor observers run.
        window.defer(cx, next);
    });
}

pub(super) fn results(checks: &[Check]) -> impl IntoElement {
    let colors = styles::colors();
    div()
        .id("results")
        .role(gpui::Role::List)
        .aria_label("Results")
        .flex()
        .flex_col()
        .gap_1()
        .rounded_md()
        .bg(colors.surface_2)
        .p_2()
        .children(checks.iter().map(|&(label, ok)| {
            let text = match ok {
                Some(true) => format!("✓ {label}"),
                Some(false) => format!("✗ {label}"),
                None => format!("{label} (accessibility tree unavailable)"),
            };
            div()
                .id(label)
                .role(gpui::Role::ListItem)
                .aria_label(text.clone())
                .when(ok == Some(false), |row| row.text_color(colors.danger))
                .when(ok.is_none(), |row| row.text_color(colors.muted))
                .child(text)
        }))
}

#[derive(Default)]
struct ConfirmTest {
    target: Target,
    armed: bool,
    changes: Vec<(ChangeReason, ChangeSource)>,
    checks: Vec<Check>,
}

impl Render for ConfirmTest {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let action = cx.weak_entity();
        let runner = action.clone();
        let label = if self.armed { "Confirm" } else { "Delete" };
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                styles::button(Button::new().id("run-confirm-test"), true)
                    .focus_visible(styles::search_focus)
                    .child("Run the Test")
                    .on_click(move |_, window, cx| {
                        let runner = runner.clone();
                        window.defer(cx, move |window, cx| {
                            let Ok(at) = runner.update(cx, |fixture, cx| {
                                fixture.armed = false;
                                fixture.changes.clear();
                                cx.notify();
                                fixture.target.clone()
                            }) else {
                                return;
                            };
                            window.draw(cx).clear(cx);
                            if let Some(position) = at.get() {
                                click(window, cx, position);
                            }
                            let Ok(first) = runner.update(cx, |fixture, _| {
                                (fixture.armed, fixture.changes.last().copied())
                            }) else {
                                return;
                            };
                            window.draw(cx).clear(cx);
                            key(window, cx, "enter");
                            window.draw(cx).clear(cx);
                            let is_button = has_label(window, "Button", "Delete");
                            let _ = runner.update(cx, |fixture, cx| {
                                fixture.checks = vec![
                                    ("A click arms the button", Some(first.0)),
                                    (
                                        "The change says why: press",
                                        Some(matches!(first.1, Some((ChangeReason::Press, _)))),
                                    ),
                                    (
                                        "And how: mouse",
                                        Some(matches!(first.1, Some((_, ChangeSource::Mouse)))),
                                    ),
                                    (
                                        "Enter confirms, and disarms it",
                                        Some(!fixture.armed && fixture.changes.len() == 2),
                                    ),
                                    (
                                        "From the keyboard",
                                        Some(matches!(
                                            fixture.changes.last(),
                                            Some((_, ChangeSource::Keyboard))
                                        )),
                                    ),
                                    ("The button is a button", is_button),
                                ];
                                cx.notify();
                            });
                        });
                    }),
            )
            .when(!self.checks.is_empty(), |fixture| {
                fixture.child(results(&self.checks))
            })
            .child(target(
                styles::button(Button::new().id("test-confirm-target"), false)
                    .focus_visible(styles::search_focus)
                    .r#type(ButtonType::Button)
                    .aria_label(label)
                    .child(label)
                    .on_click(move |details, _, cx| {
                        let _ = action.update(cx, |fixture, cx| {
                            fixture.armed = !fixture.armed;
                            fixture.changes.push((ChangeReason::Press, details.source));
                            cx.notify();
                        });
                    }),
                self.target.clone(),
            ))
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_keyed_state("confirm-test", cx, |_, _| ConfirmTest::default())
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;

    #[gpui::test]
    fn run_controls_execute_native_confirm_and_input_checks(cx: &mut TestAppContext) {
        for (name, expected) in [("test-confirm-button", 6), ("test-inputs", 4)] {
            let view = crate::tests::mount(&format!("core/{name}"), cx);
            crate::tests::press("tab enter", view);
            for _ in 0..6 {
                view.update(|window, cx| window.simulate_next_frame(cx));
                view.run_until_parked();
            }
            let actual = crate::tests::nodes("ListItem", view);
            assert_eq!(actual.len(), expected, "{name}: {actual:?}");
            assert!(
                actual.iter().all(|node| node["label"]
                    .as_str()
                    .is_some_and(|text| text.starts_with("✓ "))),
                "{name}: {actual:?}"
            );
        }
    }
}
