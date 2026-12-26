//! Per-slot dependency regressions adapted from the pinned `selects.test.ts`.

use super::*;
use gpui::{App, Context, IntoElement, SharedString, TestAppContext, Window};
use serde_json::{Value, json};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

#[derive(Clone, PartialEq)]
struct State {
    highlighted: Option<&'static str>,
    checked: Value,
    selected: Vec<&'static str>,
}

struct Fixture;

#[derive(Clone)]
struct Watch {
    id: &'static str,
    keys: Vec<&'static str>,
}

impl Primitive for Fixture {
    const NAME: &'static str = "selects-fixture";
    type Options = ();
    type State = State;
    type Key = &'static str;

    fn state(_: &()) -> State {
        State {
            highlighted: Some("apple"),
            checked: json!({"sort:name": true, "sort:date": false}),
            selected: vec!["apple"],
        }
    }

    fn setup(_: &PrimitiveContext<Self>) -> Self {
        Self
    }

    fn slots() -> SlotFactory<Self> {
        SlotFactory::default()
            .slot(
                SlotDefinition::new("highlight", |s: &State, p: &PartContext<Fixture, Watch>| {
                    s.highlighted.is_some_and(|key| p.props.keys.contains(&key))
                })
                .key(|p| p.id.into())
                .selects(selects(
                    "highlighted",
                    "highlighted",
                    |p| p.props.keys.iter().map(|key| (*key).into()).collect(),
                    |s| json!(s.highlighted),
                )),
            )
            .slot(
                SlotDefinition::new("check", |s: &State, p: &PartContext<Fixture, Watch>| {
                    p.props
                        .keys
                        .iter()
                        .filter(|key| s.checked[**key] == true)
                        .count()
                })
                .key(|p| p.id.into())
                .selects(selects(
                    "checked",
                    "checked",
                    |p| p.props.keys.iter().map(|key| (*key).into()).collect(),
                    |s| s.checked.clone(),
                )),
            )
            .slot(
                SlotDefinition::new("selected", |s: &State, p: &PartContext<Fixture, Watch>| {
                    p.props.keys.iter().any(|key| s.selected.contains(key))
                })
                .key(|p| p.id.into())
                .selects(selects(
                    "selected",
                    "selected",
                    |p| p.props.keys.iter().map(|key| (*key).into()).collect(),
                    |s| json!(s.selected),
                )),
            )
    }
}

type Log = Rc<RefCell<Vec<&'static str>>>;

fn listen<S: 'static>(
    instance: &Rc<PrimitiveInstance<Fixture>>,
    slot: &'static str,
    id: &'static str,
    keys: &[&'static str],
    log: &Log,
    cx: &mut App,
) -> Subscription {
    let builtin = instance
        .part::<Watch, S>(
            slot,
            BaseSlotProps::default(),
            Rc::new(Watch {
                id,
                keys: keys.to_vec(),
            }),
            cx,
        )
        .unwrap();
    let log = log.clone();
    subscribe(&builtin, move |_| log.borrow_mut().push(id))
}

fn verify(log: &Log, expected: &[&str]) {
    let mut actual = log.take();
    actual.sort_unstable();
    assert_eq!(actual, expected);
}

#[gpui::test]
fn a_reader_added_by_one_key_can_hear_the_next_key_of_the_same_write(cx: &mut TestAppContext) {
    let instance = define_primitive::<Fixture>().create("two-fields", ());
    cx.update(|cx| {
        let part = |slot, id, cx: &mut App| {
            instance
                .part::<Watch, bool>(
                    slot,
                    BaseSlotProps::default(),
                    Rc::new(Watch {
                        id,
                        keys: vec!["apple"],
                    }),
                    cx,
                )
                .unwrap()
        };
        let first = part("highlight", "first", cx);
        let second = part("selected", "second", cx);
        let log = Log::default();
        let joined = RefCell::new(None);
        let _first = subscribe(&first, {
            let log = log.clone();
            move |_| {
                // The general callback for the other field precedes keyed delivery.
                if log.borrow().is_empty() {
                    log.borrow_mut().push("general");
                    return;
                }
                log.borrow_mut().push("highlight");
                let log = log.clone();
                joined.replace(Some(subscribe(&second, move |_| {
                    log.borrow_mut().push("selected")
                })));
            }
        });
        instance
            .store()
            .update(vec!["highlighted", "selected"], false, |state| {
                state.highlighted = None;
                state.selected.clear();
            });
        assert_eq!(log.take(), ["general", "highlight", "selected"]);
    });
}

#[gpui::test]
fn selects_highlight_cascades_to_old_new_and_null_keys_only(cx: &mut TestAppContext) {
    let instance = define_primitive::<Fixture>().create("highlight", ());
    cx.update(|cx| {
        let log = Log::default();
        let _parts = [
            ("apple", &["apple", "null"][..]),
            ("banana", &["banana", "null"]),
            ("grape", &["grape", "null"]),
        ]
        .map(|(id, keys)| listen::<bool>(&instance, "highlight", id, keys, &log, cx));
        let _whole = instance.subscribe({
            let log = log.clone();
            move || log.borrow_mut().push("unfiltered")
        });
        let choose = |key| {
            instance
                .store()
                .update(vec!["highlighted"], false, |state| state.highlighted = key);
        };
        choose(Some("banana"));
        verify(&log, &["apple", "banana", "unfiltered"]);
        choose(Some("unmounted"));
        verify(&log, &["banana", "unfiltered"]);
        choose(None);
        verify(&log, &["apple", "banana", "grape", "unfiltered"]);
        choose(None);
        verify(&log, &[]);
        // "selected" isn't narrowed by the highlight slot. Each part hears
        // the general update once, without a second notification for null.
        instance
            .store()
            .update(vec!["highlighted", "selected"], false, |state| {
                state.selected.push("banana");
            });
        verify(&log, &["apple", "banana", "grape", "unfiltered"]);
    });
}

