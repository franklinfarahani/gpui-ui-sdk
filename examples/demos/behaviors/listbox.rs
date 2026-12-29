// Adapted from UI SDK's Create Listbox examples (Apache-2.0).
use crate::shared::styles;
use std::{cell::RefCell, rc::Rc};

use gpui::{
    AnyElement, App, Context, Entity, Focusable, Refineable, Render, Role, SharedString, Window,
    div, prelude::*, px,
};
use gpui_ui_sdk::{
    input::{Input, InputController, create_input_controller},
    kernel::InputEvent,
    lists::{
        ListData, ListEntry, ListFilter, ListFocus, ListItem, ListMove, ListboxBehavior,
        ListboxBehaviorOptions, ListboxOption, create_listbox,
    },
};

const FRUITS: [&str; 10] = [
    "Apple",
    "Apricot",
    "Banana",
    "Blueberry",
    "Cherry",
    "Grape",
    "Mango",
    "Peach",
    "Pear",
    "Plum",
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    Fruit,
    Commands,
    Emoji,
}

impl Mode {
    fn labels(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Fruit => ("Fruit", "Search fruit", "Fruit"),
            Self::Commands => ("Search commands", "Type a command or search", "Commands"),
            Self::Emoji => ("Search emoji", "Add a reaction", "Emoji"),
        }
    }
}

struct Picker {
    input: InputController,
    behavior: Entity<ListboxBehavior>,
    query: Rc<RefCell<SharedString>>,
    highlighted: Rc<RefCell<Option<SharedString>>>,
    chosen: Vec<SharedString>,
    mode: Mode,
    scroll: gpui::ScrollHandle,
    reveal: bool,
}

impl Picker {
    fn choose(&mut self, key: SharedString, cx: &mut Context<Self>) {
        match self.mode {
            Mode::Fruit => {
                if self.chosen.contains(&key) {
                    return;
                }
                crate::shared::log(format!("Chose {key}"));
                self.chosen = vec![key];
            }
            Mode::Commands => {
                let data = self.behavior.read(cx).items();
                if let Some(label) = data
                    .iter()
                    .filter_map(|group| match group {
                        ListEntry::Group { items, .. } => Some(items),
                        _ => None,
                    })
                    .flatten()
                    .find(|item| item.value.get::<SharedString>() == Some(&key))
                    .map(|item| &item.label)
                {
                    crate::shared::log(format!("Ran {label}"));
                }
            }
            Mode::Emoji => {
                if let Some(index) = self.chosen.iter().position(|chosen| chosen == &key) {
                    self.chosen.remove(index);
                } else {
                    self.chosen.push(key);
                }
            }
        }
        cx.notify();
    }

    fn message(&self) -> gpui::Div {
        let colors = styles::colors();
        let mut shown = vec![SharedString::from("🎂"), SharedString::from("🙌")];
        for value in &self.chosen {
            if !shown.contains(value) {
                shown.push(value.clone());
            }
        }
        styles::stack()
            .gap(px(2.))
            .py_3()
            .px_4()
            .rounded_lg()
            .bg(colors.tint)
            .child(div().font_weight(gpui::FontWeight::SEMIBOLD).child("Maya"))
            .child("The cake is in the kitchen. Help yourself!")
            .child(
                styles::row()
                    .id("reactions")
                    .role(Role::List)
                    .aria_label("Reactions")
                    .max_h(px(54.))
                    .overflow_y_scroll()
                    .mt_1()
                    .gap(px(6.))
                    .flex_wrap()
                    .children(shown.into_iter().map(|symbol| {
                        let mine = self.chosen.contains(&symbol);
                        let others = match symbol.as_ref() {
                            "🎂" => 2,
                            "🙌" => 1,
                            _ => 0,
                        };
                        let count = others + usize::from(mine);
                        styles::row()
                            .id(symbol.clone())
                            .role(Role::ListItem)
                            .aria_label(format!("{symbol} {count}"))
                            .flex_none()
                            .h(px(24.))
                            .px_2()
                            .gap(px(6.))
                            .rounded_full()
                            .bg(colors.surface_1)
                            .border_1()
                            .border_color(if mine { colors.ink } else { colors.line_faint })
                            .child(reaction_symbol(&symbol))
                            .child(
                                div()
                                    .text_xs()
                                    .when(mine, |count| {
                                        count.font_weight(gpui::FontWeight::SEMIBOLD)
                                    })
                                    .child(count.to_string()),
                            )
                    })),
            )
    }

