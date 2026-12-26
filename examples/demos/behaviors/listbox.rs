// Adapted from UI SDK's Create Listbox example (Apache-2.0).
use std::{cell::RefCell, rc::Rc};

use gpui::{
    AnyElement, App, Context, Entity, Render, Role, SharedString, Window, div, prelude::*, px,
};
use gpui_ui_sdk::{
    input::Input,
    lists::{
        ListData, ListEntry, ListFilter, ListFocus, ListItem, ListMove, ListboxBehavior,
        ListboxBehaviorOptions, create_listbox,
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

struct FruitPicker {
    behavior: Entity<ListboxBehavior>,
    query: Rc<RefCell<SharedString>>,
    highlighted: Rc<RefCell<Option<SharedString>>>,
    chosen: Vec<SharedString>,
    mode: Mode,
}

impl FruitPicker {
    fn choose(&mut self, key: SharedString, cx: &mut Context<Self>) {
        match self.mode {
            Mode::Fruit => {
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

    fn option(&self, item: &ListItem, cx: &mut Context<Self>) -> AnyElement {
        let colors = crate::shared::styles::colors();
        let label = item.label.clone();
        let key = item
            .value
            .get::<SharedString>()
            .cloned()
            .unwrap_or_else(|| label.clone());
        let choose = key.clone();
        let active = self.highlighted.borrow().as_ref() == Some(&key);
        let selected = self.chosen.contains(&key);
        div()
            .id(key.clone())
            .role(Role::ListBoxOption)
            .aria_label(label.clone())
            .aria_selected(selected)
            .cursor_pointer()
            .px_2()
            .py_1()
            .rounded_md()
            .bg(if active {
                colors.surface_2
            } else {
                colors.paper
            })
            .child(if self.mode == Mode::Emoji {
                format!("{key} {label}").into()
            } else {
                label
            })
            .on_click(cx.listener(move |view, _, _, cx| view.choose(choose.clone(), cx)))
            .into_any_element()
    }
}

impl Render for FruitPicker {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = crate::shared::styles::colors();
        let visible = self.behavior.read(cx).items();
        let apply_query = cx.weak_entity();
        let query = self.query.clone();
        let (input_label, placeholder, list_label) = self.mode.labels();
        div()
            .id("fruit-picker")
            .flex()
            .flex_col()
            .gap_2()
            .w(px(if self.mode == Mode::Fruit { 224. } else { 304. }))
            .when(self.mode == Mode::Emoji, |root| {
                let mut shown = vec![SharedString::from("🎂"), SharedString::from("🙌")];
                for value in &self.chosen {
                    if !shown.contains(value) {
                        shown.push(value.clone());
                    }
                }
                root.child(div().child("Maya"))
                    .child(
                        div()
                            .text_sm()
                            .child("The cake is in the kitchen. Help yourself!"),
                    )
                    .child(
                        div()
                            .id("reactions")
                            .role(Role::List)
                            .aria_label("Reactions")
                            .flex()
                            .gap_2()
                            .children(shown.into_iter().map(|emoji| {
                                let other = match emoji.as_ref() {
                                    "🎂" => 2,
                                    "🙌" => 1,
                                    _ => 0,
                                };
                                div().child(format!(
                                    "{emoji} {}",
                                    other + usize::from(self.chosen.contains(&emoji))
                                ))
                            })),
                    )
            })
            .on_key_down(cx.listener(|view, event: &gpui::KeyDownEvent, window, cx| {
                if window.default_prevented() || event.keystroke.modifiers.modified() {
                    return;
                }
                let fruit = view.highlighted.borrow().clone();
                if event.keystroke.key == "enter"
                    && let Some(fruit) = fruit
                {
                    view.choose(fruit, cx);
                    window.prevent_default();
                } else {
                    view.behavior
                        .update(cx, |behavior, cx| behavior.keydown(event, window, cx));
                }
            }))
            .child(
                Input::new()
                    .aria_label(input_label)
                    .placeholder(placeholder)
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .border_1()
                    .border_color(colors.line)
                    .on_value_change(move |value, details, window, cx| {
                        *query.borrow_mut() = value.clone();
                        _ = apply_query.update(cx, |view, cx| {
                            view.behavior.update(cx, |behavior, cx| {
                                behavior.r#move(ListMove::First, details.event.clone(), window, cx);
                            });
                            cx.notify();
                        });
                    }),
            )
            .child(
                div()
                    .id("fruit-list")
                    .role(Role::ListBox)
                    .aria_label(list_label)
                    .flex()
                    .flex_col()
                    .gap_1()
                    .children(visible.iter().filter_map(|entry| {
                        match entry {
                            ListEntry::Item(item) => Some(self.option(item, cx)),
                            ListEntry::Group { label, items } => Some(
                                div()
                                    .id(label.clone())
                                    .role(Role::Group)
                                    .aria_label(label.clone())
                                    .child(div().text_xs().child(label.clone()))
                                    .children(items.iter().map(|item| self.option(item, cx)))
                                    .into_any_element(),
                            ),
                            ListEntry::Separator => None,
                        }
                    }))
                    .when(self.mode != Mode::Fruit, |list| {
                        list.max_h(px(285.)).overflow_y_scroll()
                    })
                    .when(visible.is_empty() && self.mode != Mode::Fruit, |list| {
                        list.child(if self.mode == Mode::Commands {
                            "No commands match your search."
                        } else {
                            "No emoji match your search."
                        })
                    }),
            )
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    picker(Mode::Fruit, window, cx)
}

pub(super) fn picker(mode: Mode, window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_keyed_state(mode.labels().2, cx, |_, cx| {
        let query = Rc::new(RefCell::new(SharedString::default()));
        let highlighted = Rc::default();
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
        FruitPicker {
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
