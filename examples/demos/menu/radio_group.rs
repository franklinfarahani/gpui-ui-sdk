use crate::shared::log;
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::menu::{
    MenuOptions, MenuRadioGroup, MenuRadioGroupProps, MenuRadioItemProps, MenuSeparator,
};
use std::rc::Rc;

fn entries<'a>(options: &'a [&'a str]) -> impl Iterator<Item = MenuRadioItemProps> + 'a {
    options.iter().map(|option| MenuRadioItemProps {
        value: option.to_lowercase().into(),
        label: (*option).to_owned().into(),
        disabled: false,
        close_on_select: false,
    })
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| {
        super::menu(
            "Panel",
            MenuOptions {
                items: vec![
                    MenuRadioGroup::entry(
                        "position",
                        Some("Position".into()),
                        MenuRadioGroupProps {
                            value: None,
                            default_value: Some("bottom".into()),
                            on_value_change: Some(Rc::new(|value, _| {
                                log(format!("Panel at the {value}"))
                            })),
                        },
                        entries(&["Top", "Bottom", "Right"]),
                    ),
                    MenuSeparator::entry(),
                    MenuRadioGroup::entry(
                        "density",
                        Some("Density".into()),
                        MenuRadioGroupProps {
                            value: None,
                            default_value: Some("comfortable".into()),
                            on_value_change: Some(Rc::new(|value, _| {
                                log(format!("{value} density"))
                            })),
                        },
                        entries(&["Compact", "Comfortable"]),
                    ),
                ],
                ..Default::default()
            },
            window,
            cx,
        )
    })
}
