//! Renderer entry from `packages/core/src/renderer.ts`.
//!
//! Adapters can read a slot with `renderer::part_state(&part)`. These are the
//! native implementations from their defining modules. DOM writes and
//! TypeScript-only generic carriers have no separate GPUI renderer symbol.

#[doc(no_inline)]
pub use crate::autocomplete::AutocompleteItemMeta;
#[doc(no_inline)]
pub use crate::combobox::{
    COMBOBOX_ARROW, COMBOBOX_CHIPS, COMBOBOX_CLEAR, COMBOBOX_CREATE, COMBOBOX_EMPTY,
    COMBOBOX_ITEM_ICONS, COMBOBOX_ITEM_INDICATOR, COMBOBOX_ITEM_TEXT, COMBOBOX_SELECT_ALL,
    COMBOBOX_STATUS, COMBOBOX_TRIGGER, COMBOBOX_VALUE,
};
#[doc(no_inline)]
pub use crate::command::page_items;
#[doc(no_inline)]
pub use crate::field::{
    FIELD_OUTSIDE_STATE, FieldOutsideSlot, check_field_outside, field_outside_attrs,
    field_outside_error_shown,
};
#[doc(no_inline)]
pub use crate::file_input::file_key;
#[doc(no_inline)]
pub use crate::focus::RovingScope;
#[doc(no_inline)]
pub use crate::forms::{field_control_id, validity_changed};
#[doc(no_inline)]
pub use crate::gauge::GaugeOptions;
#[doc(no_inline)]
pub use crate::kernel::{
    BaseSlotProps, CANCELED_ACTION, Feature, Listener, PrimitiveGeneric, PrimitiveSchema,
    WithFeatures, WithGeneric, attrs, bind, commit, conditional, connect, create_list_snapshots,
    followed, handlers, in_document_order, is_button_type, is_promise, item_key, keep, on,
    part_state, present, press, r#ref, release, render_version, same_slot_state, same_value,
    schema_of, selected_keys, subscribe, takes_button_type, touched, unwatched, warn, writes,
};
#[doc(no_inline)]
pub use crate::lists::{
    ItemIconProps, ItemIconState, ListEmptyState, ListItemTextState, ListSelectAllState,
    ListStatusState, flatten_data, select_all_key,
};
#[doc(no_inline)]
pub use crate::menu::{MENU_ARROW, MENU_CHECKABLE, MENU_CONTEXT_TRIGGER, MENU_ITEM_ICONS};
#[doc(no_inline)]
pub use crate::navigation_menu::NavigationMenuInternalOptions;
#[doc(no_inline)]
pub use crate::number::parse_range;
#[doc(no_inline)]
pub use crate::platform::{initial_apple, is_apple};
#[doc(no_inline)]
pub use crate::select::{
    SELECT_ARROW, SELECT_CLEAR, SELECT_EMPTY, SELECT_ITEM_ICONS, SELECT_ITEM_INDICATOR,
    SELECT_ITEM_TEXT, SELECT_SEARCH, SELECT_SELECT_ALL, SELECT_STATUS,
};
#[doc(no_inline)]
pub use crate::tabs::{TABS_INDICATOR, TABS_ITEM_ICONS};
#[doc(no_inline)]
pub use crate::toast::{TOAST_PROGRESS, ToastRegionInternalOptions, Toaster, toaster_internals};
#[doc(no_inline)]
pub use crate::token_input::render_static_html;
#[doc(no_inline)]
pub use crate::tooltip::{TOOLTIP_ARROW, TOOLTIP_SHORTCUT};

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "renderer")))]
mod tests;
