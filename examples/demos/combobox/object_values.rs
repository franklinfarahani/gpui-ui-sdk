use super::variant::{action, parts};
use crate::shared::log;
use gpui::{App, IntoElement, Styled as _, Window, div, prelude::*};
use gpui_ui_sdk::{
    combobox::{Combobox, ComboboxOptions, ComboboxSelection, create_combobox_controller},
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
    let controller = create_combobox_controller();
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
    options.controller = Some(controller.clone());
    let combo = window.use_state(cx, |_, cx| {
        let mut combo = Combobox::new(options, cx);
        combo.set_parts(parts("Reviewer", controller), cx);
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
