use super::variant::{SearchPopup, row};
use crate::shared::styles;
use gpui::{App, Context, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    combobox::{Combobox, ComboboxOptions, ComboboxParts},
    lists::{ListData, ListItem},
};
use std::rc::Rc;

pub(super) fn labels() -> ListData {
    [
        "Bug",
        "Feature",
        "Documentation",
        "Design",
        "Performance",
        "Security",
        "Testing",
    ]
    .into_iter()
    .map(|label| ListItem::new(label, label).into())
    .collect()
}

pub(super) fn field(
    label: &'static str,
    window: &mut Window,
    cx: &mut App,
    configure: impl FnOnce(
        &mut ComboboxOptions,
        &mut ComboboxParts,
        &mut Window,
        &mut Context<Combobox>,
    ),
) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .w_full()
        .child(label)
        .child(control(label, window, cx, configure))
}

pub(super) fn control(
    label: &'static str,
    window: &mut Window,
    cx: &mut App,
    configure: impl FnOnce(
        &mut ComboboxOptions,
        &mut ComboboxParts,
        &mut Window,
        &mut Context<Combobox>,
    ),
) -> impl IntoElement {
    let state = window.use_state(cx, |window, cx| {
        let popup = SearchPopup::default();
        let content = popup.clone();
        let mut clearance = px(12.);
        let combo = cx.new(|cx| {
            let mut options = ComboboxOptions::default();
            options.label = Some(label.into());
            options.multiple = true;
            let mut parts = ComboboxParts {
                chip: Some(Rc::new(|state, remove| {
                    let name = format!("Remove {}", state.label);
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .whitespace_nowrap()
                        .gap_1()
                        .px_2()
                        .py_1()
                        .rounded_md()
                        .bg(styles::colors().option_fill)
                        .text_sm()
                        .child(state.label)
                        .child(remove.bind(div().child(styles::x_icon()), name))
                })),
                input: Rc::new(|input| {
                    div().flex().flex_1().min_w(px(64.)).child(
                        input
                            .w_full()
                            .h(px(26.))
                            .px_1()
                            .focus_visible(styles::search_focus),
                    )
                }),
                item: Rc::new(|item| {
                    row(&item)
                        .child(item.label)
                        .when(item.selected, |row| row.child(styles::check_icon()))
                }),
                ..Default::default()
            };
            configure(&mut options, &mut parts, window, cx);
            let trigger = parts.trigger.is_some();
            let create = parts.create.is_some();
            if parts.select_all.is_some() || create {
                clearance += px(40.);
            }
            parts.content = Rc::new(move || {
                // Create is a sibling of the results. An empty list should
                // occupy no space above that action.
                content.content().when(create, |list| list.p_0().border_0())
            });
            parts.chips = Rc::new(move || {
                div()
                    .flex()
                    .items_center()
                    .w_full()
                    .flex_wrap()
                    .gap_1()
                    .p_1()
                    .when(trigger, |field| field.pr_10())
                    .border_1()
                    .border_color(styles::colors().input_edge)
                    .rounded_md()
            });
            let mut combo = Combobox::new(options, cx);
            combo.set_parts(parts, cx);
            combo
        });
        (combo, popup, clearance)
    });
    let (combo, popup, clearance) = state.read(cx).clone();
    div()
        .flex()
        .flex_col()
        .gap_2()
        .w_full()
        .on_children_prepainted(move |children, window, _| {
            if let Some(field) = children.last() {
                popup.measure_with_clearance(field, window, clearance);
            }
        })
        .child(Combobox::bind(&combo))
}
