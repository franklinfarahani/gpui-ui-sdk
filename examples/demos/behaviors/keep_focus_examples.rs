use crate::shared::styles;
use gpui::{App, Context, Entity, FocusHandle, Render, Window, div, prelude::*};
use gpui_ui_sdk::{
    focus::keep_focus,
    platform::{AnnounceOptions, announce, prepare_announcements},
};

#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) enum Example {
    Checklist,
    Todo,
    Priorities,
    Stages,
}

const CHECKLIST: [&str; 3] = ["Write the intro", "Add examples", "Fix the links"];
const TODOS: [(&str, &str); 5] = [
    ("Book train tickets", "Today"),
    ("Water the plants", "Today"),
    ("Reply to Dana", "Tomorrow"),
    ("Renew library card", "Friday"),
    ("Call the dentist", "Monday"),
];
const PROJECTS: [(&str, &str); 5] = [
    ("Faster checkout", "Payments"),
    ("Saved searches", "Discovery"),
    ("Dark mode", "Design"),
    ("Offline drafts", "Mobile"),
    ("Invoice exports", "Billing"),
];
const PEOPLE: [(&str, &str); 5] = [
    ("Amara", "Designer"),
    ("Diego", "Analyst"),
    ("Lena", "Support lead"),
    ("Noah", "Developer"),
    ("Priya", "Engineer"),
];
const STAGES: [&str; 3] = ["Applied", "Interview", "Offer"];
const START: [usize; 5] = [0, 1, 0, 2, 1];

struct ItemFocus {
    left: FocusHandle,
    right: FocusHandle,
}

struct Board {
    example: Example,
    state: [usize; 5],
    order: [usize; 5],
    focus: Vec<ItemFocus>,
}

fn button(
    label: String,
    text: &'static str,
    handle: &FocusHandle,
    disabled: bool,
) -> gpui::Stateful<gpui::Div> {
    let colors = styles::colors();
    div()
        .id(label.clone())
        .role(gpui::Role::Button)
        .when(!disabled, |button| {
            button
                .track_focus(&handle.clone().tab_stop(true))
                .tab_stop(true)
        })
        .aria_label(label)
        .when(disabled, |button| {
            button.a11y_synthetic_children(|builder| builder.parent_node().set_disabled())
        })
        .border_1()
        .border_color(colors.line)
        .rounded_md()
        .px_1()
        .py_1()
        .when(disabled, |button| button.opacity(0.48))
        .child(text)
}

impl Render for Board {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let kind = self.example;
        let view = cx.weak_entity();
        let count = if kind == Example::Checklist {
            CHECKLIST.len()
        } else {
            TODOS.len()
        };
        let grouped = |section: usize| {
            let caption = if kind == Example::Stages {
                STAGES[section]
            } else if section == 0 {
                "To do"
            } else {
                "Done"
            };
            styles::stack()
                .id(("focus-section", section))
                .child(caption)
                .children(
                    (0..count)
                        .filter(|index| self.state[*index] == section)
                        .map(|index| {
                            let (label, hint) = match kind {
                                Example::Checklist => (CHECKLIST[index], ""),
                                Example::Todo => TODOS[index],
                                Example::Stages => PEOPLE[index],
                                Example::Priorities => unreachable!(),
                            };
                            let target = self.focus[index].left.clone();
                            let edit = view.clone();
                            let disabled = kind == Example::Stages && section == 2;
                            let action = if kind == Example::Stages {
                                "Advance"
                            } else if section == 0 {
                                "Complete"
                            } else {
                                "Undo"
                            };
                            styles::row()
                                .child(div().flex_1().child(label).children(
                                    (!hint.is_empty()).then(|| div().text_xs().child(hint)),
                                ))
                                .child(
                                    button(format!("{action} {label}"), action, &target, disabled)
                                        .on_click(move |_, window, cx| {
                                            if disabled {
                                                return;
                                            }
                                            let _ = edit.update(cx, |this, cx| {
                                                this.state[index] = if kind == Example::Stages {
                                                    section + 1
                                                } else {
                                                    1 - section
                                                };
                                                let next = if kind == Example::Stages
                                                    && this.state[index] == 2
                                                {
                                                    this.focus[index].right.clone()
                                                } else {
                                                    this.focus[index].left.clone()
                                                };
                                                keep_focus(
                                                    move |_, _| Some(next.clone()),
                                                    window,
                                                    cx,
                                                );
                                                cx.notify();
                                            });
                                        }),
                                )
                                .when(kind == Example::Stages && section == 2, |row| {
                                    let reset = view.clone();
                                    row.child(
                                        button(
                                            format!("Reset {label}"),
                                            "Reset",
                                            &self.focus[index].right,
                                            false,
                                        )
                                        .on_click(
                                            move |_, window, cx| {
                                                let _ = reset.update(cx, |this, cx| {
                                                    this.state[index] = START[index];
                                                    let next = this.focus[index].left.clone();
                                                    keep_focus(
                                                        move |_, _| Some(next.clone()),
                                                        window,
                                                        cx,
                                                    );
                                                    cx.notify();
                                                });
                                            },
                                        ),
                                    )
                                })
                        }),
                )
        };
        if kind != Example::Priorities {
            let mut stack = styles::stack().child(grouped(0)).child(grouped(1));
            if kind == Example::Stages {
                stack = stack.child(grouped(2));
            }
            return stack;
        }

        styles::stack()
            .child("Priorities for this quarter")
            .children(self.order.iter().enumerate().map(|(rank, &index)| {
                let (name, team) = PROJECTS[index];
                let controls = [
                    (-1isize, "up", "↑", &self.focus[index].left),
                    (1, "down", "↓", &self.focus[index].right),
                ];
                styles::row()
                    .child(format!("{}", rank + 1))
                    .child(
                        div()
                            .flex_1()
                            .child(name)
                            .child(div().text_xs().child(team)),
                    )
                    .children(controls.map(|(delta, direction, symbol, focus)| {
                        let edit = view.clone();
                        let disabled =
                            (rank == 0 && delta < 0) || (rank + 1 == PROJECTS.len() && delta > 0);
                        button(format!("Move {name} {direction}"), symbol, focus, disabled)
                            .on_click(move |_, window, cx| {
                                if disabled {
                                    return;
                                }
                                let _ = edit.update(cx, |this, cx| {
                                    let next = rank.saturating_add_signed(delta);
                                    this.order.swap(rank, next);
                                    let next_focus = if (next == 0 && delta < 0)
                                        || (next + 1 != PROJECTS.len() && delta > 0)
                                    {
                                        this.focus[index].right.clone()
                                    } else {
                                        this.focus[index].left.clone()
                                    };
                                    keep_focus(move |_, _| Some(next_focus.clone()), window, cx);
                                    announce(
                                        format!(
                                            "{name} is now {} of {}.",
                                            next + 1,
                                            PROJECTS.len()
                                        ),
                                        AnnounceOptions {
                                            window: Some(window.window_handle()),
                                            ..Default::default()
                                        },
                                        cx,
                                    );
                                    cx.notify();
                                });
                            })
                    }))
            }))
            .child(prepare_announcements(window, cx))
    }
}

pub(crate) fn open(example: Example, window: &mut Window, cx: &mut App) -> Entity<impl Render> {
    window.use_state(cx, |_, cx| Board {
        example,
        state: if example == Example::Stages {
            START
        } else {
            [0; 5]
        },
        order: [0, 1, 2, 3, 4],
        focus: (0..5)
            .map(|_| ItemFocus {
                left: cx.focus_handle().tab_stop(true),
                right: cx.focus_handle().tab_stop(true),
            })
            .collect(),
    })
}
