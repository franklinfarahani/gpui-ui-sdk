use super::*;
use gpui::{
    App, AppContext, ClickEvent, Context, EventEmitter, FocusHandle, Focusable, IntoElement,
    KeyDownEvent, KeyUpEvent, Keystroke, ParentElement, Render, StatefulInteractiveElement,
    TestAppContext, Window,
    accesskit::{Role, Toggled},
};
use std::{cell::RefCell, rc::Rc, time::Duration};

#[derive(Clone, PartialEq)]
struct State {
    checked: bool,
    live_position: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Key {
    Checked,
    Position,
}

fn store() -> Store<State, Key> {
    Store::new(
        State {
            checked: false,
            live_position: 0,
        },
        [Key::Position],
    )
}

fn details() -> EventDetails<ChangeReason> {
    EventDetails {
        reason: ChangeReason::Press,
        event: None,
        source: ChangeSource::Keyboard,
    }
}

fn change(store: Store<State, Key>) -> Change<State, Key, bool> {
    Change::new(
        store,
        Key::Checked,
        |s| &s.checked,
        |s, value| s.checked = value,
    )
}

#[test]
fn veto_controlled_reply_and_commit_are_distinct() {
    let value_store = store();
    let value = change(value_store.clone());
    assert!(!value.request(true, details(), |_, details| details.cancel()));
    assert!(!value.get());
    value.sync(Some(false));
    let model_writes = Rc::new(RefCell::new(Vec::new()));
    let _subscription = value_store.subscribe({
        let model_writes = model_writes.clone();
        move |update| model_writes.borrow_mut().push(update.delivered)
    });
    assert!(value.request(true, details(), |proposal, event| {
        assert!(*proposal);
        assert_eq!(event.interaction.source, ChangeSource::Keyboard);
        assert!(!value.get());
    }));
    assert!(model_writes.borrow().is_empty());
    assert_eq!(value.sync(Some(false)), None);
    value.commit_value(&true, details(), |committed, details| {
        assert!(*committed);
        assert_eq!(details.reason, ChangeReason::Press);
        assert_eq!(details.source, ChangeSource::Keyboard);
        assert!(!value.get());
    });
    assert!(!value.get());
    assert_eq!(value.sync(Some(true)), Some(ChangeSource::Keyboard));
    assert!(value.get());
    assert_eq!(&*model_writes.borrow(), &[true]);
    assert!(!value.request(true, details(), |_, _| panic!("unchanged proposal")));
    value.commit(details(), |value, details| {
        assert!(*value);
        assert_eq!(details.source, ChangeSource::Keyboard);
    });
    value.sync(None);
    assert!(value.request(false, details(), |_, _| {}));
    assert!(!value.get());
}

#[test]
fn commit_carries_the_drag_handle_event_and_origin() {
    let channel = Change::new(
        store(),
        Key::Position,
        |s| &s.live_position,
        |s, value| s.live_position = value,
    );
    let mut commits = Vec::new();
    channel.commit_value(
        &30,
        EventDetails {
            reason: (ChangeReason::Drag, "outer"),
            source: ChangeSource::Mouse,
            event: None::<()>,
        },
        |value, details| {
            commits.push((*value, details.reason, details.source, details.event));
        },
    );
    assert_eq!(
        commits,
        [(30, (ChangeReason::Drag, "outer"), ChangeSource::Mouse, None)]
    );
}

#[test]
fn event_and_cascade_sources_follow_the_shared_reason_rules() {
    let keyboard = Cause::from_interaction(&details());
    assert_eq!(
        ChangeReason::ParentClose.source(None, keyboard),
        ChangeSource::Keyboard
    );
    assert_eq!(
        ChangeReason::Imperative.source(None, keyboard),
        ChangeSource::Programmatic
    );
    assert_eq!(
        ChangeReason::Press.source(Some(ChangeSource::Mouse), keyboard),
        ChangeSource::Mouse
    );
    let agent = Cause {
        source: Some(ChangeSource::Agent),
        acting_for: Some(ChangeSource::Virtual),
    };
    assert_eq!(
        ChangeReason::Reset.source(None, agent),
        ChangeSource::Virtual
    );
    assert!(ChangeReason::EscapeKey.is_dismissal());
    assert_eq!(ChangeReason::EscapeKey.as_str(), "escape-key");
}

#[test]
fn reentrant_proposals_use_the_last_value() {
    let store = Store::new(0, []);
    let number = Change::new(store, "value", |value| value, |held, value| *held = value);
    assert!(number.request(10, details(), |_, _| {
        assert!(!number.request(10, details(), |_, _| panic!("duplicate")));
        assert!(number.request(5, details(), |_, _| {}));
    }));
    assert_eq!(number.get(), 5);
    assert!(number.request(10, details(), |_, _| {
        assert!(!number.request(5, details(), |_, _| panic!("held value")));
    }));
    assert_eq!(number.get(), 5);
}

#[test]
fn change_and_commit_callbacks_carry_the_interaction_source() {
    let model = store();
    let checked = change(model.clone());
    let position = Change::new(
        model.clone(),
        Key::Position,
        |state| &state.live_position,
        |state, value| state.live_position = value,
    );
    let set_position = |value| {
        let reason = ChangeReason::Press;
        assert!(position.request(
            value,
            EventDetails::<_, ()> {
                reason,
                event: None,
                source: reason.source(None, Cause::default()),
            },
            |_, details| assert_eq!(details.interaction.source, ChangeSource::Keyboard),
        ));
    };
    assert!(checked.request(true, details(), |_, _| {
        set_position(5);
        assert!(!checked.get());
    }));
    assert!(checked.get());
    assert_eq!(position.get(), 5);
    checked.commit(details(), |value, _| {
        assert!(*value);
        set_position(10);
    });
    assert_eq!(position.get(), 10);
    assert_eq!(Cause::current(), Cause::default());
}

#[test]
fn writes_during_view_reads_leave_preview_values_out_of_held_state() {
    let store = store();
    let preview = State {
        checked: true,
        live_position: 2,
    };
    let _listener = store.subscribe(|update| {
        assert!(!update.previous.checked);
        assert_eq!(update.previous.live_position, 0);
    });
    store.view(preview, || {
        assert_eq!(store.get().live_position, 2);
        assert!(store.update(vec![Key::Checked], false, |state| state.checked = true));
        assert_eq!(store.get().live_position, 2);
        store.view(store.held(), || assert_eq!(store.get().live_position, 0));
        assert_eq!(store.get().live_position, 2);
    });
    assert!(store.get().checked);
    assert_eq!(store.get().live_position, 0);
}

#[test]
fn live_changes_reach_selectors_without_invalidating_full_render() {
    let store = store();
    let calls = Rc::new(RefCell::new(Vec::new()));
    let _live = store.select(|s| s.live_position, {
        let calls = calls.clone();
        move |value| {
            assert_eq!(*value, 1);
            calls.borrow_mut().push("live");
        }
    });
    let _checked_part = store.subscribe_skipping(vec![Key::Position], {
        let calls = calls.clone();
        move |_| calls.borrow_mut().push("checked part")
    });
    let _position_part = store.subscribe_skipping(vec![Key::Checked], {
        let calls = calls.clone();
        move |_| calls.borrow_mut().push("position part")
    });
    let _component = store.subscribe({
        let calls = calls.clone();
        move |update| {
            assert_eq!(update.live_only, update.changed == [Key::Position]);
            calls.borrow_mut().push("component");
        }
    });
    assert!(store.update(vec![Key::Position], false, |s| s.live_position = 1));
    assert_eq!(&*calls.borrow(), &["component", "position part", "live"]);
    assert_eq!(store.renders(), 0);
    assert_eq!(store.writes(), 1);
    assert!(store.update(vec![Key::Checked], true, |s| s.checked = true));
    assert_eq!(store.renders(), 1);
    assert_eq!(store.writes(), 1);
    assert!(!store.update(vec![Key::Checked], false, |s| s.checked = true));
    assert_eq!(
        &*calls.borrow(),
        &[
            "component",
            "position part",
            "live",
            "component",
            "checked part"
        ]
    );
}

#[test]
fn history_keeps_keyed_edits_and_the_typing_draft() {
    let mut history = InputHistory::default();
    let entries = [(1, "first"), (2, "second")];
    history.follow(&entries, |entry| entry.0);
    assert!(!history.step(HistoryDirection::Up, (0, "draft"), |_| false));
    assert!(
        history.step(HistoryDirection::Up, (0, "draft"), |entry| *entry
            == (2, "second"))
    );
    assert!(
        history.step(HistoryDirection::Up, (2, "edited"), |entry| *entry
            == (1, "first"))
    );
    history.follow(&[(1, "first"), (2, "different"), (3, "new")], |entry| {
        entry.0
    });
    assert!(
        history.step(HistoryDirection::Down, (1, "first"), |entry| *entry
            == (2, "edited"))
    );
    assert!(
        history.step(HistoryDirection::Down, (2, "edited"), |entry| *entry
            == (3, "new"))
    );
    assert!(
        history.step(HistoryDirection::Down, (3, "new"), |entry| *entry
            == (0, "draft"))
    );
}

#[test]
fn history_consumes_only_accepted_arrows_and_restores_the_typing_draft() {
    let mut history = InputHistory::default();
    let entries = ["first", "second"];
    history.sync(&entries);
    let keydown = |key| KeyDownEvent {
        keystroke: Keystroke::parse(key).unwrap(),
        is_held: false,
        prefer_character_input: false,
    };
    let up = keydown("up");
    let down = keydown("down");
    let mut displayed = "draft";
    assert!(!history.keydown(
        &up,
        displayed,
        |_| true,
        |value, event| {
            assert_eq!(*value, "second");
            assert_eq!(event.keystroke.key, "up");
            false
        }
    ));
    assert_eq!(displayed, "draft");

    for (event, expected) in [
        (&up, "second"),
        (&up, "first"),
        (&down, "second"),
        (&down, "draft"),
    ] {
        assert!(history.keydown(
            event,
            displayed,
            |_| true,
            |value, _| {
                displayed = *value;
                true
            }
        ));
        assert_eq!(displayed, expected);
    }
    assert!(!history.keydown(&down, displayed, |_| true, |_, _| panic!("past the draft")));
}

#[test]
fn draft_waits_through_an_earlier_reply_and_expires_at_deadline() {
    let mut draft = DraftSettlement::default();
    draft.settle(2, 1, &1, Duration::ZERO);
    draft.settle(3, 1, &1, Duration::from_millis(100));
    assert_eq!(*draft.latest(&1), 3);
    assert!(!draft.observe(&2, Duration::from_millis(200)));
    assert_eq!(*draft.latest(&2), 3);
    assert!(!draft.observe(&2, Duration::from_millis(1199)));
    assert!(draft.observe(&2, Duration::from_millis(1200)));
    assert_eq!(*draft.latest(&2), 2);
    draft.settle(4, 2, &4, Duration::from_millis(1700));
    assert!(draft.resting().is_none());
}

#[test]
fn final_owner_reply_clears_the_resting_draft_immediately() {
    let mut draft = DraftSettlement::default();
    draft.settle(2, 1, &1, Duration::ZERO);
    draft.settle(3, 1, &1, Duration::from_millis(100));
    assert!(!draft.observe(&2, Duration::from_millis(200)));
    assert_eq!(*draft.latest(&2), 3);
    assert!(draft.observe(&3, Duration::from_millis(201)));
    assert_eq!(draft.resting(), None);
    assert_eq!(draft.deadline(), None);
    assert_eq!(*draft.latest(&3), 3);
}

#[test]
fn undo_groups_edits_and_discards_redo_on_new_edit() {
    let mut undo = UndoStack::new("");
    let options = UndoStackOptions::default();
    undo.record("a", Some("typing"), Duration::ZERO, options);
    undo.record("ab", Some("typing"), Duration::from_millis(100), options);
    assert_eq!(undo.undo(), Some(&""));
    assert_eq!(undo.redo(), Some(&"ab"));
    assert_eq!(undo.undo(), Some(&""));
    undo.record("c", Some("typing"), Duration::from_millis(200), options);
    assert!(!undo.can_redo());
    assert_eq!(undo.undo(), Some(&""));
}

struct Toggle {
    model: PrimitiveInstance<(), State, Key>,
    value: Change<State, Key, bool>,
    focus: FocusHandle,
}

#[derive(Debug)]
struct ToggleCommit(bool, ChangeSource);

impl EventEmitter<ToggleCommit> for Toggle {}

impl Toggle {
    fn new(cx: &mut Context<Self>) -> Self {
        let model = Primitive::new(|_| store().get(), |_, _, _| {}, vec![Key::Position]).create(());
        let value = change(model.store().clone());
        Self {
            model,
            value,
            focus: cx.focus_handle(),
        }
    }

