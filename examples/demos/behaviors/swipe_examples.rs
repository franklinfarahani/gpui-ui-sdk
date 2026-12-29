// Adapted from UI SDK's Create Swipe Actions examples (Apache-2.0).
use std::{cell::RefCell, collections::HashMap, rc::Rc};

use crate::shared::{log, styles};
use gpui::{
    App, Context, Entity, FocusHandle, Focusable, Render, Role, SharedString, Subscription, Window,
    div, prelude::*, px,
};
use gpui_ui_sdk::{
    button::Button,
    direct_manipulation::{
        SwipeActions, SwipeActionsOptions, SwipeRow, SwipeSide, SwipeStrip, create_swipe_actions,
    },
    input::{Input, InputController, create_input_controller},
    platform::{AnnounceOptions, announce},
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Demo {
    Mail,
    Actions,
    Full,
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Archive,
    Delete,
    Read,
    Mute,
    Clear,
    Bought,
    Remove,
}

impl Action {
    fn outcome(self, marked: bool) -> &'static str {
        match self {
            Self::Read if marked => "read",
            Self::Read => "unread",
            Self::Mute if marked => "muted",
            Self::Mute => "unmuted",
            Self::Bought if marked => "bought",
            Self::Bought => "back on the list",
            Self::Archive => "archived",
            Self::Delete => "deleted",
            Self::Remove => "removed",
            Self::Clear => "cleared",
        }
    }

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
            Self::Alerts => "Notifications",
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
            (Self::Alerts, SwipeSide::End) => &[Action::Mute, Action::Clear],
            (Self::Groceries, SwipeSide::Start) => &[Action::Bought],
            (Self::Groceries, SwipeSide::End) => &[Action::Remove],
            _ => &[],
        }
    }

    fn full_action(self, side: SwipeSide) -> Option<Action> {
        match self {
            Self::Actions => None,
            Self::Groceries => (side == SwipeSide::Start).then_some(Action::Bought),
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
    removed: Vec<(usize, Item, Action)>,
    draft: SharedString,
    next_id: usize,
}

impl State {
    fn run(&mut self, id: &str, action: Action, cx: &mut App) -> bool {
        let Some(index) = self
            .items
            .iter()
            .position(|item| item.id.as_ref() == id && !item.locked)
        else {
            return false;
        };
        let item = &mut self.items[index];
        let title = item.title.clone();
        let outcome = match action {
            Action::Read | Action::Mute | Action::Bought => {
                item.marked = !item.marked;
                if matches!(action, Action::Read) {
                    log(format!(
                        "Marked {}: {}",
                        if item.marked { "read" } else { "unread" },
                        item.title
                    ));
                }
                action.outcome(item.marked)
            }
            Action::Archive | Action::Delete | Action::Remove | Action::Clear => {
                if matches!(action, Action::Archive) {
                    log(format!("Archived: {}", item.title));
                }
                let item = self.items.remove(index);
                self.removed.push((index, item, action));
                action.outcome(false)
            }
        };
        announce(
            format!("{title} {outcome}."),
            AnnounceOptions::default(),
            cx,
        );
        true
    }

    fn add(&mut self, cx: &mut App) -> bool {
        let draft = std::mem::replace(&mut self.draft, "".into());
        let title = draft.trim();
        if title.is_empty() {
            return false;
        }
        self.next_id += 1;
        self.items.push(Item {
            id: format!("added-{}", self.next_id).into(),
            title: title.to_owned().into(),
            detail: "",
            time: "",
            marked: false,
            locked: false,
        });
        announce(format!("{title} added."), AnnounceOptions::default(), cx);
        true
    }
}

struct Handles {
    row: FocusHandle,
    start: Vec<FocusHandle>,
    end: Vec<FocusHandle>,
    _focused: Subscription,
}

struct Rows {
    demo: Demo,
    state: Rc<RefCell<State>>,
    swipe: Entity<SwipeActions>,
    focus: HashMap<SharedString, Handles>,
    roving: Option<SharedString>,
    input: InputController,
}

impl Rows {
    fn handles(
        &mut self,
        item: &Item,
        tab_stop: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> SwipeRow {
        let demo = self.demo;
        let handles = self.focus.entry(item.id.clone()).or_insert_with(|| {
            let row = cx.focus_handle();
            let key = item.id.clone();
            let focused = cx.on_focus(&row, window, move |view: &mut Rows, _, cx| {
                view.roving = Some(key.clone());
                cx.notify();
            });
            Handles {
                row,
                _focused: focused,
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
            }
        });
        let strip = |handles: &[FocusHandle]| SwipeStrip {
            width: px(handles.len() as f32
                * match demo {
                    Demo::Mail => 78.,
                    Demo::Alerts => 75.,
                    Demo::Groceries => 74.,
                    _ => 68.,
                }),
            buttons: handles.to_vec(),
        };
        SwipeRow {
            key: item.id.clone(),
            rtl: false,
            focus: handles.row.clone().tab_stop(tab_stop),
            start: strip(&handles.start),
            end: strip(&handles.end),
        }
    }
    fn restore_focus(&self, index: usize, window: &mut Window, cx: &mut App) {
        let state = self.state.borrow();
        if let Some(item) = state
            .items
            .get(index.min(state.items.len().saturating_sub(1)))
            && let Some(handles) = self.focus.get(&item.id)
        {
            handles.row.focus(window, cx);
        } else if self.demo == Demo::Groceries {
            self.input.focus(window, cx);
        }
    }

    fn add(&self, cx: &mut Context<Self>) {
        self.state.borrow_mut().add(cx);
        cx.notify();
    }
}

fn button(label: &'static str) -> Button {
    styles::button(Button::new(), false).child(label)
}

impl Render for Rows {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let demo = self.demo;
        let items = self.state.borrow().items.clone();
        let tab = self
            .roving
            .as_ref()
            .filter(|key| items.iter().any(|item| &item.id == *key))
            .cloned()
            .or_else(|| items.first().map(|item| item.id.clone()));
        let mut rows = Vec::new();
        for (index, item) in items.iter().enumerate() {
            let row = self.handles(item, tab.as_ref() == Some(&item.id), window, cx);
            let stripped = row.clone();
            let swipe = self.swipe.clone();
            let state = self.state.clone();
            let id = item.id.clone();
            let label = item.title.clone();
            let marked = item.marked;
            let owner = cx.weak_entity();
            let row_focus = row.focus.clone();
            let action_focus = row_focus.clone();
            let check_item = item.id.clone();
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
                    let check_focus = row_focus.clone();
                    row.child(
                        div()
                            .id("bought-check")
                            .role(Role::Button)
                            .aria_label(if marked { "Put back" } else { "Mark bought" })
                            .border_1()
                            .border_color(colors.line)
                            .rounded_sm()
                            .size(px(20.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(if marked { "✓" } else { "" })
                            .on_mouse_down(gpui::MouseButton::Left, |_, window, _| {
                                window.prevent_default()
                            })
                            .on_click(cx.listener(move |view, _, window, cx| {
                                if view.state.borrow_mut().run(&check_item, Action::Bought, cx) {
                                    view.swipe.update(cx, |swipe, cx| {
                                        swipe.close(cx);
                                    });
                                    check_focus.focus(window, cx);
                                    cx.notify();
                                }
                            })),
                    )
                })
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .child(item.title.clone())
                        .when(!item.detail.is_empty(), |details| {
                            details.child(
                                div()
                                    .text_xs()
                                    .truncate()
                                    .text_color(colors.muted)
                                    .child(item.detail),
                            )
                        }),
                )
                .when(!item.time.is_empty(), |row| {
                    row.child(div().text_xs().text_color(colors.muted).child(item.time))
                })
                .when(marked && demo == Demo::Full, |row| row.child("Read"))
                .when(marked && demo == Demo::Alerts, |row| row.child("Muted"))
                .when(item.locked && demo == Demo::Full, |row| row.child("Pinned"));
            let item_key = item.id.clone();
            let full = self
                .swipe
                .read(cx)
                .draft()
                .is_some_and(|draft| draft.key == item.id && draft.full);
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
                                .map(|(action_index, (action, focus))| {
                                    let swipe = swipe.clone();
                                    let state = state.clone();
                                    let id = id.clone();
                                    let label = action.label(marked);
                                    let owner = owner.clone();
                                    let action_focus = action_focus.clone();
                                    let destructive = matches!(
                                        action,
                                        Action::Delete | Action::Remove | Action::Clear
                                    );
                                    div()
                                        .id((label, action_index))
                                        .debug_selector(move || label.into())
                                        .when(active, |button| {
                                            button
                                                .role(Role::Button)
                                                .aria_label(label)
                                                .track_focus(&focus.clone().tab_stop(false))
                                        })
                                        .focus_visible(move |s| {
                                            s.border_2().border_color(colors.paper)
                                        })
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
                                        .when(active, |button| {
                                            button.on_click(move |_, window, cx| {
                                                let focused = focus.is_focused(window);
                                                if state.borrow_mut().run(&id, action, cx) {
                                                    swipe.update(cx, |swipe, cx| {
                                                        swipe.close(cx);
                                                    });
                                                    if focused {
                                                        _ = owner.update(cx, |view, cx| {
                                                            if view
                                                                .state
                                                                .borrow()
                                                                .items
                                                                .iter()
                                                                .any(|item| item.id == id)
                                                            {
                                                                action_focus.focus(window, cx);
                                                            } else {
                                                                view.restore_focus(
                                                                    index, window, cx,
                                                                );
                                                            }
                                                            cx.notify();
                                                        });
                                                    }
                                                }
                                            })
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
                    .rounded_md()
                    .overflow_hidden()
                    .bg(if demo == Demo::Alerts && full {
                        colors.danger
                    } else {
                        colors.surface_2
                    })
                    .child(rendered)
                    .on_key_down(cx.listener(
                        move |view, event: &gpui::KeyDownEvent, window, cx| {
                            if window.default_prevented()
                                || event.keystroke.modifiers.modified()
                                || !row_focus.is_focused(window)
                            {
                                return;
                            }
                            let key = event.keystroke.key.as_str();
                            if demo == Demo::Groceries
                                && matches!(key, "space" | "enter")
                                && !event.is_held
                            {
                                view.state.borrow_mut().run(&item_key, Action::Bought, cx);
                                view.swipe.update(cx, |swipe, cx| {
                                    swipe.close(cx);
                                });
                                cx.notify();
                            } else {
                                let len = view.state.borrow().items.len();
                                let next = match key {
                                    "up" => (index + len - 1) % len,
                                    "down" => (index + 1) % len,
                                    "home" => 0,
                                    "end" => len - 1,
                                    _ => return,
                                };
                                view.restore_focus(next, window, cx);
                            }
                            window.prevent_default();
                            cx.stop_propagation();
                        },
                    )),
            );
        }

        let controls = div().flex().gap_2();
        let controls = match self.demo {
            Demo::Mail => {
                let latest = self.state.borrow().removed.last().cloned();
                controls.when_some(latest, |controls, (_, item, action)| {
                    controls
                        .items_center()
                        .child(format!("{} {}", item.title, action.outcome(false)))
                        .child(button("Undo").on_click(cx.listener(|view, _, window, cx| {
                            let removed = view.state.borrow_mut().removed.pop();
                            if let Some((index, item, _)) = removed {
                                announce(
                                    format!("{} restored.", item.title),
                                    AnnounceOptions::default(),
                                    cx,
                                );
                                view.state.borrow_mut().items.insert(index, item);
                                view.restore_focus(index, window, cx);
                                cx.notify();
                            }
                        })))
                })
            }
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
                        let tab_stop = view.roving.as_ref() == Some(&item.id);
                        let row = view.handles(&item, tab_stop, window, cx);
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
            Demo::Alerts => controls.child(
                button("Restore All")
                    .disabled(
                        self.state.borrow().removed.is_empty()
                            && !items.iter().any(|item| item.marked),
                    )
                    .on_click(cx.listener(|view, _, _, cx| {
                        let mut state = view.state.borrow_mut();
                        state.items = view.demo.items();
                        state.removed.clear();
                        view.swipe.update(cx, |swipe, cx| {
                            swipe.close(cx);
                        });
                        cx.notify();
                    })),
            ),
            Demo::Groceries => {
                let value = self.state.borrow().draft.clone();
                let state = self.state.clone();
                let owner = cx.weak_entity();
                controls
                    .on_key_down(cx.listener(|view, event: &gpui::KeyDownEvent, window, cx| {
                        if !window.default_prevented()
                            && event.keystroke.key == "enter"
                            && !event.keystroke.modifiers.modified()
                            && !event.is_held
                            && view.input.editor().is_some_and(|editor| {
                                editor.read(cx).focus_handle(cx).is_focused(window)
                            })
                        {
                            view.add(cx);
                            window.prevent_default();
                            cx.stop_propagation();
                        }
                    }))
                    .child(
                        Input::new()
                            .flex_1()
                            .min_w_0()
                            .controller(&self.input)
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
                        view.add(cx);
                    })))
            }
            Demo::Actions => controls,
        };

        let root = div()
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
            });
        let list = div()
            .id("swipe-rows")
            .role(Role::List)
            .aria_label(demo.label())
            .flex()
            .flex_col()
            .gap_1()
            .children(rows);
        let root = if demo == Demo::Mail {
            root.child(list)
                .when(items.is_empty(), |root| root.child("No new mail"))
                .child(controls)
        } else {
            root.child(controls).child(list)
        };
        root.when(demo == Demo::Groceries && items.is_empty(), |root| {
            root.child("Nothing left to buy.")
        })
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
        let owner = cx.weak_entity();
        let on_full_swipe = (demo != Demo::Actions).then(|| {
            Rc::new(
                move |key: &str, side, _: &_, window: &mut Window, cx: &mut App| {
                    let Some(action) = demo.full_action(side) else {
                        return false;
                    };
                    let Some(index) = live
                        .borrow()
                        .items
                        .iter()
                        .position(|item| item.id.as_ref() == key)
                    else {
                        return false;
                    };
                    if !live.borrow_mut().run(key, action, cx) {
                        return false;
                    }
                    let owner = owner.clone();
                    let key = SharedString::from(key.to_owned());
                    window.defer(cx, move |window, cx| {
                        _ = owner.update(cx, |view: &mut Rows, cx| {
                            if let Some(handles) = view.focus.get(&key)
                                && (handles.row.is_focused(window)
                                    || handles
                                        .start
                                        .iter()
                                        .chain(&handles.end)
                                        .any(|handle| handle.is_focused(window)))
                            {
                                view.restore_focus(index, window, cx);
                            }
                        });
                    });
                    true
                },
            ) as Rc<_>
        });
        let threshold = matches!(demo, Demo::Full | Demo::Alerts)
            .then(|| Rc::new(|| 0.5) as Rc<dyn Fn() -> f64>);
        let swipe = create_swipe_actions(
            SwipeActionsOptions {
                full_swipe: threshold,
                on_full_swipe,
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
            roving: None,
            input: create_input_controller(),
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
