use super::variant::{SearchPopup, row, trigger_icon};
use crate::shared::styles::{self, Icon};
use gpui::{App, Div, RenderOnce, WeakEntity, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    combobox::{
        Combobox, ComboboxItemIcon, ComboboxItemIconProps, ComboboxItemIndicator,
        ComboboxItemIndicatorProps, ComboboxOptions, ComboboxParts, ComboboxValueIcon,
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

fn icon(key: &str, highlighted: bool) -> Option<Div> {
    let (_, _, path) = STATUSES.into_iter().find(|(value, _, _)| *value == key)?;
    let props = ComboboxItemIconProps {
        mirror: key == "in-progress",
    };
    Some(ComboboxItemIcon::bind(props, |_| {
        div()
            .flex_none()
            .when(!highlighted, |icon| icon.text_color(styles::colors().muted))
            .child(Icon(path, 16.))
    }))
}

#[derive(IntoElement)]
struct SelectedStatusIcon(WeakEntity<Combobox>);

impl RenderOnce for SelectedStatusIcon {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let selected = self.0.upgrade().and_then(|combo| {
            ComboboxValueIcon::bind(combo.read(cx), |value| {
                icon(value.get::<gpui::SharedString>()?, false)
            })
        });
        div()
            .flex_none()
            .when_some(selected, |wrapper, selected| wrapper.mr_2().child(selected))
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, cx| {
        let popup = SearchPopup::default();
        let anchor = popup.clone();
        let owner = cx.weak_entity();
        let items = STATUSES
            .into_iter()
            .map(|(key, label, _)| ListItem::new(key, label).into())
            .collect::<Vec<_>>()
            .into();
        let mut options = ComboboxOptions::default().items(items);
        options.label = Some("Status".into());
        options.placeholder = Some("Select a status".into());
        let setup = ComboboxParts {
            input: Rc::new(move |input| {
                let anchor = anchor.clone();
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .w(px(320.))
                    .max_w_full()
                    .on_children_prepainted(move |children, window, _| {
                        if let Some(field) = children.last() {
                            anchor.measure(field, window);
                        }
                    })
                    .child("Status")
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .rounded_md()
                            .border_1()
                            .border_color(styles::colors().input_edge)
                            .bg(styles::colors().surface_1)
                            .pl_3()
                            .child(SelectedStatusIcon(owner.clone()))
                            .child(
                                input
                                    .flex_1()
                                    .min_w_0()
                                    .pr(px(48.))
                                    .py_2()
                                    .focus_visible(styles::search_focus),
                            ),
                    )
            }),
            trigger_label: Some("Show statuses".into()),
            trigger: Some(Rc::new(|_, button| {
                trigger_icon(button, styles::chevron_down_icon())
            })),
            content: Rc::new(move || popup.content()),
            item_text: Some(Rc::new(|state, text| {
                let decoration = STATUSES
                    .iter()
                    .find(|(_, label, _)| *label == state.label.as_ref())
                    .and_then(|(key, _, _)| icon(key, state.highlighted));
                let check = ComboboxItemIndicator::bind(
                    state.selected,
                    ComboboxItemIndicatorProps { keep_mounted: true },
                    |indicator| {
                        div()
                            .when(!indicator.selected, |check| check.opacity(0.))
                            .child(styles::check_icon())
                    },
                );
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

        let mut combo = Combobox::new(options, cx);
        combo.set_parts(setup, cx);
        combo
    })
}
