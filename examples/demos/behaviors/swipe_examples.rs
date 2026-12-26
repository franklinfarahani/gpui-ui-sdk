// Adapted from UI SDK's Create Swipe Actions examples (Apache-2.0).
use std::{cell::RefCell, collections::HashMap, rc::Rc};

use crate::shared::{log, styles};
use gpui::{
    App, Context, Entity, FocusHandle, Render, Role, SharedString, Window, div, prelude::*, px,
};
use gpui_ui_sdk::{
    button::Button,
    direct_manipulation::{
        SwipeActions, SwipeActionsOptions, SwipeRow, SwipeSide, SwipeStrip, create_swipe_actions,
    },
    input::Input,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Demo {
    Mail,
    Actions,
    Full,
    Dismiss,
    Alerts,
    Groceries,
}

#[derive(Clone)]
struct Item {
    id: SharedString,
    title: SharedString,
    detail: &'static str,
    time: &'static str,
    marked: bool,
    locked: bool,
}

#[derive(Clone, Copy)]
enum Action {
    Archive,
    Delete,
    Read,
    Dismiss,
    Mute,
    Clear,
    Bought,
    Remove,
}

impl Action {
    fn label(self, marked: bool) -> &'static str {
        match self {
            Self::Archive => "Archive",
            Self::Delete => "Delete",
            Self::Read => {
                if marked {
                    "Unread"
                } else {
                    "Read"
                }
            }
            Self::Dismiss => "Dismiss",
            Self::Mute => {
                if marked {
                    "Unmute"
                } else {
                    "Mute"
                }
            }
            Self::Clear => "Clear",
            Self::Bought => {
                if marked {
                    "Put Back"
                } else {
                    "Bought"
                }
            }
            Self::Remove => "Remove",
        }
    }
}

impl Demo {
    fn label(self) -> &'static str {
        match self {
            Self::Mail => "Inbox",
            Self::Actions => "Messages",
            Self::Full => "Mailbox",
            Self::Dismiss | Self::Alerts => "Notifications",
            Self::Groceries => "Groceries",
        }
    }

    fn data(self) -> &'static [(&'static str, &'static str, &'static str, bool, bool)] {
        match self {
            Self::Mail => &[
                (
                    "Trip photos",
                    "Maya · The ones from the lake turned out great.",
                    "9:41",
                    false,
                    false,
                ),
                (
                    "Friday lunch",
                    "Ben · The noodle place opens at noon. I can book a table.",
                    "9:12",
                    false,
                    false,
                ),
                (
                    "Apartment viewing",
                    "Olga · Saturday at ten works for the landlord.",
                    "Yesterday",
                    false,
                    false,
                ),
                (
                    "Next month's pick",
                    "Book Club · Three titles made the list. Voting ends on Sunday.",
                    "Yesterday",
                    false,
                    false,
                ),
                (
                    "Recital tickets",
                    "Sam · I saved two seats near the front for you.",
                    "Monday",
                    false,
                    false,
                ),
            ],
            Self::Actions => &[
                ("Team lunch on Friday", "", "", false, false),
                ("Your invoice is ready", "", "", false, false),
                ("New comment on the docs", "", "", false, false),
            ],
            Self::Full => &[
                ("Welcome to Acme", "", "", false, true),
                ("Flight to Lisbon", "", "", false, false),
                ("Weekly digest", "", "", false, false),
            ],
            Self::Dismiss => &[
                (
                    "Event created",
                    "Design review, Friday at 10:00",
                    "",
                    false,
                    false,
                ),
                ("Invite sent", "Inès Moreau can now edit", "", false, false),
                (
                    "Upload finished",
                    "launch-video.mp4 is ready",
                    "",
                    false,
                    false,
                ),
            ],
            Self::Alerts => &[
                (
                    "Backing up photos",
                    "128 of 340 uploaded",
                    "Ongoing",
                    false,
                    true,
                ),
                (
                    "Design review",
                    "Starts in 10 minutes in Room 4",
                    "2m",
                    false,
                    false,
                ),
                ("Priya", "Are we still on for lunch?", "8m", false, false),
                (
                    "Rain at 4 PM",
                    "Take a jacket if you head out",
                    "1h",
                    false,
                    false,
                ),
            ],
            Self::Groceries => &[
                ("Oat milk", "2 cartons", "", true, false),
                ("Eggs", "1 dozen", "", false, false),
                ("Sourdough bread", "1 loaf", "", false, false),
                ("Tomatoes", "6", "", false, false),
                ("Coffee beans", "250 g", "", false, false),
            ],
        }
    }

    fn actions(self, side: SwipeSide) -> &'static [Action] {
        match (self, side) {
            (Self::Mail, SwipeSide::Start) => &[Action::Archive],
            (Self::Mail | Self::Actions, SwipeSide::End) => &[Action::Delete],
            (Self::Full, SwipeSide::Start) => &[Action::Read],
            (Self::Full, SwipeSide::End) => &[Action::Archive],
            (Self::Dismiss, _) => &[Action::Dismiss],
            (Self::Alerts, SwipeSide::End) => &[Action::Mute, Action::Clear],
            (Self::Groceries, SwipeSide::Start) => &[Action::Bought],
            (Self::Groceries, SwipeSide::End) => &[Action::Remove],
            _ => &[],
        }
    }

    fn full_action(self, side: SwipeSide) -> Option<Action> {
        match self {
            Self::Actions | Self::Groceries => None,
            Self::Alerts => (side == SwipeSide::End).then_some(Action::Clear),
            _ => self.actions(side).first().copied(),
        }
    }

    fn items(self) -> Vec<Item> {
        self.data()
            .iter()
            .map(|&(title, detail, time, marked, locked)| Item {
                id: title.into(),
                title: title.into(),
                detail,
                time,
                marked,
                locked,
            })
            .collect()
    }
}

