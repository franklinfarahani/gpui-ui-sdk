//! Shared icon slots from `foundation/lists/item-icon.ts`.

use super::{ItemIconProps, ItemIconState};
use crate::kernel::{
    Attrs, PartContext, Primitive, PropKind, PropSchema, PropSpec, SlotDefinition,
};

pub(crate) fn item<P: Primitive>(
    name: &'static str,
) -> SlotDefinition<P, ItemIconProps, ItemIconState> {
    decorative(SlotDefinition::new(
        name,
        |_, part: &PartContext<P, ItemIconProps>| ItemIconState {
            mirror: part.props.mirror,
        },
    ))
    .props(schema())
}

pub(crate) fn schema() -> PropSchema {
    PropSchema::default()
        .with("mirror", PropKind::Boolean)
        .with("id", PropKind::Id)
        .with(
            "item",
            PropSpec::From {
                kind: PropKind::String,
                from: "item.value",
                required: false,
            },
        )
}

// GPUI needs a role to apply the hidden flag to the entire authored subtree.
pub(crate) fn decorative<P: Primitive, Props: 'static, State>(
    slot: SlotDefinition<P, Props, State>,
) -> SlotDefinition<P, Props, State> {
    slot.role(gpui::Role::Group).attrs(|_, _| Attrs {
        hidden: true,
        ..Default::default()
    })
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "lists")))]
thread_local! {
    pub(super) static HIDDEN_ICONS: std::cell::RefCell<std::collections::BTreeSet<&'static str>> =
        const { std::cell::RefCell::new(std::collections::BTreeSet::new()) };
}

/// Callback adapters supply their own artwork, without kernel `PartProps`.
pub(crate) fn graphic(slot: &'static str, artwork: gpui::Div) -> impl gpui::IntoElement {
    Graphic { slot, artwork }
}

#[derive(gpui::IntoElement)]
struct Graphic {
    slot: &'static str,
    artwork: gpui::Div,
}

impl gpui::RenderOnce for Graphic {
    fn render(self, window: &mut gpui::Window, cx: &mut gpui::App) -> impl gpui::IntoElement {
        use gpui::prelude::*;
        use std::{cell::Cell, rc::Rc};
        let slot = self.slot;
        // Anonymous decorations in a row need distinct IDs. Number them within
        // their parent on each draw so state under the same artwork survives.
        let index = window.with_global_id(slot.into(), |id, window| {
            window.with_element_state(id, |next: Option<Rc<Cell<usize>>>, _| {
                let next = next.unwrap_or_default();
                let index = next.replace(next.get() + 1);
                if index == 0 {
                    let reset = next.clone();
                    cx.defer(move |_| reset.set(0));
                }
                (index, next)
            })
        });
        self.artwork
            .id((slot, index))
            .role(gpui::Role::Group)
            .a11y_synthetic_children(move |tree| {
                let group = tree.parent_node();
                group.set_hidden();
                #[cfg(all(test, any(not(sdk_focus), sdk_focus = "lists")))]
                if group.is_hidden() {
                    HIDDEN_ICONS.with_borrow_mut(|slots| {
                        slots.insert(slot);
                    });
                }
            })
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "lists")))]
#[test]
fn icon_slots_describe_direction_ids_and_the_optional_enclosing_item() {
    use crate::kernel::{define_primitive, schema_of};

    fn check<P: Primitive>(slot: &str) {
        let factory = define_primitive::<P>();
        let icon = &schema_of(&factory).slots[slot];
        assert!(
            matches!(icon.id, Some(PropSpec::Kind(PropKind::Id))),
            "{slot}"
        );
        assert!(matches!(
            icon.fields["mirror"],
            PropSpec::Kind(PropKind::Boolean)
        ));
        assert!(matches!(
            icon.fields["item"],
            PropSpec::From {
                kind: PropKind::String,
                from: "item.value",
                required: false
            }
        ));
    }

    check::<crate::select::SelectApi>("item-icon");
    check::<crate::listbox::ListboxApi>("item-icon");
    check::<crate::tabs::TabsApi>("tab-icon");
    check::<crate::toggle::ToggleApi>("icon");
    check::<crate::navigation_menu::NavigationMenuApi>("link-icon");
}
