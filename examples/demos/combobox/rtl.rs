// Adapted from UI SDK's RTL Combobox example (Apache-2.0).
use super::variant::{SearchPopup, row};
use crate::shared::styles;
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    combobox::{Combobox, ComboboxOptions, ComboboxParts},
    lists::ListItem,
};
use std::rc::Rc;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, cx| {
        let mut options = ComboboxOptions::default();
        options.label = Some("المدينة".into());
        options.placeholder = Some("ابحث عن مدينة…".into());
        options.items = [
            ("cairo", "القاهرة"),
            ("dubai", "دبي"),
            ("riyadh", "الرياض"),
            ("beirut", "بيروت"),
            ("amman", "عمّان"),
            ("rabat", "الرباط"),
        ]
        .into_iter()
        .map(|(key, label)| ListItem::new(key, label).into())
        .collect();

        let popup = SearchPopup::default();
        let anchor = popup.clone();
        let mut combo = Combobox::new(options, cx);
        // Mirror the parts explicitly because GPUI does not inherit a DOM dir.
        combo.set_parts(
            ComboboxParts {
                rtl: true,
                input: Rc::new(move |input| {
                    let anchor = anchor.clone();
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .text_right()
                        .on_children_prepainted(move |children, window, _| {
                            if let Some(field) = children.last() {
                                anchor.measure(field, window);
                            }
                        })
                        .child("المدينة")
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .rounded_md()
                                .border_1()
                                .border_color(styles::colors().input_edge)
                                .bg(styles::colors().surface_1)
                                .child(
                                    input
                                        .flex_1()
                                        .min_w_0()
                                        .pl(px(48.))
                                        .pr_3()
                                        .py_2()
                                        .text_right()
                                        .focus_visible(styles::search_focus),
                                ),
                        )
                }),
                trigger_label: Some("عرض المدن".into()),
                trigger: Some(Rc::new(|_, button| {
                    div()
                        .absolute()
                        .left_0()
                        .bottom_0()
                        .block_mouse_except_scroll()
                        .debug_selector(|| "search-trigger".into())
                        .child(
                            button
                                .flex()
                                .items_center()
                                .justify_center()
                                .size(px(36.))
                                .child(styles::chevron_down_icon()),
                        )
                })),
                content: Rc::new(move || popup.content().text_right()),
                empty: Some(Rc::new(|_| div().p_2().text_right().child("لا توجد نتائج."))),
                item: Rc::new(|item| {
                    row(&item)
                        .flex_row_reverse()
                        .text_right()
                        .child(item.label)
                        .when(item.selected, |row| row.child(styles::check_icon()))
                }),
                ..Default::default()
            },
            cx,
        );
        combo
    })
}
