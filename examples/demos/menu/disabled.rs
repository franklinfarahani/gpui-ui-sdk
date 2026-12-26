use super::{item, menu};
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::menu::{
    MenuCheckboxItem, MenuCheckboxItemProps, MenuItem, MenuOptions, MenuRadioGroup,
    MenuRadioGroupProps, MenuRadioItemProps, MenuSeparator, MenuSubTriggerProps, MenuTrigger,
    MenuTriggerProps,
};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let mut undo = item("undo", "Undo", Some("mod+z"));
    undo.disabled = true;
    let document = window.use_state(cx, |window, cx| {
        menu(
            "Document",
            MenuOptions {
                items: vec![
                    undo.into(),
                    item("redo", "Redo", Some("mod+shift+z")).into(),
                    MenuSeparator::entry(),
                    MenuCheckboxItem::entry(MenuCheckboxItemProps {
                        value: "autosave".into(),
                        label: "Autosave".into(),
                        checked: None,
                        default_checked: true,
                        disabled: true,
                        close_on_select: false,
                        on_checked_change: None,
                    }),
                    MenuSeparator::entry(),
                    MenuRadioGroup::entry(
                        "export",
                        Some("Export as".into()),
                        MenuRadioGroupProps {
                            value: None,
                            default_value: Some("pdf".into()),
                            on_value_change: None,
                        },
                        [
                            ("pdf", "PDF", false),
                            ("docx", "Word", true),
                            ("markdown", "Markdown", false),
                        ]
                        .map(|(value, label, disabled)| {
                            MenuRadioItemProps {
                                value: value.into(),
                                label: label.into(),
                                disabled,
                                close_on_select: false,
                            }
                        }),
                    ),
                    MenuSeparator::entry(),
                    MenuItem::sub_trigger(
                        "move",
                        "Move to",
                        vec![item("archive", "Archive", None).into()],
                        MenuSubTriggerProps { disabled: true },
                    )
                    .into(),
                ],
                ..Default::default()
            },
            window,
            cx,
        )
    });
    let locked = window.use_state(cx, |window, cx| {
        let colors = crate::shared::styles::colors();
        menu(
            "Locked",
            MenuOptions {
                items: vec![item("unlock", "Unlock", None).into()],
                ..Default::default()
            },
            window,
            cx,
        )
        .trigger(
            MenuTrigger::new(
                MenuTriggerProps {
                    disabled: true,
                    ..Default::default()
                },
                move |state| {
                    div()
                        .px_3()
                        .py_2()
                        .border_1()
                        .border_color(colors.line)
                        .rounded_md()
                        .opacity(0.45)
                        .child(state.label)
                },
            ),
            window,
            cx,
        )
    });
    div().flex().gap_2().child(document).child(locked)
}