    fn option(&self, item: &ListItem, cx: &mut Context<Self>) -> AnyElement {
        let key = item
            .value
            .get::<SharedString>()
            .cloned()
            .unwrap_or_else(|| item.label.clone());
        let attrs = self.behavior.read(cx).attrs(&ListboxOption {
            key: key.clone(),
            props: item.clone(),
        });
        let active = attrs.active_descendant;
        let selected = if self.mode == Mode::Commands {
            active
        } else {
            self.chosen.contains(&key)
        };
        let hover = key.clone();
        let debug = key.clone();
        let label = item.label.clone();
        let body = match self.mode {
            Mode::Commands => command_row(&key, label, gpui_ui_sdk::platform::is_apple(cx)),
            Mode::Fruit => div()
                .when(selected, |row| row.font_weight(gpui::FontWeight::SEMIBOLD))
                .child(label),
            Mode::Emoji => styles::row()
                .w_full()
                .gap(px(10.))
                .child(div().w(px(20.)).child(reaction_symbol(&key)))
                .child(label)
                .when(selected, |row| {
                    row.child(div().ml_auto().child(styles::check_icon()))
                }),
        };
        let row = styles::row()
            .id(key.clone())
            .debug_selector(move || format!("listbox-{debug}"))
            .role(Role::ListBoxOption)
            .aria_label(item.label.clone())
            .aria_selected(selected)
            .when(active, |row| row.aria_active_descendant())
            .flex_none()
            .h(px(32.))
            .px_2()
            .rounded_md()
            .map(|row| styles::search_option(row, active))
            .child(body)
            .on_mouse_down(gpui::MouseButton::Left, |_, window, _| {
                window.prevent_default()
            })
            .on_mouse_move(
                cx.listener(move |view, event: &gpui::MouseMoveEvent, window, cx| {
                    if (view.mode == Mode::Fruit || !window.last_input_was_touch())
                        && view.highlighted.borrow().as_ref() != Some(&hover)
                    {
                        view.reveal = false;
                        view.behavior.update(cx, |behavior, cx| {
                            behavior.highlight(
                                Some(hover.clone()),
                                Some(InputEvent::MouseMove(event.clone())),
                                window,
                                cx,
                            )
                        });
                    }
                }),
            )
            .on_click(cx.listener(move |view, _, _, cx| view.choose(key.clone(), cx)));
        if !active || !self.reveal {
            return row.into_any_element();
        }
        // Commands live inside named groups. Their data indices exclude
        // headings, so reveal the mounted row using its measured bounds.
        let scroll = self.scroll.clone();
        let top_padding = px(if self.mode == Mode::Commands { 34. } else { 5. });
        div()
            .flex_none()
            .child(row)
            .on_children_prepainted(move |children, window, cx| {
                let Some(bounds) = children.first() else {
                    return;
                };
                let viewport = scroll.bounds();
                let dy = if bounds.top() < viewport.top() + top_padding {
                    viewport.top() + top_padding - bounds.top()
                } else {
                    (viewport.bottom() - px(5.) - bounds.bottom()).min(px(0.))
                };
                if dy != px(0.) {
                    let offset = scroll.offset();
                    scroll.set_offset(gpui::point(offset.x, offset.y + dy));
                    window.defer(cx, |window, _| window.refresh());
                }
            })
            .into_any_element()
    }

