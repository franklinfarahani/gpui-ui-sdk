// Adapted from UI SDK's transfer-teams example (Apache-2.0).
use super::transfer_examples::Transfers;
use crate::shared::styles;
use gpui::{App, Context, Div, FontWeight, Window, div, prelude::*, px};
use gpui_ui_sdk::drag_and_drop::{
    DragScroll, MovePhase, TransferLists, TransferOptions, transfer_message,
};

const TEAMS: [(&str, &str, &[&str]); 3] = [
    ("unassigned", "Unassigned", &["ana", "ben", "emi", "finn"]),
    ("design", "Design", &["chloe", "dev"]),
    ("support", "Support", &["gus"]),
];

fn person(key: &str) -> (&'static str, &'static str) {
    match key {
        "ana" => ("Ana", "Designer"),
        "ben" => ("Ben", "Writer"),
        "chloe" => ("Chloe", "Designer"),
        "dev" => ("Dev", "Analyst"),
        "emi" => ("Emi", "Engineer"),
        "finn" => ("Finn", "Engineer"),
        "gus" => ("Gus", "Manager"),
        _ => unreachable!("unknown team member {key}"),
    }
}

fn view(host: &Transfers, lists: &TransferLists, cx: &Context<Transfers>) -> Div {
    let colors = styles::colors();
    let team = |key: &'static str, label: &'static str| {
        let people = &lists
            .iter()
            .find(|(team, _)| team == key)
            .expect("team has a list")
            .1;
        let mut rows = styles::stack()
            .gap_1()
            .flex_1()
            .min_h(px(108.))
            .rounded_lg()
            .p_2()
            .bg(colors.tint);

        for key in people {
            let (name, role) = person(key);
            let row = styles::row()
                .min_w_0()
                .flex_none()
                .rounded_md()
                .bg(colors.surface_1)
                .border_1()
                .border_color(colors.surface_1)
                .hover(move |style| style.border_color(colors.ink))
                .cursor_grab()
                .px_2()
                .py(px(5.))
                .when(host.moving(key), |row| {
                    row.bg(colors.surface_2).border_color(colors.ink)
                })
                .when(host.dragging(key), |row| row.opacity(0.5))
                .child(
                    div()
                        .size(px(28.))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .bg(colors.tint)
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(name.chars().next().unwrap().to_string()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_sm()
                        .line_height(px(16.))
                        .child(div().truncate().font_weight(FontWeight::MEDIUM).child(name))
                        .child(
                            div()
                                .truncate()
                                .text_xs()
                                .text_color(colors.muted)
                                .child(role),
                        ),
                );

            rows = rows.child(host.item(key, &format!("{name} {role}"), name, row, cx));
        }
        styles::stack()
            .min_w_0()
            .gap_2()
            .child(
                styles::row()
                    .min_w_0()
                    .justify_between()
                    .px_1()
                    .text_sm()
                    .font_weight(FontWeight::MEDIUM)
                    .child(div().truncate().child(label))
                    .child(
                        div()
                            .text_color(colors.muted)
                            .child(people.len().to_string()),
                    ),
            )
            .child(host.list(key, label, rows, cx))
    };

    div().child(
        styles::row()
            .id("staffing")
            .role(gpui::Role::Group)
            .aria_label("Team assignments")
            .w_full()
            .min_h(px(320.))
            .items_stretch()
            .gap_3()
            .child(team("unassigned", "Unassigned").flex_1())
            .child(
                styles::stack()
                    .flex_1()
                    .min_w_0()
                    .child(team("design", "Design").flex_1())
                    .child(team("support", "Support").flex_1()),
            ),
    )
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, _| {
        let initial = TEAMS
            .map(|(key, _, people)| {
                (
                    key.to_owned(),
                    people.iter().map(|person| (*person).to_owned()).collect(),
                )
            })
            .to_vec();
        let options = TransferOptions {
            order: Some(Box::new(|| {
                TEAMS.map(|(key, _, _)| key.to_owned()).to_vec()
            })),
            label: Some(Box::new(|key| Some(person(key).0.to_owned()))),
            list_label: Some(Box::new(|key| {
                TEAMS
                    .iter()
                    .find(|team| team.0 == key)
                    .map(|team| team.1.to_owned())
            })),
            message: Some(Box::new(|message| match message.r#type {
                MovePhase::Drop if message.list == "Unassigned" => {
                    format!("{} is unassigned.", message.label)
                }
                MovePhase::Drop => format!("{} joined {}.", message.label, message.list),
                _ => transfer_message(message),
            })),
            create_auto_scroll: DragScroll::Disabled,
            ..Default::default()
        };
        Transfers::new(initial, options, true, view)
    })
}