    fn press(
        &mut self,
        interaction: EventDetails<ChangeReason, ClickEvent>,
        cx: &mut Context<Self>,
    ) {
        let proposed = !self.value.get();
        if self.value.request(proposed, interaction.clone(), |_, _| {}) {
            self.value
                .commit_value(&proposed, interaction, |value, details| {
                    cx.emit(ToggleCommit(*value, details.source))
                });
            cx.notify();
        }
    }
}

impl Focusable for Toggle {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Toggle {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let root = Slot::new(
            Role::CheckBox,
            |_, _| true,
            |state: &State, _: &()| state.checked,
        );
        let root = root
            .part("test-toggle", &self.model.store().get(), &())
            .unwrap();
        let press = cx.listener(
            |this, details: &EventDetails<ChangeReason, ClickEvent>, _, cx| {
                this.press(details.clone(), cx);
            },
        );
        root.press_element(
            &self.focus,
            ChangeReason::Press,
            move |details, window, cx| press(&details, window, cx),
        )
        .aria_label("Show details")
        .aria_toggled(if *root.state() {
            Toggled::True
        } else {
            Toggled::False
        })
        .child("Show details")
    }
}

#[gpui::test]
fn renderer_activates_a_part_and_emits_a_typed_commit(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|_, cx| Toggle::new(cx));
    let events = Rc::new(RefCell::new(Vec::new()));
    let _subscription = cx.update(|window, cx| {
        view.read(cx).focus_handle(cx).focus(window, cx);
        let events = events.clone();
        cx.subscribe(&view, move |_, event: &ToggleCommit, _| {
            events.borrow_mut().push((event.0, event.1));
        })
    });
    cx.simulate_accessibility_activation();
    cx.simulate_keystrokes("enter");
    cx.simulate_event(KeyUpEvent {
        keystroke: Keystroke::parse("enter").unwrap(),
    });
    assert_eq!(&*events.borrow(), &[(true, ChangeSource::Keyboard)]);
    let tree = cx
        .update(|window, _| window.debug_a11y_tree_json())
        .unwrap();
    assert!(tree.contains("CheckBox"), "{tree}");
    assert!(tree.contains("Show details"), "{tree}");
    assert!(view.read_with(cx, |toggle, _| toggle.value.get()));
}