struct State {
    items: Vec<Item>,
    removed: Vec<(usize, Item)>,
    draft: SharedString,
    next_id: usize,
}

impl State {
    fn run(&mut self, id: &str, action: Action) -> bool {
        let Some(index) = self
            .items
            .iter()
            .position(|item| item.id.as_ref() == id && !item.locked)
        else {
            return false;
        };
        let item = &mut self.items[index];
        match action {
            Action::Read | Action::Mute | Action::Bought => {
                item.marked = !item.marked;
                if matches!(action, Action::Read) {
                    log(format!(
                        "Marked {}: {}",
                        if item.marked { "read" } else { "unread" },
                        item.title
                    ));
                }
            }
            Action::Archive | Action::Delete | Action::Dismiss | Action::Remove | Action::Clear => {
                if matches!(action, Action::Archive) {
                    log(format!("Archived: {}", item.title));
                }
                let item = self.items.remove(index);
                self.removed.push((index, item));
            }
        }
        true
    }

    fn add(&mut self) -> bool {
        let title = self.draft.trim();
        if title.is_empty() {
            return false;
        }
        self.next_id += 1;
        self.items.insert(
            0,
            Item {
                id: format!("added-{}", self.next_id).into(),
                title: title.to_owned().into(),
                detail: "",
                time: "",
                marked: false,
                locked: false,
            },
        );
        self.draft = "".into();
        true
    }
}

struct Handles {
    row: FocusHandle,
    start: Vec<FocusHandle>,
    end: Vec<FocusHandle>,
}

struct Rows {
    demo: Demo,
    state: Rc<RefCell<State>>,
    swipe: Entity<SwipeActions>,
    focus: HashMap<SharedString, Handles>,
}

impl Rows {
    fn handles(&mut self, item: &Item, cx: &mut Context<Self>) -> SwipeRow {
        let demo = self.demo;
        let handles = self
            .focus
            .entry(item.id.clone())
            .or_insert_with(|| Handles {
                row: cx.focus_handle(),
                start: demo
                    .actions(SwipeSide::Start)
                    .iter()
                    .map(|_| cx.focus_handle())
                    .collect(),
                end: demo
                    .actions(SwipeSide::End)
                    .iter()
                    .map(|_| cx.focus_handle())
                    .collect(),
            });
        let strip = |handles: &[FocusHandle]| SwipeStrip {
            width: px(handles.len() as f32 * 76.),
            buttons: handles.to_vec(),
        };
        SwipeRow {
            key: item.id.clone(),
            rtl: false,
            focus: handles.row.clone(),
            start: strip(&handles.start),
            end: strip(&handles.end),
        }
    }
}

fn button(label: &'static str) -> Button {
    styles::button(Button::new(), false).child(label)
}

