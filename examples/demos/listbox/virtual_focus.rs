use crate::shared::{log, styles};
use gpui::{App, SharedString, Window, prelude::*};
use gpui_ui_sdk::listbox::{
    Listbox, ListboxActivation, ListboxItem, ListboxItemIndicator, ListboxOptions, ListboxValue,
};

const FRAMEWORKS: [(&str, &str); 5] = [
    ("next", "Next.js"),
    ("remix", "Remix"),
    ("astro", "Astro"),
    ("nuxt", "Nuxt"),
    ("sveltekit", "SvelteKit"),
];

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    let colors = styles::colors();
    Listbox::with_options(ListboxOptions::default().on_value_change(|value, details| {
        let label = match value {
            ListboxValue::Single(Some(value)) => {
                value.get::<SharedString>().map_or("Nothing", AsRef::as_ref)
            }
            _ => "Nothing",
        };
        log(format!("{label} ({:?})", details.reason));
    }))
    .activation(ListboxActivation::Manual)
    .virtual_focus(true)
    .aria_label("Framework")
    .border_1()
    .border_color(colors.line)
    .rounded_md()
    .p_1()
    .with_state(|list, state| {
        let keyboard = state.modality == Some("keyboard");
        list.children(FRAMEWORKS.map(|(value, label)| {
            ListboxItem::new(value)
                .flex()
                .justify_between()
                .px_3()
                .py(gpui::px(6.))
                .with_state(move |part, state| {
                    styles::search_option(part, state.highlighted)
                        .border_2()
                        .when(!keyboard, |part| {
                            part.border_color(gpui::transparent_black())
                        })
                })
                .child(label)
                .child(ListboxItemIndicator::new(false).child("✓"))
        }))
    })
}
