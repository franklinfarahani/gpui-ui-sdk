//! Typecheck the public calls in Core's change-options and date-picker-reasons
//! fixtures. Never invoke detached controllers to simulate an interaction.

use gpui_ui_sdk::kernel::{ChangeOptions, InputEvent};

type WriterChecks = fn(InputEvent, &mut gpui::Window, &mut gpui::App);

fn options<R, E>(reason: R, event: E) -> ChangeOptions<R, E> {
    ChangeOptions {
        reason: Some(reason),
        event: Some(event),
    }
}

const _: WriterChecks = |event, window, cx| {
    use gpui_ui_sdk::{calendar::*, date_picker::*};
    let calendar = create_calendar_controller();
    let _: bool = calendar.set_month(
        "2026-10".into(),
        options(CalendarMonthChangeReason::Imperative, event.clone()),
        cx,
    );
    let _: bool = calendar.previous(
        options(CalendarMonthChangeReason::PreviousPress, event.clone()),
        cx,
    );
    let picker = create_date_picker_controller();
    let _: bool = picker.set_value(
        DatePickerValue::Single("2026-10-16".into()),
        options(DatePickerValueChangeReason::Imperative, event.clone()),
        window,
        cx,
    );
    let _: bool = picker.previous(
        options(DatePickerMonthChangeReason::InputCommit, event.clone()),
        window,
        cx,
    );
    let _: bool = picker.next(
        options(DatePickerMonthChangeReason::PresetPress, event.clone()),
        window,
        cx,
    );
    let _: bool = picker.set_month(
        "2026-10".into(),
        options(DatePickerMonthChangeReason::InputCommit, event),
        window,
        cx,
    );
};

