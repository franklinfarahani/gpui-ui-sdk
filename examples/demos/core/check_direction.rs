// Adapted from UI SDK's direction check (Apache-2.0).
use super::test_confirm_button::key;
use crate::shared::styles;
use gpui::{App, Context, FocusHandle, Render, Window, accesskit::Role, div, prelude::*};
use gpui_ui_sdk::{
    button::Button,
    checkbox::{Checkbox, CheckboxIndicator},
    label::Label,
};
use std::{cell::Cell, rc::Rc};

#[derive(Clone)]
struct Pager {
    page: Rc<Cell<i32>>,
    focus: FocusHandle,
    rtl: bool,
}

impl Pager {
    fn press(&self, arrow: &'static str, window: &mut Window, cx: &mut App) -> Option<i32> {
        self.page.set(1);
        self.focus.focus(window, cx);
        if !self.focus.is_focused(window) {
            return None;
        }
        key(window, cx, arrow);
        self.focus.is_focused(window).then(|| self.page.get())
    }

    fn render(&self, ignore_direction: bool) -> impl IntoElement {
        let pager = self.clone();
        let label = if self.rtl {
            "Right-to-left pager"
        } else {
            "Left-to-right pager"
        };
        let colors = styles::colors();
        let page = self.page.get();
        div()
            .id(label)
            .track_focus(&self.focus)
            .role(Role::SpinButton)
            .aria_label(label)
            .aria_numeric_value(f64::from(page))
            .aria_min_numeric_value(1.)
            .aria_max_numeric_value(5.)
            .border_1()
            .border_color(colors.line)
            .rounded_md()
            .p_2()
            .child(format!("{label} · Page {page} of 5"))
            .on_key_down(move |event: &gpui::KeyDownEvent, window, cx| {
                let offset = match event.keystroke.key.as_str() {
                    "right" => 1,
                    "left" => -1,
                    _ => return,
                };
                let offset = if pager.rtl && !ignore_direction {
                    -offset
                } else {
                    offset
                };
                pager.page.set((pager.page.get() + offset).clamp(1, 5));
                window.prevent_default();
                cx.stop_propagation();
                window.refresh();
            })
    }
}

fn check(pagers: &[Pager; 2], window: &mut Window, cx: &mut App) -> String {
    let original = window.focused(cx);
    let result = [("right", "left"), ("left", "right")]
        .into_iter()
        .try_for_each(|(ltr, rtl)| {
            match (
                pagers[0].press(ltr, window, cx),
                pagers[1].press(rtl, window, cx),
            ) {
                (None, _) | (_, None) => Err("The check could not focus both pagers.".into()),
                (Some(a), Some(b)) if a != b => Err(format!(
                    "{ltr} in LTR selected page {a}, while {rtl} in RTL selected page {b}."
                )),
                (Some(1), Some(_)) if ltr == "right" => {
                    Err("Right did not advance the LTR pager.".into())
                }
                _ => Ok(()),
            }
        });
    if let Some(focus) = original {
        focus.focus(window, cx);
    }
    result.map_or_else(
        |error| error,
        |()| "Passes: the arrows swap in right-to-left text.".into(),
    )
}

struct DirectionCheck {
    pagers: [Pager; 2],
    ignore_direction: bool,
    result: Option<String>,
}

impl Render for DirectionCheck {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let runner = cx.weak_entity();
        let toggle = runner.clone();
        let pagers = self.pagers.clone();
        styles::stack()
            .child(
                div()
                    .id("run-direction-check")
                    .debug_selector(|| "run-direction-check".into())
                    .child(
                        styles::button(Button::new().aria_label("Check Both Directions"), true)
                            .child("Check Both Directions")
                            .on_click(move |_, window, cx| {
                                let runner = runner.clone();
                                let pagers = pagers.clone();
                                window.defer(cx, move |window, cx| {
                                    let result = check(&pagers, window, cx);
                                    let _ = runner.update(cx, |view, cx| {
                                        view.result = Some(result);
                                        cx.notify();
                                    });
                                });
                            }),
                    ),
            )
            .child(
                Label::new()
                    .map(styles::check_label)
                    .child(
                        div()
                            .id("direction-toggle")
                            .debug_selector(|| "direction-toggle".into())
                            .w(gpui::px(16.))
                            .child(
                                Checkbox::new()
                                    .map(styles::checkbox)
                                    .checked(self.ignore_direction)
                                    .child(
                                        CheckboxIndicator::new()
                                            .map(styles::checkbox_indicator)
                                            .child(styles::check_icon()),
                                    )
                                    .on_checked_change(move |value, _, _, cx| {
                                        let _ = toggle.update(cx, |view, cx| {
                                            view.ignore_direction = *value == true.into();
                                            view.result = None;
                                            cx.notify();
                                        });
                                    }),
                            ),
                    )
                    .child("Ignore the direction"),
            )
            .children(
                self.pagers
                    .iter()
                    .map(|pager| pager.render(self.ignore_direction)),
            )
            .children(self.result.iter().map(|text| {
                div()
                    .id("direction-result")
                    .role(Role::Status)
                    .aria_label(text.clone())
                    .child(text.clone())
            }))
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_keyed_state("check-directions", cx, |_, cx| DirectionCheck {
        pagers: [false, true].map(|rtl| Pager {
            page: Rc::new(Cell::new(1)),
            focus: cx.focus_handle().tab_stop(true),
            rtl,
        }),
        ignore_direction: false,
        result: None,
    })
}

#[cfg(test)]
mod tests {
    use crate::tests::{click, mount, nodes};
    use gpui::TestAppContext;

    #[gpui::test]
    fn both_directions_reports_native_pager_agreement_and_disagreement(cx: &mut TestAppContext) {
        let view = mount("core/check-direction", cx);
        click("run-direction-check", view);
        let result = nodes("Status", view);
        assert!(
            result
                .iter()
                .any(|node| node["label"] == "Passes: the arrows swap in right-to-left text."),
            "{result:?}"
        );
        click("direction-toggle", view);
        assert!(
            nodes("Status", view).is_empty(),
            "the checkbox should clear the prior result"
        );
        click("run-direction-check", view);
        let result = nodes("Status", view);
        assert!(
            result.iter().any(|node| node["label"]
                == "right in LTR selected page 2, while left in RTL selected page 1."),
            "{result:?}"
        );
    }
}
