use crate::shared::{log, styles};
use gpui::{App, SharedString, Window, prelude::*};
use gpui_ui_sdk::{
    kernel::ItemKey,
    listbox::{Listbox, ListboxItem, ListboxItemIndicator, ListboxOptions, ListboxValue},
    lists::ListItem,
};

#[derive(Clone, Debug)]
struct Plan {
    id: &'static str,
    price: u32,
}

impl ItemKey for Plan {
    fn item_key(&self) -> SharedString {
        self.id.into()
    }
}

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    let colors = styles::colors();
    let plans = [
        (
            "Hobby",
            Plan {
                id: "hobby",
                price: 0,
            },
            false,
        ),
        (
            "Pro",
            Plan {
                id: "pro",
                price: 20,
            },
            false,
        ),
        (
            "Team",
            Plan {
                id: "team",
                price: 50,
            },
            false,
        ),
        (
            "Enterprise",
            Plan {
                id: "enterprise",
                price: 200,
            },
            true,
        ),
    ];
    let mut options = ListboxOptions::default()
        .on_value_change(|value, _| {
            let ListboxValue::Single(value) = value else {
                return;
            };
            let label = value
                .as_ref()
                .and_then(|value| value.get::<Plan>())
                .map_or_else(
                    || "No plan".into(),
                    |plan| format!("{}, ${} a month", plan.id, plan.price),
                );
            log(label);
        })
        .item_to_value(|value| value.get::<Plan>().unwrap().id.into())
        .is_item_equal_to_value(|left, right| {
            left.get::<Plan>().unwrap().id == right.get::<Plan>().unwrap().id
        });
    options.default_value = Some(ListboxValue::Single(Some(plans[1].1.clone().into())));
    options.items = Some(
        plans
            .iter()
            .map(|(label, plan, disabled)| {
                ListItem::new(plan.clone(), *label)
                    .disabled(*disabled)
                    .into()
            })
            .collect::<gpui_ui_sdk::lists::ListData>(),
    );
    Listbox::with_options(options)
        .aria_label("Plan")
        .border_1()
        .border_color(colors.line)
        .rounded_md()
        .p_1()
        .children(plans.into_iter().map(|(label, plan, disabled)| {
            ListboxItem::new(plan)
                .disabled(disabled)
                .flex()
                .justify_between()
                .px_3()
                .py_2()
                .with_state(move |item, state| {
                    item.when(state.highlighted, |item| item.bg(colors.surface_2))
                        .when(state.disabled, |item| item.text_color(colors.muted))
                })
                .child(label)
                .child(ListboxItemIndicator::new(false).child("✓"))
        }))
}
