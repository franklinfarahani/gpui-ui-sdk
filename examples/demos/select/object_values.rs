use crate::shared::{
    log,
    styles::{self, check_icon, hint, stack, trigger_icon},
};
use gpui::{App, SharedString, Window, prelude::*, px};
use gpui_ui_sdk::{
    field::{Field, FieldLabel},
    select::*,
};

#[derive(Clone)]
struct Member {
    id: u32,
    name: &'static str,
    email: &'static str,
}

impl gpui_ui_sdk::kernel::ItemKey for Member {
    fn item_key(&self) -> SharedString {
        self.id.to_string().into()
    }
}

const MEMBERS: [Member; 4] = [
    Member {
        id: 1,
        name: "Hollis Grant",
        email: "hollis@example.com",
    },
    Member {
        id: 2,
        name: "Inès Moreau",
        email: "ines@example.com",
    },
    Member {
        id: 3,
        name: "Kofi Mensah",
        email: "kofi@example.com",
    },
    Member {
        id: 4,
        name: "Wren Takahashi",
        email: "wren@example.com",
    },
];

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    Field::new()
        .map(styles::field)
        .child(FieldLabel::new().map(styles::field_label).child("Assignee"))
        .child(
            Select::of::<Member>()
                .item_to_value(|member| member.id.to_string().into())
                .item_to_label(|member| member.name.into())
                .is_item_equal_to_value(|item, value| item.id == value.id)
                .default_value(MEMBERS[1].clone())
                .name("assignee")
                .on_value_change(|member, _, _, _| {
                    let id = member.as_ref().map(|member| member.id.to_string());
                    log(format!("Submits assignee={}", id.unwrap_or_default()))
                })
                .placeholder("Unassigned")
                .child(
                    SelectTrigger::new()
                        .map(styles::trigger)
                        .child(SelectValue::new().map(styles::value))
                        .child(trigger_icon()),
                )
                .child(
                    SelectContent::new()
                        .map(styles::content)
                        .children(MEMBERS.map(|member| {
                            let (name, email) = (member.name, member.email);
                            SelectItem::new(member)
                                .map(styles::item)
                                .child(stack().gap(px(0.)).child(name).child(hint().child(email)))
                                .child(
                                    SelectItemIndicator::new()
                                        .map(styles::item_indicator)
                                        .child(check_icon()),
                                )
                        })),
                ),
        )
}
