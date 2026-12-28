use super::{
    multi,
    variant::{framework_label, frameworks, trigger_icon},
};
use crate::shared::styles;
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::combobox::ComboboxSelection;
use std::rc::Rc;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    multi::field("Frameworks", window, cx, |options, parts, _, _| {
        options.items = frameworks();
        options.item_to_label = Some(Rc::new(framework_label));
        options.placeholder = Some("Add a framework…".into());
        options.default_value = Some(ComboboxSelection::Multiple(vec![
            "next".into(),
            "astro".into(),
        ]));
        parts.trigger_label = Some("Show frameworks".into());
        parts.trigger = Some(Rc::new(|_, button| {
            trigger_icon(button, styles::chevron_down_icon())
        }));
        parts.empty = Some(Rc::new(|_| div().p_2().child("No frameworks found.")));
    })
}
