use gpui::prelude::*;

mod command_search_panel;
pub(crate) mod kernel_recipes;
pub(crate) mod preference_panels;
mod rating_recipes;
mod typeahead_data;
pub(crate) mod typeahead_panel;

demos!(
    month_grid,
    bold_shortcut,
    copy_button,
    search_field,
    autosize,
    first_empty_field,
    mute_button_controlled,
    confirm_button,
    confirm_button_details,
    notice,
    disclosure,
    volume,
    seats,
    filter_list,
    timer_controller,
    notes_history,
    input_source,
    icon_picker,
    rating_state,
    rating_star,
    rating_stars,
    rating_focus,
    rating,
    rating_keys,
    tree_checkboxes,
    check_direction,
    check_server,
    check_tabs,
    city_picker,
    command_list,
    command_highlights,
    command_search,
    fruit_picker,
    language_tag,
    message_history,
    mute_button,
    page_stepper,
    price_list,
    rating_agent,
    read_parts,
    search_as_you_type,
    test_confirm_button,
    test_inputs
);
