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
