use crate::shared::styles;
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::listbox::{
    Listbox, ListboxActivation, ListboxItem, ListboxItemIndicator, ListboxOptions, ListboxValue,
};
pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    let colors = styles::colors();
    let frameworks = [
        ("next", "Next.js"),
        ("remix", "Remix"),
        ("astro", "Astro"),
        ("nuxt", "Nuxt"),
        ("sveltekit", "SvelteKit"),
    ];
    let mut options = ListboxOptions::default();
    options.default_value = Some(ListboxValue::Single(Some("next".into())));
    options.activation = Some(ListboxActivation::Manual);
    let options = options.on_value_change(|value, _| {
        if let ListboxValue::Single(Some(value)) = value
            && let Some(key) = value.get::<gpui::SharedString>()
        {
            crate::shared::follow_fragment(key);
        }
    });
    Listbox::with_options(options)
        .aria_label("Framework docs")
        .border_1()
        .border_color(colors.line)
        .rounded_md()
        .p_1()
        .children(frameworks.map(|(value, label)| {
            ListboxItem::new(value)
                .flex()
                .items_center()
                .justify_between()
                .px_3()
                .py_2()
                .with_state(move |item, state| {
                    item.when(state.highlighted, |item| item.bg(colors.surface_2))
                })
                .child(label)
                .child(ListboxItemIndicator::new(false).child("↗"))
        }))
}

#[cfg(test)]
#[gpui::test]
fn activating_remix_selects_the_option_and_follows_the_fragment(cx: &mut gpui::TestAppContext) {
    let view = crate::tests::mount("listbox/render", cx);
    crate::tests::press("tab down enter", view);
    assert!(
        crate::tests::nodes("ListBoxOption", view)
            .iter()
            .any(|item| item["label"] == "Remix" && item["selected"] == true)
    );
    assert_eq!(crate::shared::LOGGED.take(), ["#remix"]);
}