#[gpui::test]
fn selects_record_updates_reach_only_the_changed_item_indicator_and_group(cx: &mut TestAppContext) {
    let instance = define_primitive::<Fixture>().create("checked", ());
    cx.update(|cx| {
        let log = Log::default();
        let _parts = [
            ("sidebar-item", &["sidebar"][..]),
            ("sidebar-indicator", &["sidebar"]),
            ("sort-group", &["sort:name", "sort:date"]),
            ("name-item", &["sort:name"]),
            ("name-indicator", &["sort:name"]),
            ("date-item", &["sort:date"]),
            ("date-indicator", &["sort:date"]),
            ("other-group", &["order:name"]),
        ]
        .map(|(id, keys)| listen::<usize>(&instance, "check", id, keys, &log, cx));
        let change = |key, value| {
            instance
                .store()
                .update(vec!["checked"], false, |state| state.checked[key] = value);
        };
        change("sidebar", json!(true));
        verify(&log, &["sidebar-indicator", "sidebar-item"]);
        change("sidebar", json!(false));
        verify(&log, &["sidebar-indicator", "sidebar-item"]);
        let late = listen::<usize>(&instance, "check", "rulers-item", &["rulers"], &log, cx);
        change("rulers", json!(true));
        verify(&log, &["rulers-item"]);
        drop(late);
        change("rulers", json!(false));
        verify(&log, &[]);
        instance.store().update(vec!["checked"], false, |state| {
            state.checked["sort:name"] = json!(false);
            state.checked["sort:date"] = json!(true);
        });
        // A part subscribed to two record entries can receive two raw notifications
        // in GPUI's kernel. They represent one distinct affected part.
        let mut affected = log.take();
        affected.sort_unstable();
        affected.dedup();
        assert_eq!(
            affected,
            [
                "date-indicator",
                "date-item",
                "name-indicator",
                "name-item",
                "sort-group"
            ]
        );
    });
}

#[gpui::test]
fn selects_array_edits_notify_only_the_added_or_removed_key(cx: &mut TestAppContext) {
    let instance = define_primitive::<Fixture>().create("selected", ());
    cx.update(|cx| {
        let log = Log::default();
        let _parts = ["apple", "banana", "grape"]
            .map(|id| listen::<bool>(&instance, "selected", id, &[id], &log, cx));
        instance.store().update(vec!["selected"], false, |state| {
            state.selected.push("banana")
        });
        verify(&log, &["banana"]);
        instance.store().update(vec!["selected"], false, |state| {
            state.selected.remove(0);
        });
        verify(&log, &["apple"]);
    });
}

struct Empty;

impl gpui::Render for Empty {
    fn render(&mut self, _: &mut gpui::Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
        gpui::Empty
    }
}

#[gpui::test]
fn data_list_retains_its_filtered_listing_when_native_rows_join_and_leave(cx: &mut TestAppContext) {
    use crate::lists::{
        ListData, ListEntry, ListFilter, ListFocus, ListItem, ListboxBehavior,
        ListboxBehaviorOptions, ListboxOption, create_listbox,
    };

    let (_, cx) = cx.add_window_view(|_, _| Empty);
    let data: ListData = ["apple", "banana", "grape"]
        .map(|key| ListEntry::from(ListItem::new(key, key)))
        .into();
    let checks = Rc::new(Cell::new(0));
    let key = Rc::new(RefCell::new(Some(SharedString::from("apple"))));
    let query = Rc::new(RefCell::new(SharedString::from("a")));
    let list = cx.update(|_, cx| {
        let checks = checks.clone();
        let query = query.clone();
        let filter = ListFilter::Custom(Rc::new(move |item, query| {
            checks.set(checks.get() + 1);
            item.label.contains(query)
        }));
        create_listbox(
            "produce",
            ListboxBehaviorOptions {
                key,
                focus: ListFocus::Virtual,
                items: Some(Rc::new(move || data.clone())),
                filter: Some(Rc::new(move || filter.clone())),
                query: Some(Rc::new(move || query.borrow().clone())),
                ..Default::default()
            },
            cx,
        )
    });
    cx.update(|window, cx| {
        list.update(cx, |list, cx| {
            let bind_row = |list: &mut ListboxBehavior,
                            key: &'static str,
                            window: &mut Window,
                            cx: &mut Context<ListboxBehavior>| {
                let focus = cx.focus_handle();
                list.bind(
                    ListboxOption {
                        key: key.into(),
                        props: ListItem::new(key, key),
                    },
                    focus,
                    window,
                    cx,
                );
            };
            bind_row(list, "apple", window, cx);
            bind_row(list, "banana", window, cx);
            let initial = list.items();
            let initial_rows = list.visible_rows();
            assert_eq!(checks.get(), 3);
            bind_row(list, "grape", window, cx);
            list.unbind("apple", window, cx);
            list.highlight(Some("banana".into()), None, window, cx);
            let current = list.items();
            assert!(Rc::ptr_eq(&initial, &current));
            assert!(Rc::ptr_eq(&initial_rows, &list.visible_rows()));
            assert_eq!(current.len(), 3);
            assert_eq!(checks.get(), 3);

            *query.borrow_mut() = "ban".into();
            assert_eq!(list.count(), 1);
            assert_eq!(checks.get(), 6);
            assert_eq!(list.count(), 1);
            assert_eq!(checks.get(), 6);
        });
    });
}