const _: WriterChecks = |event, window, cx| {
    use gpui_ui_sdk::{
        accordion::{
            AccordionChangeOptions, AccordionValueChangeReason, create_accordion_controller,
        },
        autocomplete::{
            AutocompleteChangeOptions, AutocompleteOpenChangeReason, AutocompleteValueChangeReason,
            create_autocomplete_controller,
        },
        carousel::{CarouselPageChangeReason, CarouselPageOptions, create_carousel_controller},
        checkbox::{
            CheckboxGroupChangeOptions, CheckboxGroupValueChangeReason, create_checkbox_controller,
            create_checkbox_group_controller,
        },
        collapsible::{
            CollapsibleChangeOptions, CollapsibleOpenChangeReason, create_collapsible_controller,
        },
        combobox::{
            ComboboxChangeOptions, ComboboxOpenChangeReason, ComboboxQueryChangeReason,
            ComboboxValueChangeReason, create_combobox_controller,
        },
        command::{CommandChangeOptions, CommandPagesChangeReason, create_command_controller},
        forms::{CheckboxChangeOptions, CheckboxCheckedChangeReason},
        select::{
            SelectChangeOptions, SelectOpenChangeReason, SelectValueChangeReason, Single,
            create_select_controller,
        },
    };

    let select = create_select_controller::<String, Single>();
    let _: bool = select.set_value(
        Some("b".to_owned()),
        SelectChangeOptions {
            reason: Some(SelectValueChangeReason::Imperative),
            event: Some(event.clone()),
        },
        window,
        cx,
    );
    let _: bool = select.set_open(
        true,
        SelectChangeOptions {
            reason: Some(SelectOpenChangeReason::Imperative),
            event: Some(event.clone()),
        },
        window,
        cx,
    );
    let _: bool = create_accordion_controller().set_value(
        vec!["a".into()],
        AccordionChangeOptions {
            reason: Some(AccordionValueChangeReason::Imperative),
            event: Some(event.clone()),
        },
        cx,
    );
    let _: bool = create_autocomplete_controller().set_value(
        "a",
        AutocompleteChangeOptions {
            reason: Some(AutocompleteValueChangeReason::Imperative),
            event: Some(event.clone()),
        },
        window,
        cx,
    );
    let _: bool = create_carousel_controller().set_page(
        1,
        CarouselPageOptions {
            reason: Some(CarouselPageChangeReason::Imperative),
            event: Some(event.clone()),
        },
        cx,
    );
    let _: bool = create_checkbox_controller().set_checked(
        true,
        CheckboxChangeOptions {
            reason: Some(CheckboxCheckedChangeReason::Imperative),
            event: Some(event.clone()),
        },
        window,
        cx,
    );
    let _: bool = create_checkbox_group_controller().set_value(
        ["a"],
        CheckboxGroupChangeOptions {
            reason: Some(CheckboxGroupValueChangeReason::Imperative),
            event: Some(event.clone()),
        },
        window,
        cx,
    );
    let _: bool = create_collapsible_controller().set_open(
        true,
        CollapsibleChangeOptions {
            reason: Some(CollapsibleOpenChangeReason::Imperative),
            event: Some(event.clone()),
        },
        cx,
    );
    let _: bool = create_combobox_controller().set_query(
        "a",
        ComboboxChangeOptions {
            reason: Some(ComboboxQueryChangeReason::Imperative),
            event: Some(event.clone()),
        },
        window,
        cx,
    );
    let _: bool = create_combobox_controller().clear(
        ComboboxChangeOptions {
            reason: Some(ComboboxValueChangeReason::ClearPress),
            event: Some(event.clone()),
        },
        window,
        cx,
    );
    let _: bool = create_combobox_controller().close(
        ComboboxChangeOptions {
            reason: Some(ComboboxOpenChangeReason::EscapeKey),
            event: Some(event.clone()),
        },
        window,
        cx,
    );
    let _: bool = create_autocomplete_controller().toggle(
        AutocompleteChangeOptions {
            reason: Some(AutocompleteOpenChangeReason::TriggerFocus),
            event: Some(event.clone()),
        },
        window,
        cx,
    );
    drop(create_combobox_controller().open(
        gpui_ui_sdk::lists::ListOpenOptions {
            reason: Some(ComboboxOpenChangeReason::TriggerPress),
            event: Some(event.clone()),
            signal: None,
        },
        window,
        cx,
    ));
    drop(create_autocomplete_controller().open(
        gpui_ui_sdk::lists::ListOpenOptions {
            reason: Some(AutocompleteOpenChangeReason::TriggerFocus),
            event: Some(event.clone()),
            signal: None,
        },
        window,
        cx,
    ));
    let _: bool = create_command_controller().push(
        "a",
        CommandChangeOptions {
            reason: Some(CommandPagesChangeReason::Imperative),
            event: Some(event),
        },
        cx,
    );
};

const _: WriterChecks = |event, window, cx| {
    use gpui_ui_sdk::{
        drawer::{DrawerSnapPointChangeReason, create_drawer_controller},
        file_input::{FileInputValueChangeReason, create_file_input_controller},
        forms::InputValueChangeReason,
        input::create_input_controller,
        listbox::{ListboxValue, ListboxValueChangeReason, create_listbox_controller},
        menu::MenuOpenChangeReason,
        menubar::create_menubar_controller,
        navigation_menu::{NavigationMenuValueChangeReason, create_navigation_menu_controller},
        number_input::{
            NumberInputEvent, NumberInputValueChangeReason, create_number_input_controller,
        },
        otp_input::{OTPInputValueChangeReason, create_otp_input_controller},
        pagination::{PaginationPageChangeReason, create_pagination_controller},
        password_input::{PasswordInputVisibleChangeReason, create_password_input_controller},
    };

    let _: bool = create_drawer_controller::<(), ()>().set_snap_point(
        1.0,
        Some(options(
            DrawerSnapPointChangeReason::Imperative,
            event.clone(),
        )),
        window,
        cx,
    );
    let _: bool = create_file_input_controller().clear(
        options(FileInputValueChangeReason::Imperative, event.clone()),
        cx,
    );
    let _: bool = create_input_controller().set_value(
        "a",
        options(InputValueChangeReason::Imperative, event.clone()),
        window,
        cx,
    );
    let _: bool = create_listbox_controller().set_value(
        ListboxValue::Single(Some("a".into())),
        options(ListboxValueChangeReason::Imperative, event.clone()),
        cx,
    );
    let _: bool = create_menubar_controller()
        .close(options(MenuOpenChangeReason::Imperative, event.clone()), cx);
    let _: bool = create_navigation_menu_controller().set_value(
        Some("a".into()),
        options(NavigationMenuValueChangeReason::Imperative, event.clone()),
        window,
        cx,
    );
    let _: bool = create_number_input_controller().set_value(
        Some(1.0),
        options(
            NumberInputValueChangeReason::Imperative,
            NumberInputEvent::Input(event.clone()),
        ),
        cx,
    );
    let _: bool = create_otp_input_controller().set_value(
        "1",
        options(OTPInputValueChangeReason::Imperative, event.clone()),
        cx,
    );
    let _: bool = create_pagination_controller().set_page(
        1,
        options(PaginationPageChangeReason::Imperative, event.clone()),
        cx,
    );
    let _: bool = create_password_input_controller().set_visible(
        true,
        options(PasswordInputVisibleChangeReason::Imperative, event),
        window,
        cx,
    );
};

