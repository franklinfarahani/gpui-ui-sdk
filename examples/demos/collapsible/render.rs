use super::{Collapsible, CollapsiblePanel, CollapsibleTrigger};
use gpui::{App, Role, Window, div, prelude::*};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    Collapsible::new()
        .child(
            CollapsibleTrigger::new()
                .aria_label("Track parcel")
                .with_state(|trigger, state| {
                    trigger
                        .p_2()
                        .flex()
                        .flex_col()
                        .child("Track parcel")
                        .child(if state.open {
                            "3 updates"
                        } else {
                            "Arrives Thursday"
                        })
                }),
        )
        .child(CollapsiblePanel::new().render(|props, _, _, _| {
            props
                .apply(
                    div().p_2().children(
                        [
                            ("Out for delivery", "07:40"),
                            ("Arrived at the local depot", "05:12"),
                            ("Left the sorting center", "Wed 21:03"),
                        ]
                        .map(|(label, time)| {
                            div()
                                .id(label)
                                .role(Role::ListItem)
                                .flex()
                                .gap_2()
                                .child(label)
                                .child(time)
                        }),
                    ),
                )
                .role(Role::List)
        }))
}