    fn results(&self, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        let colors = styles::colors();
        let visible = self.behavior.read(cx).items();
        styles::stack()
            .id("picker-results")
            .debug_selector(|| "picker-results".into())
            .role(Role::ListBox)
            .aria_label(self.mode.labels().2)
            .when(self.mode == Mode::Emoji, |list| {
                list.a11y_synthetic_children(|tree| tree.parent_node().set_multiselectable())
            })
            .gap(px(2.))
            .p(px(5.))
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .when(self.mode == Mode::Fruit, |list| {
                list.h(px(240.))
                    .rounded_md()
                    .bg(colors.surface_1)
                    .border_1()
                    .border_color(colors.line)
            })
            .when(self.mode != Mode::Fruit, |list| list.flex_1())
            .children(visible.iter().filter_map(|entry| {
                match entry {
                    ListEntry::Item(item) => Some(self.option(item, cx)),
                    ListEntry::Group { label, items } => Some(
                        div()
                            .id(label.clone())
                            .role(Role::Group)
                            .aria_label(label.clone())
                            .flex_none()
                            .child(
                                styles::hint()
                                    .h(px(28.))
                                    .px_2()
                                    .flex()
                                    .items_center()
                                    .text_xs()
                                    .child(label.clone()),
                            )
                            .children(items.iter().map(|item| self.option(item, cx)))
                            .into_any_element(),
                    ),
                    ListEntry::Separator => None,
                }
            }))
    }
}

fn focus_ring<T: Styled>(mut element: T) -> T {
    element
        .style()
        .refine(&styles::search_focus(Default::default()));
    element
}

impl Render for Picker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let (input_label, placeholder, _) = self.mode.labels();
        let apply_query = cx.weak_entity();
        let fruit = self.mode == Mode::Fruit;
        let commands = self.mode == Mode::Commands;
        let empty = self.behavior.read(cx).count() == 0;
        let focused = window.last_input_was_keyboard()
            && self
                .input
                .editor()
                .is_some_and(|editor| editor.read(cx).focus_handle(cx).is_focused(window));
        let input = Input::new()
            .controller(&self.input)
            .aria_label(input_label)
            .placeholder(placeholder)
            .w_full()
            .px_3()
            .py_2()
            .bg(colors.surface_1)
            .when(fruit, |input| {
                input
                    .rounded_md()
                    .border_1()
                    .border_color(colors.input_edge)
            })
            .when(!fruit, |input| {
                input
                    .border_b_1()
                    .border_color(colors.line_faint)
                    .h(px(if commands { 44. } else { 40. }))
            })
            .when(fruit && focused, focus_ring)
            .on_value_change(move |value, details, window, cx| {
                _ = apply_query.update(cx, |view, cx| {
                    view.query.replace(value.clone());
                    view.scroll.set_offset(Default::default());
                    view.reveal = false;
                    view.behavior.update(cx, |behavior, cx| {
                        behavior.r#move(ListMove::First, details.event.clone(), window, cx);
                    });
                    cx.notify();
                });
            });
        let panel = styles::stack()
            .id("search-picker")
            .role(Role::ComboBox)
            .aria_expanded(true)
            .aria_label(input_label)
            .gap_0()
            .when(fruit, |panel| panel.gap_2())
            .when(!fruit && focused, focus_ring)
            .when(!fruit, |panel| {
                panel
                    .h(px(if commands { 320. } else { 232. }))
                    .rounded_lg()
                    .overflow_hidden()
                    .border_1()
                    .border_color(colors.line)
                    .bg(colors.surface_1)
            })
            .on_key_down(cx.listener(|view, event: &gpui::KeyDownEvent, window, cx| {
                if window.default_prevented() {
                    return;
                }
                let active = view.highlighted.borrow().clone();
                if event.keystroke.key == "enter"
                    && let Some(key) = active
                {
                    view.choose(key, cx);
                    window.prevent_default();
                    cx.stop_propagation();
                } else if view
                    .behavior
                    .update(cx, |behavior, cx| behavior.keydown(event, window, cx))
                    .is_some()
                {
                    view.reveal = true;
                    cx.notify();
                    cx.stop_propagation();
                }
            }))
            .child(input)
            .when_else(
                empty && !fruit,
                |panel| {
                    panel.child(
                        styles::hint()
                            .flex()
                            .flex_1()
                            .items_center()
                            .justify_center()
                            .p_4()
                            .child(if commands {
                                "No commands match your search."
                            } else {
                                "No emoji match your search."
                            }),
                    )
                },
                |panel| panel.child(self.results(cx)),
            )
            .when(commands, |panel| panel.child(command_footer()));
        self.reveal = false;
        styles::stack()
            .text_size(px(14.))
            .when(!fruit, |root| root.px_1())
            .when(self.mode == Mode::Emoji, |root| root.child(self.message()))
            .child(panel)
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    picker(Mode::Fruit, window, cx)
}

