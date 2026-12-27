// Adapted from UI SDK's transfer-columns example (Apache-2.0).
use super::transfer_examples::Transfers;
use crate::shared::styles;
use gpui::{
    App, Context, Div, IntoElement, RenderOnce, Role, ScrollHandle, Window, div, prelude::*, px,
};
use gpui_ui_sdk::{
    button::Button,
    drag_and_drop::{DragScroll, TransferLists, TransferOptions},
};

const LOCKED: &str = "name";
const SIDES: [(&str, &str); 2] = [("hidden", "Hidden"), ("shown", "Shown")];

fn column(key: &str) -> [&'static str; 4] {
    match key {
        LOCKED => ["Name", "Ana", "Ben", "Chloe"],
        "role" => ["Role", "Designer", "Writer", "Engineer"],
        "team" => ["Team", "Design", "Support", "Mobile"],
        "status" => ["Status", "Active", "Away", "Active"],
        "city" => ["City", "Lisbon", "Oslo", "Lima"],
        "joined" => ["Joined", "2021", "2023", "2019"],
        _ => unreachable!("unknown column {key}"),
    }
}

fn send(host: &mut Transfers, to: &str, window: &Window, cx: &mut Context<Transfers>) {
    let Some(picked) = host.picked.as_ref() else {
        return;
    };
    let mut transfer = host.transfer.borrow_mut();
    let lists = transfer.committed();
    let from = &lists.iter().find(|(side, _)| side != to).unwrap().1;
    let Some(index) = from.iter().position(|key| key == picked.as_ref()) else {
        return;
    };
    let next = from
        .get(index + 1)
        .or_else(|| index.checked_sub(1).map(|n| &from[n]))
        .map(|key| key.clone().into());
    let end = lists.iter().find(|(side, _)| side == to).unwrap().1.len();
    if transfer.r#move(picked, to, end, window, cx) {
        if let Some(next) = next {
            host.picked = Some(next);
        }
        cx.notify();
    }
}

fn action(host: &Transfers, to: &'static str, cx: &Context<Transfers>) -> impl IntoElement + use<> {
    let show = to == "shown";
    let label = if show { "Show Column" } else { "Hide Column" };
    let enabled = host.picked.as_ref().is_some_and(|key| {
        (show || key != LOCKED)
            && host
                .transfer
                .borrow()
                .committed()
                .iter()
                .any(|(side, items)| side != to && items.iter().any(|name| name == key.as_ref()))
    });
    let view = cx.weak_entity();
    let colors = styles::colors();
    Button::new()
        .id(label)
        .aria_label(label)
        .disabled(!enabled)
        .focusable_when_disabled(true)
        .on_click(move |_, window, cx| {
            let _ = view.update(cx, |host, cx| send(host, to, window, cx));
        })
        .render(move |props, _, _, _| {
            props
                .apply(
                    div()
                        .size(px(32.))
                        .bg(colors.surface_1)
                        .flex()
                        .items_center()
                        .justify_center()
                        .border_1()
                        .rounded_md()
                        .border_color(if enabled { colors.ink } else { colors.line })
                        .when(!enabled, |button| button.text_color(colors.muted))
                        .child(styles::Icon(
                            if show {
                                "M9 6l6 6-6 6"
                            } else {
                                "M15 6l-6 6 6 6"
                            },
                            16.,
                        )),
                )
                .focus_visible(styles::search_focus)
                .debug_selector(move || label.to_owned())
        })
}

#[derive(IntoElement)]
struct Preview(Vec<String>);

