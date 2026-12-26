// Adapted from UI SDK's page stepper example (Apache-2.0).
use crate::shared::styles;
use gpui::{App, Context, FocusHandle, Render, Window, accesskit::Role, div, prelude::*};
use gpui_ui_sdk::{
    checkbox::{Checkbox, CheckboxIndicator},
    label::Label,
};

struct PageStepper {
    page: i32,
    rtl: bool,
    focus: FocusHandle,
}

impl Render for PageStepper {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.weak_entity();
        let colors = styles::colors();
        let pages = if self.rtl {
            [5, 4, 3, 2, 1]
        } else {
            [1, 2, 3, 4, 5]
        };
        styles::stack()
            .child(
                Label::new()
                    .map(styles::check_label)
                    .child(
                        Checkbox::new()
                            .map(styles::checkbox)
                            .checked(self.rtl)
                            .on_checked_change(move |next, _, _, cx| {
                                let _ = view.update(cx, |this, cx| {
                                    this.rtl = *next == true.into();
                                    cx.notify();
                                });
                            })
                            .child(
                                CheckboxIndicator::new()
                                    .map(styles::checkbox_indicator)
                                    .child(styles::check_icon()),
                            ),
                    )
                    .child("Right to left"),
            )
            .child(
                div()
                    .id("page-stepper")
                    .track_focus(&self.focus)
                    .role(Role::SpinButton)
                    .aria_label("Page")
                    .aria_min_numeric_value(1.)
                    .aria_max_numeric_value(5.)
                    .aria_numeric_value(f64::from(self.page))
                    .border_1()
                    .border_color(colors.line)
                    .rounded_md()
                    .p_2()
                    .child(format!("Page {} of 5", self.page))
                    .child(div().flex().gap_2().children(pages.map(|page| {
                        div()
                            .px_1()
                            .text_color(if page == self.page {
                                colors.ink
                            } else {
                                colors.muted
                            })
                            .child(page.to_string())
                    })))
                    .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, window, cx| {
                        let step = match event.keystroke.key.as_str() {
                            "right" => 1,
                            "left" => -1,
                            _ => return,
                        };
                        this.page = (this.page + if this.rtl { -step } else { step }).clamp(1, 5);
                        window.prevent_default();
                        cx.stop_propagation();
                        cx.notify();
                    })),
            )
            .child(if self.rtl {
                "Next page: ← Left arrow"
            } else {
                "Next page: → Right arrow"
            })
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, cx| PageStepper {
        page: 1,
        rtl: false,
        focus: cx.focus_handle().tab_stop(true),
    })
}
