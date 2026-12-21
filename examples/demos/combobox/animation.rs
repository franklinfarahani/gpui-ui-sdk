use crate::shared::styles;
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    button::Button,
    combobox::{Combobox, ComboboxOptions, ComboboxParts, create_combobox_controller},
    lists::ListItem,
};
use std::rc::Rc;

const FRAMEWORKS: [(&str, &str); 7] = [
    ("next", "Next.js"),
    ("sveltekit", "SvelteKit"),
    ("nuxt", "Nuxt"),
    ("remix", "Remix"),
    ("astro", "Astro"),
    ("solidstart", "SolidStart"),
    ("qwik", "Qwik City"),
];

pub(crate) fn example(_: &mut Window, cx: &mut App) -> impl IntoElement {
    let controller = create_combobox_controller();
    let colors = styles::colors();
    let mut options = ComboboxOptions::default();
    options.on_open_change_complete = Some(Rc::new(|open| {
        crate::shared::log(if open {
            "Finished opening"
        } else {
            "Finished closing"
        });
    }));
    options.items = FRAMEWORKS
        .into_iter()
        .map(|(value, label)| ListItem::new(value, label).into())
        .collect::<Vec<_>>()
        .into();
    options.controller = Some(controller.clone());
    options.label = Some("Framework".into());
    options.placeholder = Some("Select a framework".into());
    cx.new(|cx| {
        let mut combo = Combobox::new(options, cx);
        combo.set_parts(
            ComboboxParts {
                content_props: gpui_ui_sdk::combobox::ComboboxContentProps {
                    exit_duration: std::time::Duration::from_millis(160),
                    ..Default::default()
                },
                input: Rc::new(move |input| {
                    let controller = controller.clone();
                    div().flex().flex_col().gap_2().child("Framework").child(
                        div()
                            .flex()
                            .items_center()
                            .border_1()
                            .border_color(colors.line)
                            .rounded_md()
                            .child(input.flex_1().px_3().py_2())
                            .child(
                                Button::new()
                                    .aria_label("Show frameworks")
                                    .px_2()
                                    .child("⌄")
                                    .on_click(move |_, window, cx| {
                                        controller.focus(window, cx);
                                        controller.toggle(Default::default(), window, cx);
                                    }),
                            ),
                    )
                }),
                empty: Rc::new(|| div().p_2().child("No frameworks found.")),
                content: Rc::new(move || {
                    div()
                        .max_h(px(230.))
                        .p_1()
                        .border_1()
                        .border_color(colors.line)
                        .bg(colors.paper)
                        .rounded_md()
                }),
                item: Rc::new(move |item| {
                    div()
                        .flex()
                        .justify_between()
                        .px_3()
                        .py_2()
                        .rounded_md()
                        .when(item.highlighted, |item| item.bg(colors.surface_2))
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
