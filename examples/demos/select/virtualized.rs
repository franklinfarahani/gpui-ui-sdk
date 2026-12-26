use crate::shared::styles::{self, trigger_icon};
use gpui::{App, ScrollStrategy, UniformListScrollHandle, Window, prelude::*, px, uniform_list};
use gpui_ui_sdk::{
    field::{Field, FieldLabel},
    lists::{ListItem},
    select::*,
};
use std::rc::Rc;

const ROW: f32 = 32.;
const HEIGHT: f32 = 288.;

fn many_items() -> Vec<ListItem> {
    (1..=10_000)
        .map(|n| ListItem::new(format!("item-{n}"), format!("Item {n}")))
        .collect()
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let items = window.use_state(cx, |_, _| Rc::new(many_items()));
    let items = items.read(cx).clone();
    let scroller = window.use_state(cx, |_, _| UniformListScrollHandle::new());
    let scroller = scroller.read(cx).clone();
    let reveal = scroller.clone();
    Field::new()
        .map(styles::field)
        .child(FieldLabel::new().map(styles::field_label).child("Item"))
        .child(
            Select::new()
                .items(items.iter().cloned())
                .placeholder("Select an item")
                .on_highlight(move |_, at, _, _| {
                    if let Some(index) = at.index {
                        reveal.scroll_to_item(index, ScrollStrategy::Nearest);
                    }
                })
                .child(
                    SelectTrigger::new()
                        .map(styles::trigger)
                        .child(SelectValue::new().map(styles::value))
                        .child(trigger_icon()),
                )
                .child(
                    SelectContent::new().map(styles::content_with_list).child(
                        SelectList::new().min_h_0().flex().flex_col().child(
                            uniform_list("rows", items.len(), move |range, _, _| {
                                let row = |index: usize| {
                                    let item = &items[index];
                                    SelectItem::new(item.value.clone())
                                        .label(item.label.clone())
                                        .index(index)
                                        .map(styles::item)
                                        .mt(px(0.))
                                        .h(px(ROW))
                                        .w_full()
                                        .child(item.label.clone())
                                };
                                range.map(row).collect()
                            })
                            .h(px(HEIGHT))
                            .flex_shrink(1.)
                            .track_scroll(&scroller),
                        ),
                    ),
                ),
        )
}