#[gpui::test]
fn controller_follows_replacement_and_release(cx: &mut TestAppContext) {
    let controller = Controller::<u8>::default();
    let calls = Rc::new(RefCell::new(0));
    let _subscription = controller.subscribe({
        let calls = calls.clone();
        move || *calls.borrow_mut() += 1
    });
    let second = cx.update(|cx| {
        assert_eq!(controller.read(cx, |value| *value), None);
        assert_eq!(
            controller.update(cx, |_, _| panic!("unattached controller called")),
            None::<()>
        );
        let first = cx.new(|_| 1);
        let second = cx.new(|_| 2);
        controller.attach(&first, cx);
        controller.attach(&second, cx);
        controller.detach(&first);
        assert_eq!(controller.read(cx, |value| *value), Some(2));
        controller.update(cx, |value, cx| {
            *value = 3;
            cx.notify();
        });
        second
    });
    assert_eq!(*calls.borrow(), 3);
    drop(second);
    cx.update(|cx| {
        assert_eq!(controller.read(cx, |value| *value), None);
        assert_eq!(
            controller.update(cx, |_, _| panic!("released controller called")),
            None::<()>
        );
    });
    assert_eq!(*calls.borrow(), 4);
}

#[test]
fn primitive_destroy_releases_effects_once_and_ignores_later_options() {
    let mut model = Primitive::new(
        |value: &bool| State {
            checked: *value,
            live_position: 0,
        },
        |_, value, store| {
            store.update(vec![Key::Checked], true, |state| state.checked = *value);
        },
        vec![],
    )
    .create(false);
    let log = Rc::new(RefCell::new(Vec::new()));
    model.when_kept({
        let log = log.clone();
        move || {
            log.borrow_mut().push("start");
            let log = log.clone();
            Some(move || log.borrow_mut().push("stop"))
        }
    });
    model.on_destroy({
        let log = log.clone();
        let change = change(model.store().clone());
        move || {
            log.borrow_mut().push("destroy");
            change.commit(details(), |_, _| panic!("destruction committed an edit"));
        }
    });

    assert!(log.borrow().is_empty());
    model.keep();
    model.keep();
    model.release();
    model.release();
    model.keep();
    model.destroy();
    model.destroy();
    model.keep();
    model.set_options(true);
    assert!(!model.store().get().checked);
    assert!(!model.options());
    drop(model);
    assert_eq!(*log.borrow(), ["start", "stop", "start", "stop", "destroy"]);
}

