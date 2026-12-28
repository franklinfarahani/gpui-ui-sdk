// Adapted from UI SDK's custom-value example (Apache-2.0).
use super::variant::search_parts;
use crate::shared::log;
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::{
    combobox::{Combobox, ComboboxOptions, ComboboxParts, ComboboxSelection},
    lists::ListItem,
};
use std::{cell::RefCell, rc::Rc};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window
        .use_state(cx, |window, cx| {
            let pending = Rc::new(RefCell::new(None));
            let mut options = ComboboxOptions::default().on_value_change({
                let pending = pending.clone();
                move |selection, details| {
                    let title = match selection {
                        ComboboxSelection::Single(Some(value)) => value.get::<gpui::SharedString>(),
                        _ => None,
                    };
                    let label =
                        title.map_or_else(|| "No title".to_owned(), |title| format!("“{title}”"));
                    log(format!("{label} ({})", details.reason.as_str()));
                    pending.replace(Some(selection.clone()));
                }
            });
            options.label = Some("Job title".into());
            options.placeholder = Some("Type any title…".into());
            options.value = Some(ComboboxSelection::Single(None));
            options.items = [
                "Designer",
                "Engineer",
                "Engineering manager",
                "Product manager",
                "Researcher",
            ]
            .into_iter()
            .map(|title| ListItem::new(title, title).into())
            .collect();
            options.allow_custom_value = true;

            let combo = cx.new(|cx| {
                let mut combo = Combobox::new(options, cx);
                combo.set_parts(
                    ComboboxParts {
                        empty: Some(Rc::new(|state| {
                            div()
                                .p_2()
                                .child(format!("Press Enter to use “{}”.", state.query))
                        })),
                        ..search_parts("Job title", None)
                    },
                    cx,
                );
                combo
            });
            window
                .observe(&combo, cx, move |combo, window, cx| {
                    if let Some(value) = pending.take() {
                        combo.update(cx, |combo, cx| {
                            combo.sync(Some(value), None, None, window, cx)
                        });
                    }
                })
                .detach();
            combo
        })
        .read(cx)
        .clone()
}