impl Render for Rows {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let demo = self.demo;
        let items = self.state.borrow().items.clone();
        let mut rows = Vec::new();
        for item in &items {
            let row = self.handles(item, cx);
            let stripped = row.clone();
            let swipe = self.swipe.clone();
            let state = self.state.clone();
            let id = item.id.clone();
            let label = item.title.clone();
            let marked = item.marked;
            let full = self
                .swipe
                .read(cx)
                .draft()
                .is_some_and(|draft| draft.key == item.id && draft.full);
            let content = div()
                .id(item.id.clone())
                .debug_selector(move || label.to_string())
                .flex()
                .gap_2()
                .items_center()
                .p_2()
                .min_h(px(34.))
                .border_1()
                .border_color(colors.line)
                .rounded_md()
                .bg(colors.paper)
                .when(demo == Demo::Groceries, |row| {
                    row.child(if marked { "☑" } else { "☐" })
                })
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .child(item.title.clone())
                        .when(!item.detail.is_empty(), |details| {
                            details
                                .child(div().text_xs().text_color(colors.muted).child(item.detail))
                        }),
                )
                .when(!item.time.is_empty(), |row| {
                    row.child(div().text_xs().text_color(colors.muted).child(item.time))
                })
                .when(marked && demo == Demo::Full, |row| row.child("Read"))
                .when(marked && demo == Demo::Alerts, |row| row.child("Muted"))
                .when(item.locked && demo == Demo::Full, |row| row.child("Pinned"));
            let item_key = item.id.clone();
            let rendered = SwipeActions::bind_row(
                &self.swipe,
                item.id.clone(),
                row,
                content,
                move |side, active| {
                    let handles = if side == SwipeSide::Start {
                        stripped.start.buttons
                    } else {
                        stripped.end.buttons
                    };
                    div()
                        .h_full()
                        .w_full()
                        .flex()
                        .children(
                            demo.actions(side)
                                .iter()
                                .copied()
                                .zip(handles)
                                .enumerate()
                                .map(|(index, (action, focus))| {
                                    let swipe = swipe.clone();
                                    let state = state.clone();
                                    let id = id.clone();
                                    let label = action.label(marked);
                                    let destructive = matches!(
                                        action,
                                        Action::Delete
                                            | Action::Remove
                                            | Action::Clear
                                            | Action::Dismiss
                                    );
                                    div()
                                        .id((label, index))
                                        .debug_selector(move || label.into())
                                        .role(Role::Button)
                                        .aria_label(label)
                                        .track_focus(&focus.tab_stop(active))
                                        .h_full()
                                        .flex_1()
                                        .flex()
                                        .justify_center()
                                        .items_center()
                                        .text_xs()
                                        .bg(if destructive {
                                            colors.danger
                                        } else {
                                            colors.ink
                                        })
                                        .text_color(colors.paper)
                                        .child(label)
                                        .on_click(move |_, _, cx| {
                                            if active && state.borrow_mut().run(&id, action) {
                                                swipe.update(cx, |swipe, cx| {
                                                    swipe.close(cx);
                                                });
                                            }
                                        })
                                }),
                        )
                        .into_any_element()
                },
                cx,
            );
            rows.push(
                div()
                    .id(item.id.clone())
                    .bg(if demo == Demo::Dismiss && full {
                        colors.danger
                    } else {
                        colors.surface_2
                    })
                    .child(rendered)
                    .when(demo == Demo::Groceries, |row| {
                        row.on_key_down(cx.listener(
                            move |view, event: &gpui::KeyDownEvent, window, cx| {
                                if event.keystroke.key == "space"
                                    && !event.is_held
                                    && view.state.borrow_mut().run(&item_key, Action::Bought)
                                {
                                    window.prevent_default();
                                    cx.notify();
                                }
                            },
                        ))
                    }),
            );
        }

        let controls = div().flex().gap_2();
        let controls = match self.demo {
            Demo::Mail => controls.child(
                button("Undo")
                    .disabled(self.state.borrow().removed.is_empty())
                    .on_click(cx.listener(|view, _, _, cx| {
                        let removed = view.state.borrow_mut().removed.pop();
                        if let Some((index, item)) = removed {
                            view.state.borrow_mut().items.insert(index, item);
                            cx.notify();
                        }
                    })),
            ),
            Demo::Full => controls
                .child(button("Peek").on_click(cx.listener(|view, _, window, cx| {
                    let first = view
                        .state
                        .borrow()
                        .items
                        .iter()
                        .find(|item| !item.locked)
                        .cloned();
                    if let Some(item) = first {
                        let row = view.handles(&item, cx);
                        view.swipe.update(cx, |swipe, cx| {
                            swipe.show(&row, SwipeSide::End, false, window, cx);
                        });
                    }
                })))
                .child(button("Close").on_click(cx.listener(|view, _, _, cx| {
                    view.swipe.update(cx, |swipe, cx| {
                        swipe.close(cx);
                    });
                }))),
            Demo::Dismiss | Demo::Alerts => controls.child(
                button(if demo == Demo::Dismiss {
                    "Show All"
                } else {
                    "Restore All"
                })
                .on_click(cx.listener(|view, _, _, cx| {
                    let mut state = view.state.borrow_mut();
                    state.items = view.demo.items();
                    state.removed.clear();
                    cx.notify();
                })),
            ),
            Demo::Groceries => {
                let value = self.state.borrow().draft.clone();
                let state = self.state.clone();
                let owner = cx.weak_entity();
                controls
                    .child(
                        Input::new()
                            .aria_label("Add an item")
                            .placeholder("Add an item")
                            .value(value)
                            .border_1()
                            .rounded_md()
                            .border_color(colors.line)
                            .px_2()
                            .py_1()
                            .on_value_change(move |name, _, _, cx| {
                                state.borrow_mut().draft = name.clone();
                                _ = owner.update(cx, |_, cx| cx.notify());
                            }),
                    )
                    .child(button("Add").on_click(cx.listener(|view, _, _, cx| {
                        if view.state.borrow_mut().add() {
                            cx.notify();
                        }
                    })))
            }
            Demo::Actions => controls,
        };

        div()
            .flex()
            .flex_col()
            .gap_2()
            .max_w(px(370.))
            .w_full()
            .when(demo == Demo::Groceries, |root| {
                root.child(format!(
                    "Groceries · {} of {} bought",
                    items.iter().filter(|item| item.marked).count(),
                    items.len()
                ))
            })
            .child(controls)
            .child(
                div()
                    .id("swipe-rows")
                    .role(Role::List)
                    .aria_label(demo.label())
                    .flex()
                    .flex_col()
                    .gap_1()
                    .children(rows),
            )
    }
}