#[test]
fn primitive_drop_releases_kept_work() {
    let mut model = Primitive::new(|_: &()| (), |_, _, _| {}, Vec::<()>::new()).create(());
    let work = Rc::new(());
    model.when_kept({
        let work = Rc::downgrade(&work);
        move || {
            let held = work.upgrade().unwrap();
            Some(move || drop(held))
        }
    });
    model.keep();
    assert_eq!(Rc::strong_count(&work), 2);
    drop(model);
    assert_eq!(Rc::strong_count(&work), 1);
}

#[test]
fn repeated_draft_target_settles_when_the_owner_already_shows_it() {
    let mut draft = DraftSettlement::default();
    draft.settle(2, 1, &1, Duration::ZERO);
    draft.settle(3, 1, &1, Duration::ZERO);
    draft.settle(2, 1, &2, Duration::from_millis(5));
    assert_eq!(draft.resting(), None);
    assert_eq!(draft.deadline(), None);

    draft.settle(3, 2, &2, Duration::ZERO);
    draft.settle(2, 2, &2, Duration::ZERO);
    assert_eq!(draft.resting(), None);
}

#[test]
fn refused_undo_and_redo_preserve_the_history_position() {
    let mut history = UndoStack::<_, ()>::new(1);
    history.record(2, None, Duration::ZERO, UndoStackOptions::default());
    let store = Store::new(2, [()]);
    let writer = Change::new(store, (), |state| state, |state, value| *state = value);
    writer.sync(Some(2));

    assert_eq!(
        history.undo_if(|&value| {
            assert!(writer.request(value, details(), |_, _| {}));
            writer.get() == value
        }),
        None
    );
    assert_eq!(writer.get(), 2);
    assert!(history.can_undo());
    assert!(!history.can_redo());
    assert_eq!(
        history.undo_if(|&value| {
            writer.sync(Some(value));
            writer.get() == value
        }),
        Some(&1)
    );
    assert_eq!(history.redo_if(|_| false), None);
    assert!(history.can_redo());
    assert_eq!(writer.get(), 1);
}