pub(super) fn picker(mode: Mode, window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_keyed_state(mode.labels().2, cx, |_, cx| {
        let query = Rc::new(RefCell::new(SharedString::default()));
        let highlighted = Rc::new(RefCell::new(
            (mode == Mode::Commands).then(|| SharedString::from("new-note")),
        ));
        let items: ListData = match mode {
            Mode::Fruit => FRUITS
                .into_iter()
                .map(|fruit| ListItem::new(fruit, fruit).into())
                .collect(),
            Mode::Commands => COMMANDS
                .iter()
                .map(|(label, commands)| ListEntry::Group {
                    label: (*label).into(),
                    items: commands
                        .iter()
                        .map(|(value, label, keys)| item(value, label, keys))
                        .collect(),
                })
                .collect(),
            Mode::Emoji => EMOJI
                .iter()
                .map(|(value, label, keys)| item(value, label, keys).into())
                .collect(),
        };
        let rank = ListFilter::Rank(Rc::new(|item, query| {
            let query = query.trim().to_lowercase();
            let label = item.label.to_lowercase();
            if label.starts_with(&query) {
                return 3.;
            }
            if label
                .split_whitespace()
                .any(|word| word.starts_with(&query))
            {
                return 2.;
            }
            if item
                .keywords
                .iter()
                .any(|word| word.to_lowercase().starts_with(&query))
            {
                1.
            } else {
                0.
            }
        }));
        let read_query = query.clone();
        let behavior = create_listbox(
            mode.labels().2,
            ListboxBehaviorOptions {
                items: Some(Rc::new(move || items.clone())),
                query: Some(Rc::new(move || read_query.borrow().clone())),
                key: Rc::clone(&highlighted),
                focus: ListFocus::Virtual,
                filter: (mode == Mode::Emoji).then(|| Rc::new(move || rank.clone()) as _),
                ..Default::default()
            },
            cx,
        );
        cx.observe(&behavior, |_, _, cx| cx.notify()).detach();
        Picker {
            input: create_input_controller(),
            scroll: gpui::ScrollHandle::new(),
            reveal: false,
            behavior,
            query,
            highlighted,
            chosen: if mode == Mode::Emoji {
                vec!["🎂".into()]
            } else {
                Vec::new()
            },
            mode,
        }
    })
}

type Entry = (&'static str, &'static str, &'static [&'static str]);

fn item(value: &str, label: &str, words: &[&str]) -> ListItem {
    let mut item = ListItem::new(
        SharedString::from(value.to_owned()),
        SharedString::from(label.to_owned()),
    );
    item.keywords = words
        .iter()
        .map(|word| SharedString::from((*word).to_owned()))
        .collect();
    item
}

