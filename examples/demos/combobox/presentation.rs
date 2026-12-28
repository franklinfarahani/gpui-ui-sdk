use super::variant::{TriggerValue, framework_options, framework_parts};
use crate::shared::styles;
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::combobox::{Combobox, ComboboxPresentation};
use std::{cell::Cell, rc::Rc};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let height = window
        .use_state(cx, |_, _| Rc::new(Cell::new(px(0.))))
        .read(cx)
        .clone();
    height.set((window.viewport_size().height * 0.85 - px(40.)).max(px(40.)));
    window.use_state(cx, |_, cx| {
        let mut options = framework_options();
        options.presentation = Some(ComboboxPresentation::Sheet);
        let owner = cx.weak_entity();
        let mut combo = Combobox::new(options, cx);
        let mut parts = framework_parts();
        parts.trigger = Some(Rc::new(move |_, button| {
            div().flex().flex_col().gap_2().child("Framework").child(
                styles::button(button, false)
                    .w_full()
                    .justify_between()
                    .child(TriggerValue(owner.clone(), "Select a framework"))
                    .child(styles::chevron_down_icon()),
            )
        }));
        parts.input = Rc::new(|input| {
            div().flex().bg(styles::colors().paper).child(
                input
                    .flex_1()
                    .min_w_0()
                    .px_3()
                    .py_2()
                    .focus_visible(styles::search_focus),
            )
        });
        parts.content = Rc::new(move || {
            div()
                .w_full()
                .max_h(height.get())
                .p_1()
                .bg(styles::colors().paper)
                .rounded_md()
        });
        combo.set_parts(parts, cx);
        combo
    })
}