#[test]
fn checked_selectors_react_only_when_their_optional_value_enters_or_leaves() {
    let store = Store::new(None, [()]);
    let a = Rc::new(RefCell::new(0));
    let b = Rc::new(RefCell::new(0));
    let _subscriptions = [("a", a.clone()), ("b", b.clone())].map(|(needle, runs)| {
        store.select(
            move |value| *value == Some(needle),
            move |_| *runs.borrow_mut() += 1,
        )
    });
    for value in ["a", "c", "b"] {
        store.update(vec![()], false, |state| *state = Some(value));
    }
    assert_eq!((*a.borrow(), *b.borrow()), (2, 1));
}

#[test]
fn array_selectors_track_membership_through_reorders_duplicates_and_none() {
    let store = Store::new(None::<Vec<&str>>, [()]);
    let calls = Rc::new(RefCell::new(Vec::new()));
    let names = ["a", "b", "c", "d"];
    let _subscriptions = names.map(|name| {
        let calls = calls.clone();
        store.select(
            move |list| list.as_ref().is_some_and(|list| list.contains(&name)),
            move |_| calls.borrow_mut().push(name),
        )
    });
    for (next, expected) in [
        (Some(vec!["a", "b", "c"]), &["a", "b", "c"][..]),
        (Some(vec!["c", "b", "a"]), &[][..]),
        (Some(vec!["c", "c", "a"]), &["b"][..]),
        (Some(vec!["a", "d", "c"]), &["d"][..]),
        (None, &["a", "c", "d"][..]),
    ] {
        calls.borrow_mut().clear();
        store.update(vec![()], false, |state| *state = next);
        assert_eq!(*calls.borrow(), expected);
    }
}