const EMOJI: &[Entry] = &[
    ("👍", "Thumbs Up", &["yes", "agree", "like"]),
    ("❤️", "Red Heart", &["love", "like"]),
    ("😍", "Heart Eyes", &["love", "wow"]),
    ("😂", "Tears of Joy", &["laugh", "funny"]),
    ("🎉", "Party Popper", &["celebrate", "hooray"]),
    ("🥳", "Partying Face", &["celebrate", "birthday"]),
    ("🎂", "Birthday Cake", &["party", "dessert"]),
    ("🍰", "Shortcake", &["cake", "dessert", "party"]),
    ("🧁", "Cupcake", &["cake", "dessert"]),
    ("🎈", "Balloon", &["party", "birthday"]),
    ("🙌", "Raised Hands", &["hooray", "thanks"]),
    ("👏", "Clapping Hands", &["bravo", "applause"]),
    ("🙏", "Folded Hands", &["thanks", "please"]),
    ("👀", "Eyes", &["look", "watching"]),
    ("🔥", "Fire", &["hot", "great"]),
    ("✨", "Sparkles", &["shiny", "new", "great"]),
    ("🚀", "Rocket", &["launch", "fast", "ship"]),
    ("☕", "Hot Drink", &["coffee", "tea", "break"]),
    ("🍕", "Pizza", &["lunch", "food"]),
    ("🌮", "Taco", &["lunch", "food"]),
    ("🤔", "Thinking Face", &["hmm", "question"]),
    ("😴", "Sleeping Face", &["tired", "zzz"]),
    ("💯", "Hundred Points", &["perfect", "agree"]),
    ("✅", "Check Mark", &["done", "yes"]),
];
const COMMANDS: &[(&str, &[Entry])] = &[
    (
        "Create",
        &[
            ("new-note", "New Note", &["add", "write", "page"]),
            ("new-folder", "New Folder", &["add", "group"]),
            ("new-reminder", "New Reminder", &["add", "alarm", "later"]),
        ],
    ),
    (
        "Go To",
        &[
            ("home", "Home", &[]),
            ("inbox", "Inbox", &["messages", "unread"]),
            ("calendar", "Calendar", &["schedule", "today"]),
            ("trash", "Trash", &["deleted", "bin"]),
        ],
    ),
    (
        "Settings",
        &[
            ("theme", "Switch Theme", &["dark", "light", "appearance"]),
            (
                "notifications",
                "Notifications",
                &["alerts", "sounds", "mute"],
            ),
            ("shortcuts", "Keyboard Shortcuts", &["keys", "help"]),
            ("sign-out", "Sign Out", &["log out", "leave"]),
        ],
    ),
];