pub(super) fn rows(window: &mut Window, cx: &mut App, demo: Demo) -> impl IntoElement {
    window.use_keyed_state(demo.label(), cx, move |window, cx| {
        let state = Rc::new(RefCell::new(State {
            items: demo.items(),
            removed: Vec::new(),
            draft: "".into(),
            next_id: 0,
        }));
        let live = state.clone();
        let disabled = state.clone();
        let swipe = create_swipe_actions(
            SwipeActionsOptions {
                full_swipe: if demo == Demo::Dismiss { 1. / 3. } else { 0.5 },
                on_full_swipe: Some(Rc::new(move |label, side, _, _, _| {
                    demo.full_action(side)
                        .is_some_and(|action| live.borrow_mut().run(label, action))
                })),
                disabled: Some(Rc::new(move |label, _| {
                    disabled
                        .borrow()
                        .items
                        .iter()
                        .any(|item| item.id.as_ref() == label && item.locked)
                })),
                ..Default::default()
            },
            window,
            cx,
        );
        cx.observe(&swipe, |_: &mut Rows, _, cx| cx.notify())
            .detach();
        Rows {
            demo,
            state,
            swipe,
            focus: HashMap::new(),
        }
    })
}

#[cfg(test)]
mod tests {
    use gpui::{MouseButton, TestAppContext, point, px};

    #[gpui::test]
    fn a_full_swipe_on_a_mounted_row_invokes_its_action_once(cx: &mut TestAppContext) {
        let view = crate::tests::mount("behaviors/swipe-full", cx);
        let at = view.debug_bounds("Flight to Lisbon").unwrap().center();
        let end = at - point(px(250.), px(0.));
        view.simulate_mouse_down(at, MouseButton::Left, Default::default());
        view.simulate_mouse_move(end, MouseButton::Left, Default::default());
        view.run_until_parked();
        assert!(crate::shared::LOGGED.take().is_empty());
        view.simulate_mouse_up(end, MouseButton::Left, Default::default());
        view.run_until_parked();
        assert_eq!(crate::shared::LOGGED.take(), ["Archived: Flight to Lisbon"]);
        assert!(view.debug_bounds("Flight to Lisbon").is_none());
    }
}
