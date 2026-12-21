use super::variant::{countries, parts};
use gpui::{App, IntoElement, Window, prelude::*};
use gpui_ui_sdk::{
    combobox::{Combobox, ComboboxOptions, create_combobox_controller},
    lists::{ListEntry, ListItem},
};
use std::rc::Rc;

pub(crate) fn example(_: &mut Window, cx: &mut App) -> impl IntoElement {
    let controller = create_combobox_controller();
    let mut options = ComboboxOptions::default().items(countries());
    options.controller = Some(controller.clone());
    options.label = Some("Country".into());
    options.empty_items = Some(Rc::from([ListEntry::Group {
        label: "Recent".into(),
        items: vec![
            ListItem::new("ca", "Canada"),
            ListItem::new("de", "Germany"),
        ],
    }]));
    cx.new(|cx| {
        let mut combo = Combobox::new(options, cx);
        combo.set_parts(parts("Country", controller), cx);
        combo
    })
}