#[test]
fn record_selectors_track_entry_presence_and_value() {
    use std::collections::BTreeMap;
    let store = Store::new(
        Some(BTreeMap::from([
            ("kept", Some(true)),
            ("changed", Some(false)),
            ("removed", Some(true)),
            ("unset", None),
        ])),
        [()],
    );
    let calls = Rc::new(RefCell::new(Vec::new()));
    let _subscriptions = ["kept", "changed", "removed", "unset", "added", "absent"].map(|name| {
        let calls = calls.clone();
        store.select(
            move |entries| {
                entries
                    .as_ref()
                    .and_then(|entries| entries.get(name).copied())
            },
            move |_| calls.borrow_mut().push(name),
        )
    });
    store.update(vec![()], false, |entries| {
        *entries = Some(BTreeMap::from([
            ("kept", Some(true)),
            ("changed", Some(true)),
            ("added", Some(false)),
        ]));
    });
    assert_eq!(*calls.borrow(), ["changed", "removed", "unset", "added"]);
}

#[test]
fn selected_and_skipping_listeners_receive_live_metadata() {
    let store = store();
    let calls = Rc::new(RefCell::new(Vec::new()));
    let _selected = store.select_with_update(|s| s.live_position == 1, {
        let calls = calls.clone();
        move |_, update| calls.borrow_mut().push(update.live_only)
    });
    let _skipping = store.subscribe_skipping(vec![Key::Position], {
        let calls = calls.clone();
        move |update| calls.borrow_mut().push(update.live_only)
    });
    store.update(vec![Key::Position], false, |s| s.live_position = 1);
    store.update(vec![Key::Checked, Key::Position], false, |s| {
        s.checked = true;
        s.live_position = 0;
    });
    assert_eq!(*calls.borrow(), [true, false, false]);
}

#[test]
fn unsubscribe_drops_callbacks_that_own_other_subscriptions() {
    let store = store();
    let retained = [Rc::new(()), Rc::new(()), Rc::new(())];
    let selection = store.select(|s| s.checked, {
        let value = retained[2].clone();
        move |_| {
            assert_eq!(Rc::strong_count(&value), 2);
        }
    });
    let part = store.subscribe_skipping(vec![], {
        let value = retained[1].clone();
        move |_| {
            let _ = &selection;
            assert_eq!(Rc::strong_count(&value), 2);
        }
    });
    let inner = store.subscribe({
        let value = retained[0].clone();
        move |_| {
            let _ = &part;
            assert_eq!(Rc::strong_count(&value), 2);
        }
    });
    let outer = store.subscribe(move |_| {
        let _ = &inner;
    });
    drop(outer);
    assert_eq!(retained.each_ref().map(Rc::strong_count), [1, 1, 1]);
}

