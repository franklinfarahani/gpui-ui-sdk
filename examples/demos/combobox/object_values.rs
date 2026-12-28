use super::variant::{action, search_parts};
use crate::shared::log;
use gpui::{App, IntoElement, Styled as _, Window, div, prelude::*};
use gpui_ui_sdk::{
    combobox::{Combobox, ComboboxOptions, ComboboxSelection},
    form::Form,
    lists::ListItem,
};

#[derive(Debug)]
struct Reviewer {
    id: &'static str,
    name: &'static str,
}

impl gpui_ui_sdk::kernel::ItemKey for Reviewer {
    fn item_key(&self) -> gpui::SharedString {
        self.id.into()
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let names = [
        ("ada", "Ada Lovelace"),
        ("grace", "Grace Hopper"),
        ("barbara", "Barbara Liskov"),
    ];
    let reviewers = names
        .into_iter()
        .map(|(id, name)| ListItem::new(Reviewer { id, name }, name).into())
        .collect::<Vec<_>>()
        .into();
    let mut options = ComboboxOptions::default()
        .items(reviewers)
        .name(Some("reviewer".into()))
        .item_to_value(|value| value.get::<Reviewer>().expect("reviewer value").id.into())
        .item_to_label(|value| value.get::<Reviewer>().expect("reviewer value").name.into())
        .is_item_equal_to_value(|left, right| {
            left.get::<Reviewer>().map(|reviewer| reviewer.id)
                == right.get::<Reviewer>().map(|reviewer| reviewer.id)
        })
        .on_value_change(|selected, _| {
            if let ComboboxSelection::Single(Some(value)) = selected
                && let Some(reviewer) = value.get::<Reviewer>()
            {
                log(format!("Selected {} ({})", reviewer.name, reviewer.id));
            }
        });
    options.label = Some("Reviewer".into());
    let combo = window.use_state(cx, |_, cx| {
        let mut combo = Combobox::new(options, cx);
        let mut parts = search_parts("Reviewer", Some("Show reviewers"));
        parts.empty = Some(std::rc::Rc::new(|_| div().p_2().child("No matches.")));
        combo.set_parts(parts, cx);
        combo
    });
    Form::new()
        .on_submit(|data, _, _| log(format!("{data:?}")))
        .child(
            div()
                .flex()
                .flex_col()
                .gap_3()
                .child(Combobox::bind(&combo))
                .child(action("Submit reviewer").r#type(gpui_ui_sdk::button::ButtonType::Submit)),
        )
}
