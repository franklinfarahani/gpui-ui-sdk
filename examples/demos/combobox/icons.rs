use super::variant::{parts, row};
use gpui::{App, Context, Div, Entity, Render, Window, div, prelude::*};
use gpui_ui_sdk::{
    combobox::{
        Combobox, ComboboxItemIcon, ComboboxOptions, ComboboxValueIcon, create_combobox_controller,
    },
    lists::ListItem,
};
use std::rc::Rc;

const STATUSES: [(&str, &str); 3] = [("To do", "○"), ("In progress", "◐"), ("Done", "✓")];

fn icon(label: &str) -> Option<Div> {
    let glyph = STATUSES.iter().find(|(name, _)| *name == label)?.1;
    Some(ComboboxItemIcon::bind(Default::default(), |_| {
        div().child(glyph)
    }))
}

struct StatusPicker(Entity<Combobox>);

impl Render for StatusPicker {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let selected = ComboboxValueIcon::bind(self.0.read(cx), |value| {
            icon(value.get::<gpui::SharedString>()?)
        });
        div()
            .flex()
            .items_center()
            .gap_2()
            .children(selected)
            .child(self.0.clone())
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, cx| {
        let controller = create_combobox_controller();
        let items = STATUSES
            .into_iter()
            .map(|(name, _)| ListItem::new(name, name).into())
            .collect::<Vec<_>>()
            .into();
        let mut options = ComboboxOptions::default().items(items);
        options.controller = Some(controller.clone());
        options.label = Some("Status".into());
        let mut setup = parts("Status", controller);
        setup.item = Rc::new(|state| {
            let decoration = icon(&state.label);
            row(&state).children(decoration).child(state.label)
        });

        let combo = cx.new(|cx| {
            let mut combo = Combobox::new(options, cx);
            combo.set_parts(setup, cx);
            combo
        });
        cx.observe(&combo, |_, _, cx| cx.notify()).detach();
        StatusPicker(combo)
    })
}