// The bundled fonts lack several emoji. Keep the Unicode keys and accessible
// counts, and use the same line artwork for choices and reactions.
fn reaction_symbol(symbol: &str) -> gpui::AnyElement {
    let path = match symbol {
        "👍" => "M3 10h4v11H3zM7 11l4-5 1-4q4 0 2 7h5q3 0 2 4l-2 7q0 1-3 1H7",
        "❤️" => "M12 21 4 13C-2 6 6 0 12 7 18 0 26 6 20 13Z",
        "😍" => {
            "M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0M8 12l-3-3q0-3 3-1 3-2 3 1zM16 12l-3-3q0-3 3-1 3-2 3 1zM8 15h8q-4 7-8 0z"
        }
        "😂" => {
            "M21 11q0-9-9-9T3 11m2 7q2 4 7 4t7-4M6 10q2-4 4 0m4 0q2-4 4 0M7 13h10q-5 10-10 0ZM3 12q-5 5 0 5 4 0 0-5zM21 12q-4 5 0 5 5 0 0-5z"
        }
        "🎉" => "M3 21 7 8l9 9ZM6 12l6 6M11 7q4-2 2-5M17 13q2-4 5-2M16 8l4-4M6 3h1M20 17h1",
        "🥳" => {
            "M5 9 8 2l6 5zM15 6q7 2 7 8a9 9 0 0 1-18 0q0-3 1-5M8 12l2-2 2 2m2 0 2-2 2 2M10 16q3 4 6 0l6-1M17 3l1-2M21 5h2"
        }
        "🎂" => {
            "M3 14h18v7H3zM3 16q3 4 6 0 3 4 6 0 3 4 6 0M6 14v-4m6 4v-4m6 4v-4M6 7V5m6 2V3m6 4V5"
        }
        "🍰" => "M3 12 16 5l5 7v8H3zM3 12h18M3 16h18M16 5l1-3M15 5q-3-4-4 0",
        "🧁" => {
            "M5 14h14l-2 7H7zM10 16l1 3m3-3-1 3M5 14q-5-4 2-6-1-4 5-5-1 3 4 4 3 1 3 3 4 2 0 4"
        }
        "🎈" => "M20 9q0 7-8 8-8-1-8-8a8 7 0 1 1 16 0zM9 5q-3 1-3 4m6 8-2 2h4l-2-2m0 2q-3 2 1 4",
        "🙌" => {
            "M3 20v-5l-1-5 2-1 2 4V7h2v6l2-2 2 2-3 5v2zM21 20v-5l1-5-2-1-2 4V7h-2v6l-2-2-2 2 3 5v2zM8 4 7 2m5 3V2m4 2 1-2"
        }
        "👏" => {
            "M6 21 3 17l1-5 2 1 1 3 7-8 2 1-4 6 5-4 2 2-6 7-4 2zM8 10l4-6 2 1-2 4M4 9 2 7m6-1V3m11 3 2-3m0 7 2-1"
        }
        "🙏" => {
            "M4 21l-2-4 4-3 4-10q1-2 2 0v13l-4 4zM20 21l2-4-4-3-4-10q-1-2-2 0v13l4 4zM5 15l3 4m11-4-3 4"
        }
        "👀" => {
            "M10 12a4 8 0 1 1-8 0 4 8 0 1 1 8 0M22 12a4 8 0 1 1-8 0 4 8 0 1 1 8 0M5 11v3M17 11v3"
        }
        "🔥" => "M12 2q5 4 4 9 2-1 3-3 6 14-7 14Q1 22 5 11l2 3q4-5 5-12zM12 14q6 8 0 8-6 0 0-8z",
        "✨" => {
            "M10 3q0 7 7 7-7 0-7 7 0-7-7-7 7 0 7-7zM19 13q0 4 4 4-4 0-4 4 0-4-4-4 4 0 4-4zM19 2v4m-2-2h4"
        }
        "🚀" => {
            "M7 13Q11 3 21 3q0 10-10 14zM8 10H4L2 14l5-1M14 16v4l-4 2 1-5M6 17l-3 4M17 9a2 2 0 1 1-4 0 2 2 0 1 1 4 0"
        }
        "☕" => {
            "M3 10h14v4q0 5-7 5t-7-5zM17 11h3q4 0 1 4h-4M2 21h18M7 7q-2-1 0-3m4 3q-2-2 0-5m4 5q-2-1 0-3"
        }
        "🍕" => "M3 4q10-2 18 7L7 22zM4 8q8-2 14 6M8 10h1m3 3h1m-4 4h1",
        "🌮" => {
            "M2 18q0-12 11-12 8 0 9 10l-9 4H3zM3 17q6-10 14-1m-11-4 2-2 2 1 2-2 2 1 2-1 3 3m-11 4h1m3 0h1"
        }
        "🤔" => {
            "M5 18a10 10 0 1 1 14 2M6 9l4-2m4 2h4M8 11v1m8-1v1M9 15l6-1M5 22v-3l3-2 3 2 5-1q3 0 2 2l-4 2z"
        }
        "😴" => {
            "M16 5a9 9 0 1 0 5 8M5 10q2 3 4 0m3 0q2 3 4 0M13 16a2 2 0 1 1-4 0 2 2 0 1 1 4 0M17 2h5l-5 5h5"
        }
        "💯" => {
            "M2 7l3-2v9M3 14h4M9 8q0-3 2-3t2 3v3q0 3-2 3t-2-3zM16 8q0-3 2-3t2 3v3q0 3-2 3t-2-3zM3 18l18-1M6 21l15-1"
        }
        "✅" => "M5 3h14q2 0 2 2v14q0 2-2 2H5q-2 0-2-2V5q0-2 2-2zM7 12l3 3 7-7",
        _ => return gpui::SharedString::from(symbol.to_owned()).into_any_element(),
    };
    styles::Icon(path, 17.).into_any_element()
}