#[test]
fn input_history_sync_sees_entries_appended_to_the_same_list() {
    let mut entries = vec!["one"];
    let mut history = InputHistory::default();
    history.sync(&entries);
    assert!(history.step(HistoryDirection::Up, "", |value| *value == "one"));
    entries.push("two");
    history.sync(&entries);
    assert!(history.step(HistoryDirection::Up, "", |value| *value == "two"));
}

#[test]
fn nested_primitives_keep_their_own_lifecycles() {
    let primitive = Primitive::new(|_: &()| (), |_, _, _| {}, Vec::<()>::new());
    let log = Rc::new(RefCell::new(Vec::new()));
    let effect = |start, stop| {
        let log = log.clone();
        move || {
            log.borrow_mut().push(start);
            let log = log.clone();
            Some(move || log.borrow_mut().push(stop))
        }
    };
    let mut outer = primitive.create(());
    outer.when_kept(effect("outer start", "outer stop"));
    let mut inner = primitive.create(());
    inner.when_kept(effect("inner start", "inner stop"));
    let inner = Rc::new(RefCell::new(inner));
    outer.keep_child(inner.clone());

    assert!(log.borrow().is_empty());
    outer.keep();
    assert_eq!(*log.borrow(), ["outer start", "inner start"]);
    inner.borrow_mut().destroy();
    assert_eq!(*log.borrow(), ["outer start", "inner start", "inner stop"]);
    outer.release();
    outer.keep();
    outer.destroy();
    assert_eq!(
        *log.borrow(),
        [
            "outer start",
            "inner start",
            "inner stop",
            "outer stop",
            "outer start",
            "outer stop"
        ]
    );
}

#[test]
fn component_writes_reach_keyed_parts_before_the_original_write_fans_out() {
    let store = Store::new(("a", None), []);
    let heard = Rc::new(RefCell::new(Vec::new()));
    let part_callbacks = ["a", "b"].map(|value| {
        let heard = heard.clone();
        [
            store.select_keys(vec!["value"], move |state| state.0 == value, {
                let heard = heard.clone();
                move |_, _| heard.borrow_mut().push(value)
            }),
            store.select_keys(vec!["exiting"], move |state| state.1 == Some(value), {
                move |_, _| heard.borrow_mut().push(value)
            }),
        ]
    });
    let listener = store.subscribe({
        let store = store.clone();
        let heard = heard.clone();
        move |update| {
            if update.changed == ["value"] {
                heard.borrow_mut().push("api");
                store.update(vec!["exiting"], false, |state| {
                    state.1 = Some(update.previous.0)
                });
            }
        }
    });
    store.update(vec!["value"], false, |state| state.0 = "b");
    assert_eq!(*heard.borrow(), ["api", "a", "a", "b"]);
    heard.borrow_mut().clear();
    store.update(vec![], false, |state| state.0 = "a");
    assert_eq!(*heard.borrow(), ["a", "b"]);
    drop((listener, part_callbacks));
}

#[test]
fn controlled_list_updates_keep_unchanged_identity_and_deliver_edited_data() {
    let mut items = Rc::new(vec![("Alpha", false), ("Beta", false)]);
    let primitive = Primitive::new(
        |items: &Rc<Vec<(&str, bool)>>| items.clone(),
        |_, next, store| {
            store.update(vec![()], true, |state| *state = next.clone());
        },
        vec![],
    );
    let mut model = primitive.create(items.clone());
    model.set_options(items.clone());
    assert!(Rc::ptr_eq(&model.store().get(), &items));

    let previous = items.clone();
    Rc::make_mut(&mut items)[1] = ("Changed", true);
    model.set_options(items.clone());
    let handed = model.store().get();
    assert!(!Rc::ptr_eq(&handed, &previous));
    assert!(Rc::ptr_eq(&handed, &items));
    assert_eq!(handed[1], ("Changed", true));
}