const _: WriterChecks = |event, window, cx| {
    use gpui_ui_sdk::{
        popover::{PopoverOpenChangeReason, create_popover_controller},
        popups::PopupChangeOptions,
        radio::{RadioGroupValueChangeReason, create_radio_group_controller},
        resizable::{ResizableLayoutChangeReason, create_resizable_controller},
        slider::{SliderValueChangeReason, create_slider_controller},
        switch::{SwitchCheckedChangeReason, create_switch_controller},
        tabs::{TabsValueChangeReason, create_tabs_controller},
        toggle::{
            ToggleGroupValueChangeReason, TogglePressedChangeReason, create_toggle_controller,
            create_toggle_group_controller,
        },
        token_input::{
            TokenInputChangeOptions, TokenInputValueChangeReason, create_token_input_controller,
        },
        tree::{TreeExpandedChangeReason, create_tree_controller},
        trigger_menu::{
            TriggerMenuChangeOptions, TriggerMenuOpenChangeReason, create_trigger_menu_controller,
        },
    };

    let _: bool = create_popover_controller::<(), String>().close(
        PopupChangeOptions {
            reason: Some(PopoverOpenChangeReason::Imperative),
            event: Some(event.clone()),
        },
        None,
        window,
        cx,
    );
    let _: bool = create_radio_group_controller().set_value(
        Some("a".into()),
        options(RadioGroupValueChangeReason::Imperative, event.clone()),
        cx,
    );
    let _: bool = create_resizable_controller().set_layout(
        vec![50.0, 50.0],
        options(ResizableLayoutChangeReason::Imperative, event.clone()),
        cx,
    );
    let _: bool = create_slider_controller().set_value(
        1.0,
        options(SliderValueChangeReason::Imperative, event.clone()),
        cx,
    );
    let _: bool = create_switch_controller().set_checked(
        true,
        options(SwitchCheckedChangeReason::Imperative, event.clone()),
        window,
        cx,
    );
    let _: bool = create_tabs_controller().set_value(
        Some("a".into()),
        options(TabsValueChangeReason::Imperative, event.clone()),
        window,
        cx,
    );
    let _: bool = create_toggle_controller().set_pressed(
        true,
        options(TogglePressedChangeReason::Imperative, event.clone()),
        window,
        cx,
    );
    let _: bool = create_toggle_group_controller().set_value(
        vec!["a".into()],
        options(ToggleGroupValueChangeReason::Imperative, event.clone()),
        window,
        cx,
    );
    let _: bool = create_token_input_controller().clear(
        TokenInputChangeOptions {
            reason: Some(TokenInputValueChangeReason::Imperative),
            event: Some(event.clone()),
        },
        cx,
    );
    let _: bool = create_tree_controller().expand(
        "a".into(),
        options(TreeExpandedChangeReason::Imperative, event.clone()),
        window,
        cx,
    );
    let _: bool = create_trigger_menu_controller().close(
        TriggerMenuChangeOptions {
            reason: Some(TriggerMenuOpenChangeReason::Imperative),
            event: Some(event),
        },
        cx,
    );
};