impl RenderOnce for Preview {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = styles::colors();
        let scroll = window
            .use_state(cx, |_, _| ScrollHandle::new())
            .read(cx)
            .clone();
        let mut table = div()
            .id("members")
            .role(Role::Table)
            .aria_label("Members")
            .w(px(84. * self.0.len() as f32))
            .min_w_full();
        for row in 0..4 {
            let mut line = styles::row()
                .id(("row", row))
                .role(Role::Row)
                .gap_0()
                .h(px(30.))
                .border_b_1()
                .border_color(colors.line);
            for key in &self.0 {
                let text = column(key)[row];
                line = line.child(
                    div()
                        .id(gpui::SharedString::from(key.clone()))
                        .role(if row == 0 {
                            Role::ColumnHeader
                        } else {
                            Role::Cell
                        })
                        .aria_label(text)
                        .when(row == 0, |cell| {
                            cell.font_weight(gpui::FontWeight::MEDIUM)
                                .debug_selector(move || format!("Heading {text}"))
                        })
                        .flex_1()
                        .px_2()
                        .text_xs()
                        .whitespace_nowrap()
                        .child(text),
                );
            }
            table = table.child(line);
        }
        div()
            .id("preview")
            .role(Role::Region)
            .aria_label("Preview")
            .debug_selector(|| "Preview".to_owned())
            .focusable()
            .tab_stop(true)
            .w_full()
            .rounded_lg()
            .bg(colors.surface_1)
            .overflow_x_scroll()
            .track_scroll(&scroll)
            .focus_visible(styles::search_focus)
            .on_key_down(move |event, window, cx| {
                let mut offset = scroll.offset();
                let min = -scroll.max_offset().x;
                offset.x = match event.keystroke.key.as_str() {
                    "right" => (offset.x - px(40.)).max(min),
                    "left" => (offset.x + px(40.)).min(px(0.)),
                    "home" => px(0.),
                    "end" => min,
                    _ => return,
                };
                scroll.set_offset(offset);
                window.prevent_default();
                cx.stop_propagation();
                window.refresh();
            })
            .child(table)
    }
}

fn view(host: &Transfers, lists: &TransferLists, cx: &Context<Transfers>) -> Div {
    let colors = styles::colors();
    let mut panel = styles::row().items_stretch().w_full();
    for (side, label) in SIDES {
        let keys = &lists.iter().find(|(key, _)| key == side).unwrap().1;
        let mut body = styles::stack()
            .flex_1()
            .min_h(px(208.))
            .p_2()
            .gap_1()
            .rounded_lg()
            .bg(colors.tint);
        for key in keys {
            let title = column(key)[0];
            let selected = host
                .picked
                .as_ref()
                .is_some_and(|name| name.as_ref() == key);
            let row = styles::row()
                .justify_between()
                .h(px(28.))
                .flex_none()
                .px_2()
                .rounded_md()
                .cursor_grab()
                .text_sm()
                .border_1()
                .border_color(colors.line)
                .bg(colors.surface_1)
                .when(selected, |row| {
                    row.bg(colors.surface_2).border_color(colors.ink)
                })
                .when(host.moving(key), |row| {
                    row.border_dashed().border_color(colors.ink)
                })
                .when(host.dragging(key), |row| row.opacity(0.45))
                .child(title)
                .when(key == LOCKED, |row| {
                    row.child(
                        div()
                            .id("lock")
                            .role(Role::Image)
                            .aria_label("Always shown")
                            .child(styles::Icon("M6 10H18V21H6ZM8 10V7a4 4 0 018 0v3", 14.)),
                    )
                });
            body = body.child(host.item(key, title, title, row, cx));
        }
        panel = panel.child(
            styles::stack()
                .flex_1()
                .min_w_0()
                .gap_2()
                .child(
                    styles::row()
                        .justify_between()
                        .px_1()
                        .text_sm()
                        .child(label)
                        .child(div().text_color(colors.muted).child(keys.len().to_string())),
                )
                .child(host.list(side, &format!("{label} columns"), body, cx)),
        );
        if side == "hidden" {
            panel = panel.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .justify_center()
                    .child(action(host, "shown", cx))
                    .child(action(host, "hidden", cx)),
            );
        }
    }
    let shown = &lists.iter().find(|(key, _)| key == "shown").unwrap().1;
    div().child(
        styles::stack()
            .id("chooser")
            .role(Role::Group)
            .aria_label("Table columns")
            .gap_4()
            .child(panel)
            .child(Preview(shown.clone())),
    )
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, _| {
        let initial = vec![
            ("hidden".into(), vec!["city".into(), "joined".into()]),
            (
                "shown".into(),
                vec!["name".into(), "role".into(), "team".into(), "status".into()],
            ),
        ];
        let options = TransferOptions {
            accepts: Some(Box::new(|key, side| key != LOCKED || side == "shown")),
            label: Some(Box::new(|key| Some(column(key)[0].to_owned()))),
            list_label: Some(Box::new(|key| {
                SIDES
                    .iter()
                    .find(|(id, _)| *id == key)
                    .map(|(_, label)| format!("{label} columns"))
            })),
            create_auto_scroll: DragScroll::Disabled,
            ..Default::default()
        };
        Transfers::new(initial, options, true, view).pick_on_focus()
    })
}
