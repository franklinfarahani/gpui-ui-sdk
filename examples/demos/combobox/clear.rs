use crate::shared::{log, styles};
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    combobox::{
        Combobox, ComboboxOptions, ComboboxParts, ComboboxSelection, create_combobox_controller,
    },
    lists::ListItem,
};
use std::rc::Rc;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, cx| {
        let controller = create_combobox_controller();
        let mut options = ComboboxOptions::default().on_value_change(|selection, details| {
            log(format!("{selection:?} ({:?})", details.reason))
        });
        options.controller = Some(controller.clone());
        options.label = Some("Framework".into());
        options.placeholder = Some("Select a framework".into());
        options.items = [
            ("next", "Next.js"),
            ("sveltekit", "SvelteKit"),
            ("nuxt", "Nuxt"),
            ("remix", "Remix"),
            ("astro", "Astro"),
            ("solidstart", "SolidStart"),
            ("qwik", "Qwik City"),
        ]
        .into_iter()
        .map(|(value, label)| ListItem::new(value, label).into())
        .collect::<Vec<_>>()
        .into();
        options.default_value = Some(ComboboxSelection::Single(Some("sveltekit".into())));

        let mut combo = Combobox::new(options, cx);
        combo.set_parts(
            ComboboxParts {
                input: Rc::new(move |input| {
                    let input = input.focus_visible(styles::search_focus);
                    let controller = controller.clone();
                    div().flex().flex_col().gap_2().child("Framework").child(
                        div()
                            .flex()
                            .items_center()
                            .border_1()
                            .rounded_md()
                            .border_color(styles::colors().input_edge)
                            .child(input.flex_1().min_w(px(60.)).px_2().py_2())
                            .child(
                                gpui_ui_sdk::button::Button::new()
                                    .aria_label("Clear selection")
                                    .px_2()
                                    .child("×")
                                    .on_click({
                                        let controller = controller.clone();
                                        move |_, window, cx| {
                                            controller.clear(Default::default(), window, cx);
                                        }
                                    }),
                            )
                            .child(
                                gpui_ui_sdk::button::Button::new()
                                    .aria_label("Show options")
                                    .px_2()
                                    .child("⌄")
                                    .on_click(move |_, window, cx| {
                                        controller.focus(window, cx);
                                        controller.toggle(Default::default(), window, cx);
                                    }),
                            ),
                    )
                }),
                content: Rc::new(move || {
                    div()
                        .max_h(px(260.))
                        .p_1()
                        .bg(styles::colors().paper)
                        .border_1()
                        .border_color(styles::colors().input_edge)
                        .rounded_md()
                }),
                empty: Some(Rc::new(|_| div().px_2().child("No options found."))),
                item: Rc::new(move |item| {
                    div()
                        .h(px(32.))
                        .flex()
                        .items_center()
                        .justify_between()
                        .px_2()
                        .when(item.disabled, |item| item.opacity(0.5))
                        .map(|row| styles::search_option(row, item.highlighted))
                        .child(item.label)
                        .when(item.selected, |item| item.child("✓"))
                }),
                ..Default::default()
            },
            cx,
        );
        combo
    })
}