// Command artwork and labels adapted from UI SDK's listbox-commands example (Apache-2.0).
fn command_row(key: &str, label: SharedString, apple: bool) -> gpui::Div {
    use gpui_ui_sdk::platform::{ShortcutPlatform, format_shortcut};

    let (path, shortcut) = match key {
        "new-note" => ("M5 2h9l5 5v15H5Zm9 0v6h5M12 11v7m-3.5-3.5h7", Some("mod+n")),
        "new-folder" => (
            "M2 6a2 2 0 0 1 2-2h5l3 3h8a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2Zm10 4v7m-3.5-3.5h7",
            Some("mod+shift+n"),
        ),
        "new-reminder" => (
            "M12 3a5 5 0 0 0-5 5v4l-2 4h13l-2-4V9m-6 10a2 2 0 0 0 4 0m4-17v6m-3-3h6",
            None,
        ),
        "home" => ("M3 10 12 3l9 7v11h-6v-7H9v7H3Z", Some("mod+1")),
        "inbox" => ("M3 13 6 4h12l3 9v7H3Zm0 0h5l2 3h4l2-3h5", Some("mod+2")),
        "calendar" => (
            "M3 5h18v16H3Zm0 5h18M8 3v4m8-4v4M8 15h2m4 0h2",
            Some("mod+3"),
        ),
        "trash" => ("M4 6h16M9 6V3h6v3M6 6l1 15h10l1-15M10 10v7m4-7v7", None),
        "theme" => (
            "M18 13a7 7 0 0 1-7-8 8 8 0 1 0 9 10m-2-13v5m-2.5-2.5h5",
            None,
        ),
        "notifications" => (
            "M18 8a6 6 0 0 0-12 0v4l-2 4h16l-2-4Zm-8 12a2 2 0 0 0 4 0",
            None,
        ),
        "shortcuts" => (
            "M2 5h20v14H2Zm4 4h1m3 0h1m3 0h1m3 0h1M6 13h1m3 0h1m3 0h1m3 0h1m-9 3h5",
            Some("mod+/"),
        ),
        "sign-out" => ("M10 3H4v18h6m4-14 5 5-5 5m-5-5h10", None),
        _ => return div().child(label),
    };
    let colors = styles::colors();
    let platform = if apple {
        ShortcutPlatform::Apple
    } else {
        ShortcutPlatform::Other
    };
    styles::row()
        .w_full()
        .min_w_0()
        .gap(px(10.))
        .child(
            div()
                .text_color(colors.muted)
                .child(styles::Icon(path, 16.)),
        )
        .child(div().flex_1().min_w_0().truncate().child(label))
        .when_some(shortcut, |row, keys| {
            row.child(
                styles::hint()
                    .flex_none()
                    .text_size(px(12.))
                    .child(format_shortcut(keys, platform)),
            )
        })
}

fn command_footer() -> gpui::Div {
    let colors = styles::colors();
    let key = |path| {
        div()
            .size(px(20.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(5.))
            .bg(colors.tint)
            .border_1()
            .border_color(colors.line_faint)
            .text_color(colors.ink)
            .child(styles::Icon(path, 11.))
    };
    styles::row()
        .h(px(36.))
        .flex_none()
        .px_4()
        .gap_4()
        .border_t_1()
        .border_color(colors.line_faint)
        .text_size(px(12.))
        .text_color(colors.muted)
        .child(
            styles::row()
                .gap_1()
                .child(key("M12 19V5m-5 5 5-5 5 5"))
                .child(key("M12 5v14m-5-5 5 5 5-5"))
                .child("Move"),
        )
        .child(
            styles::row()
                .gap_1()
                .child(key("M20 7v2a4 4 0 0 1-4 4H5m4-4-4 4 4 4"))
                .child("Run"),
        )
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;

    #[gpui::test]
    fn command_keyword_search_runs_the_highlighted_command(cx: &mut TestAppContext) {
        let view = crate::tests::mount("behaviors/listbox-commands", cx);
        crate::tests::press("tab d a r k", view);
        let options = crate::tests::nodes("ListBoxOption", view);
        assert_eq!(options.len(), 1);
        assert_eq!(options[0]["label"], "Switch Theme");
        crate::tests::press("enter", view);
        assert_eq!(crate::shared::LOGGED.take(), ["Ran Switch Theme"]);
    }
}
