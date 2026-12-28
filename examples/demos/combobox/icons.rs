use super::variant::row;
use crate::shared::styles::{self, Icon};
use gpui::{App, Context, Div, Entity, Render, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    button::Button,
    combobox::{
        Combobox, ComboboxItemIcon, ComboboxItemIconProps, ComboboxItemIndicator, ComboboxOptions,
        ComboboxParts, ComboboxValueIcon, create_combobox_controller,
    },
    lists::ListItem,
};
use std::rc::Rc;

const STATUSES: [(&str, &str, &str); 4] = [
    (
        "backlog",
        "Backlog",
        "M22 12a10 10 0 1 1-20 0a10 10 0 1 1 20 0",
    ),
    ("in-progress", "In progress", "M4 12h16m-7-7 7 7-7 7"),
    (
        "done",
        "Done",
        "M22 12a10 10 0 1 1-20 0a10 10 0 1 1 20 0M8 12l3 3 5-6",
    ),
    (
        "canceled",
        "Canceled",
        "M22 12a10 10 0 1 1-20 0a10 10 0 1 1 20 0M9 9l6 6m0-6-6 6",
    ),
];

fn icon(key: &str) -> Option<Div> {
    let (_, _, path) = STATUSES.into_iter().find(|(value, _, _)| *value == key)?;
    let props = ComboboxItemIconProps {
        mirror: key == "in-progress",
    };
    Some(ComboboxItemIcon::bind(props, |_| {
        div()
            .flex_none()
            .text_color(styles::colors().muted)
            .child(Icon(path, 16.))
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
            .flex_col()
            .gap_2()
            .w(px(248.))
            .max_w_full()
            .child("Status")
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .rounded_md()
                    .border_1()
                    .border_color(styles::colors().input_edge)
                    .px_2()
                    .children(selected)
                    .child(div().flex_1().min_w_0().child(self.0.clone())),
            )
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, cx| {
        let controller = create_combobox_controller();
        let items = STATUSES
            .into_iter()
            .map(|(key, label, _)| ListItem::new(key, label).into())
            .collect::<Vec<_>>()
            .into();
        let mut options = ComboboxOptions::default().items(items);
        options.controller = Some(controller.clone());
        options.label = Some("Status".into());
        options.placeholder = Some("Select a status".into());
        let setup = ComboboxParts {
            input: Rc::new(move |input| {
                let controller = controller.clone();
                div()
                    .flex()
                    .items_center()
                    .child(
                        input
                            .flex_1()
                            .min_w(px(60.))
                            .py_2()
                            .focus_visible(styles::search_focus),
                    )
                    .child(
                        Button::new()
                            .aria_label("Show statuses")
                            .p_1()
                            .child(styles::chevron_down_icon())
                            .on_click(move |_, window, cx| {
                                controller.focus(window, cx);
                                controller.toggle(Default::default(), window, cx);
                            }),
                    )
            }),
            content: Rc::new(|| {
                div()
                    .p_1()
                    .rounded_md()
                    .border_1()
                    .border_color(styles::colors().input_edge)
                    .bg(styles::colors().paper)
            }),
            item_text: Some(Rc::new(|state, text| {
                let decoration = STATUSES
                    .iter()
                    .find(|(_, label, _)| *label == state.label.as_ref())
                    .and_then(|(key, _, _)| icon(key));
                let check = ComboboxItemIndicator::bind(state.selected, Default::default(), |_| {
                    div().child(styles::check_icon())
                });
                row(&state)
                    .children(decoration)
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .children(text.segments.into_iter().map(|(label, matched)| {
                                div()
                                    .when(matched, |segment| {
                                        segment.font_weight(gpui::FontWeight::SEMIBOLD)
                                    })
                                    .child(label)
                            })),
                    )
                    .children(check)
            })),
            empty: Some(Rc::new(|_| div().p_2().child("No statuses found."))),
            ..Default::default()
        };

        let combo = cx.new(|cx| {
            let mut combo = Combobox::new(options, cx);
            combo.set_parts(setup, cx);
            combo
        });
        cx.observe(&combo, |_, _, cx| cx.notify()).detach();
        StatusPicker(combo)
    })
}
