use super::variant::{SearchPopup, keyword_countries};
use crate::shared::styles;
use gpui::{App, Context, Entity, Render, Role, Window, div, prelude::*, px};
use gpui_ui_sdk::combobox::{
    Combobox, ComboboxChipsOverflowProps, ComboboxOptions, ComboboxParts, ComboboxSelection,
    ComboboxValue, ComboboxValueProps,
};
use std::rc::Rc;

struct CountryChips {
    combo: Entity<Combobox>,
    summary: ComboboxValueProps,
    popup: SearchPopup,
}

impl Render for CountryChips {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let summary = ComboboxValue::bind(self.combo.read(cx), &self.summary, |state| {
            styles::hint().when_some(state.label, |hint, label| {
                hint.child(
                    div()
                        .id("country-summary")
                        .role(Role::Label)
                        .aria_label(label.clone())
                        .child(label),
                )
            })
        });
        let popup = self.popup.clone();
        div()
            .on_children_prepainted(move |children, window, _| {
                if let Some(field) = children.get(1) {
                    popup.measure(field, window);
                }
            })
            .flex()
            .flex_col()
            .gap_2()
            .w(px(320.))
            .max_w_full()
            .child("Countries")
            .child(self.combo.clone())
            .child(summary)
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, cx| {
        let mut options = ComboboxOptions::default().items(keyword_countries());
        options.label = Some("Countries".into());
        options.placeholder = Some("Add…".into());
        options.multiple = true;
        options.default_value = Some(ComboboxSelection::Multiple(
            ["fr", "jp", "se", "de", "ch"]
                .into_iter()
                .map(Into::into)
                .collect(),
        ));
        let popup = SearchPopup::default();
        let content = popup.clone();
        let combo = cx.new(|cx| {
            let mut combo = Combobox::new(options, cx);
            combo.set_parts(
                ComboboxParts {
                    chips: Rc::new(|| {
                        div()
                            .flex()
                            .items_center()
                            .w_full()
                            .gap_1()
                            .p_1()
                            .border_1()
                            .border_color(styles::colors().input_edge)
                            .rounded_md()
                    }),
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
                    chips_overflow: Some(ComboboxChipsOverflowProps {
                        reserve: px(76.),
                        gap: px(4.),
                        render: Rc::new(|state| {
                            let count = format!("+{}", state.count);
                            let title = state
                                .labels
                                .iter()
                                .map(|label| label.as_ref())
                                .collect::<Vec<&str>>()
                                .join(", ");
                            div()
                                .flex_none()
                                .px_1()
                                .text_xs()
                                .text_color(styles::colors().muted)
                                .child(
                                    div()
                                        .id("country-overflow")
                                        .role(Role::Label)
                                        .aria_label(count.clone())
                                        .aria_description(title)
                                        .child(count),
                                )
                        }),
                    }),
                    input: Rc::new(|input| {
                        div().flex().flex_1().min_w(px(64.)).child(
                            input
                                .w_full()
                                .h(px(24.))
                                .px_1()
                                .focus_visible(styles::search_focus),
                        )
                    }),
                    content: Rc::new(move || content.content()),
                    empty: Some(Rc::new(|_| div().px_2().child("No countries found."))),
                    item: Rc::new(|item| {
                        super::variant::row(&item)
                            .child(item.label)
                            .when(item.selected, |item| item.child(styles::check_icon()))
                    }),
                    ..Default::default()
                },
                cx,
            );
            combo
        });
        cx.observe(&combo, |_, _, cx| cx.notify()).detach();
        CountryChips {
            combo,
            popup,
            summary: ComboboxValueProps {
                max_labels: Some(2),
                get_more_label: Some(Rc::new(|count| format!("{count} more").into())),
            },
        }
    })
}
