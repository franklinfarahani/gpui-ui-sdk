use super::*;
use gpui::{
    App, Context, FocusHandle, Focusable, IntoElement, KeyDownEvent, KeyUpEvent, Keystroke, Render,
    SharedString, TestAppContext, Window, accesskit::Role,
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

// Core's internal select(store, key, value, listener), through the same
// field reader and registration as SlotDefinition::selects.
fn select<S: Clone + PartialEq + 'static, K: Clone + PartialEq + 'static>(
    store: &Store<S, K>,
    key: K,
    name: &'static str,
    read: fn(&S) -> serde_json::Value,
    listener: impl Fn(&StoreUpdate<S, K>) + 'static,
) -> Subscription {
    store.narrowed().join(
        &key,
        &selects::Reader::Field(read),
        vec![name.into()],
        Rc::new(listener),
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
    create_change(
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
    create_commit(|committed: &bool, details| {
        assert!(*committed);
        assert_eq!(details.reason, ChangeReason::Press);
        assert_eq!(details.source, ChangeSource::Keyboard);
        assert!(!value.get());
    })(&true, details());
    assert!(!value.get());
    assert_eq!(value.sync(Some(true)), Some(ChangeSource::Keyboard));
    assert!(value.get());
    assert_eq!(&*model_writes.borrow(), &[true]);
    assert!(!value.request(true, details(), |_, _| panic!("unchanged proposal")));
    create_commit(|value: &bool, details| {
        assert!(*value);
        assert_eq!(details.source, ChangeSource::Keyboard);
    })(&value.get(), details());
    value.sync(None);
    assert!(value.request(false, details(), |_, _| {}));
    assert!(!value.get());
}

#[test]
fn commit_carries_the_drag_handle_event_and_origin() {
    let mut commits = Vec::new();
    create_commit(|value, details| {
        commits.push((*value, details.reason, details.source, details.event));
    })(
        &30,
        EventDetails {
            reason: (ChangeReason::Drag, "outer"),
            source: ChangeSource::Mouse,
            event: None::<()>,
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
    assert!(is_dismissal(ChangeReason::EscapeKey));
    assert_eq!(ChangeReason::EscapeKey.as_str(), "escape-key");
}

#[test]
fn synchronous_owner_replies_use_only_the_current_proposal() {
    let value = create_change(Store::new(0, []), "value", |v| v, |v, next| *v = next);
    value.sync(Some(0));
    let effects = std::cell::Cell::new(0);
    assert!(value.request_with_effect(
        1,
        details(),
        |_, _| {
            assert!(value.request_with_effect(
                2,
                EventDetails {
                    source: ChangeSource::Agent,
                    ..details()
                },
                |_, _| assert_eq!(value.sync(Some(2)), Some(ChangeSource::Agent)),
                || effects.set(effects.get() + 1),
            ));
        },
        || panic!("superseded by a nested request"),
    ));
    assert_eq!(effects.get(), 1);
    assert_eq!(value.sync(Some(0)), None);
    assert_eq!(value.sync(Some(2)), None);
    assert!(value.request_with_effect(
        3,
        details(),
        |_, _| {
            assert_eq!(value.sync(Some(4)), None);
            assert_eq!(value.sync(Some(3)), None);
        },
        || panic!("independent owner changes"),
    ));
    assert_eq!(value.get(), 3);
}

#[test]
fn reentrant_proposals_use_the_last_value() {
    let store = Store::new(0, []);
    let number = create_change(store, "value", |value| value, |held, value| *held = value);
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
    let position = create_change(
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
    create_commit(|value: &bool, _| {
        assert!(*value);
        set_position(10);
    })(&checked.get(), details());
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
fn replacing_follow_releases_captured_parts_outside_the_store_borrow() {
    let model = store();
    let part = model.subscribe_skipping(vec![], |_| panic!("obsolete part"));
    model.follow(move |_| {
        let _ = &part;
        StatePatch::default()
    });
    model.follow(|_| StatePatch::default());
    model.touch();
}

#[test]
fn subscriptions_join_the_current_write_in_registration_order() {
    let model = store();
    let calls = Rc::new(RefCell::new(Vec::new()));
    let record = |name| {
        let calls = calls.clone();
        move |_: &StoreUpdate<State, Key>| calls.borrow_mut().push(name)
    };
    let late = RefCell::new(None);
    let _first = model.subscribe({
        let model = model.clone();
        let added = record("late");
        let first = record("first");
        move |update| {
            first(update);
            late.borrow_mut()
                .get_or_insert_with(|| model.subscribe(added.clone()));
        }
    });
    let _second = model.subscribe(record("second"));
    let _part = model.subscribe_skipping(vec![], record("part"));
    model.touch();
    assert_eq!(&*calls.borrow(), &["first", "second", "late", "part"]);
}

#[test]
fn skipping_delivery_tracks_removed_and_appended_groups_during_a_write() {
    let model = store();
    let calls = Rc::new(RefCell::new(Vec::new()));
    let record = |name| {
        let calls = calls.clone();
        move |_: &StoreUpdate<State, Key>| calls.borrow_mut().push(name)
    };
    let guards = Rc::new(RefCell::new(Vec::new()));
    let _first = model.subscribe_skipping(vec![], {
        let model = model.clone();
        let guards = guards.clone();
        let same = record("same");
        let new = record("new");
        let skipped = record("skipped");
        move |_| {
            let mut guards = guards.borrow_mut();
            guards.clear();
            guards.push(model.subscribe_skipping(vec![], same.clone()));
            guards.push(model.subscribe_skipping(vec![Key::Position], new.clone()));
            guards.push(model.subscribe_skipping(vec![Key::Checked], skipped.clone()));
        }
    });
    guards
        .borrow_mut()
        .push(model.subscribe_skipping(vec![Key::Position], record("removed")));
    let _other = model.subscribe_skipping(vec![Key::Checked, Key::Position], record("other"));
    model.update(vec![Key::Checked], false, |s| s.checked = true);
    assert_eq!(calls.take(), ["same", "new"]);
    model.touch();
    assert_eq!(calls.take(), ["same", "other", "new", "skipped"]);
}

#[test]
fn live_changes_reach_selectors_without_invalidating_full_render() {
    let store = store();
    let calls = Rc::new(RefCell::new(Vec::new()));
    let _live = select(&store, Key::Position, "1", |s| s.live_position.into(), {
        let calls = calls.clone();
        let store = store.clone();
        move |_| {
            assert_eq!(store.get().live_position, 1);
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
    assert_eq!(writes(&store), 1);
    assert!(store.update(vec![Key::Checked], true, |s| s.checked = true));
    assert_eq!(store.renders(), 1);
    assert_eq!(writes(&store), 1);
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
fn bounded_history_and_redo_invalidation() {
    let mut history = create_undo_stack(
        0,
        UndoStackOptions {
            limit: 2,
            ..Default::default()
        },
    );
    for state in 1..=3 {
        history.record(state, None, None);
    }
    assert_eq!(history.undo(), Some(&2));
    assert_eq!(history.undo(), Some(&1));
    assert_eq!(history.undo(), None);
    assert_eq!(history.redo(), Some(&2));
    history.record(4, None, None);
    assert_eq!(history.redo(), None);
    history.map(|state| state * 10);
    assert_eq!(history.undo(), Some(&20));
    assert_eq!(history.redo(), Some(&40));
    history.reset(9);
    assert!(!history.can_undo());
    assert!(!history.can_redo());

    let mut single = create_undo_stack(
        0,
        UndoStackOptions {
            limit: 0,
            ..Default::default()
        },
    );
    single.record(1, None, None);
    assert_eq!(single.undo(), None);
}

#[test]
fn grouping_ends_at_delay_seal_or_navigation() {
    let mut history = create_undo_stack("", UndoStackOptions::default());
    let ms = Duration::from_millis;
    history.record("a", Some("insert"), Some(ms(0)));
    history.record("ab", Some("insert"), Some(ms(499)));
    history.record("abc", Some("insert"), Some(ms(999)));
    history.seal();
    history.record("abcd", Some("insert"), Some(ms(1000)));
    assert_eq!(history.undo(), Some(&"abc"));
    assert_eq!(history.undo(), Some(&"ab"));
    assert_eq!(history.redo(), Some(&"abc"));
    history.record("abce", Some("insert"), Some(ms(1001)));
    assert!(!history.can_redo());
    assert_eq!(history.undo(), Some(&"abc"));
    assert_eq!(history.undo(), Some(&"ab"));
    assert_eq!(history.undo(), Some(&""));
}

// Upstream test/token-input-model.test.ts and test/rebuilt-blocks.test.ts.
#[test]
fn undo_groups_edits_and_discards_redo_on_new_edit() {
    let mut undo = create_undo_stack("", UndoStackOptions::default());
    for (value, millis) in [("a", 0), ("ab", 100), ("abc", 200)] {
        undo.record(value, Some("insert"), Some(Duration::from_millis(millis)));
    }
    assert_eq!(undo.undo(), Some(&""));
    assert!(!undo.can_undo());
    assert_eq!(undo.redo(), Some(&"abc"));
    assert!(!undo.can_redo());
    assert_eq!(undo.undo(), Some(&""));
    undo.record("c", None, None);
    assert!(!undo.can_redo());
    assert_eq!(undo.undo(), Some(&""));
}

#[test]
fn undo_starts_a_new_entry_after_pauses_group_changes_and_seal() {
    let mut undo = create_undo_stack("", UndoStackOptions::default());
    for (value, group, millis) in [
        ("a", Some("insert"), 0),
        ("ab", Some("insert"), 700),
        ("a", Some("delete"), 710),
        ("a@x", None, 720),
        ("a@xy", Some("insert"), 730),
    ] {
        undo.record(value, group, Some(Duration::from_millis(millis)));
    }
    undo.seal();
    undo.record("a@xyz", Some("insert"), Some(Duration::from_millis(740)));
    for value in ["a@xy", "a@x", "a", "ab", "a", ""] {
        assert_eq!(undo.undo(), Some(&value));
    }
}

#[test]
fn undo_applies_current_options_and_can_rewrite_or_reset_history() {
    let options = Rc::new(std::cell::Cell::new(None));
    let mut undo = create_undo_stack(0, {
        let options = options.clone();
        move || options.get()
    });
    options.set(Some(UndoStackOptions {
        limit: 2,
        ..UndoStackOptions::default()
    }));
    for value in 1..=5 {
        undo.record(value, None, None);
    }
    undo.map(|value| value * 2);
    assert_eq!(undo.undo(), Some(&8));
    assert_eq!(undo.undo(), Some(&6));
    assert_eq!(undo.undo(), None);
    undo.reset(12);
    assert!(!undo.can_undo());
    assert!(!undo.can_redo());

    for value in 13..=15 {
        undo.record(value, None, None);
    }
    assert_eq!(undo.undo(), Some(&14));
    assert_eq!(undo.undo(), Some(&13));
    assert_eq!(undo.undo(), None);
}

struct Toggle {
    context: PrimitiveContext<Self>,
    value: Change<State, Key, bool>,
}

type Commits = Rc<RefCell<Vec<(bool, ChangeSource)>>>;

impl Primitive for Toggle {
    const NAME: &'static str = "toggle";
    const LIVE: &'static [Key] = &[Key::Position];
    type Options = Commits;
    type State = State;
    type Key = Key;

    fn state(_: &Commits) -> State {
        store().get()
    }

    fn setup(context: &PrimitiveContext<Self>) -> Self {
        Self {
            context: context.clone(),
            value: change(context.store().clone()),
        }
    }
}

impl Toggle {
    fn press(&self, press: Press<'_>, cx: &mut App) {
        let proposed = !self.value.get();
        let interaction = EventDetails {
            reason: ChangeReason::Press,
            event: press.event.cloned(),
            source: press.source,
        };
        if self.value.request(proposed, interaction.clone(), |_, _| {}) {
            create_commit(|value, details| {
                self.context
                    .options()
                    .borrow_mut()
                    .push((*value, details.source));
            })(&proposed, interaction);
            self.context.notify(cx);
        }
    }
}

struct ToggleView(Rc<PrimitiveInstance<Toggle>>);

impl Focusable for ToggleView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        let parts = self.0.context().parts();
        parts.first("root").unwrap().focus().clone()
    }
}

impl Render for ToggleView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let slot = SlotDefinition::new("root", |state: &State, _: &PartContext<Toggle, bool>| {
            state.checked
        })
        .role(Role::CheckBox)
        .focusable(|_, _| super::Focusable::Tab)
        .attrs(|state, _| Attrs {
            label: Some("Show details".into()),
            toggled: Some(state.checked.into()),
            ..Attrs::default()
        })
        .press(|part, press, _, cx| {
            if *part.props {
                part.instance.press(press, cx);
            }
        });
        self.0.context().attach(cx.entity_id());
        self.0.context().parts().begin_frame();
        let part = PartContext {
            instance: self.0.clone(),
            props: Rc::new(true),
            handle: self
                .0
                .context()
                .parts()
                .join("root", &"".into(), cx.entity_id(), cx),
            around: Scope::default(),
        };
        let part = slot.part(&part).unwrap();
        let (_, props) = part.into_props(None, vec!["Show details".into_any_element()]);
        props.apply(gpui::div())
    }
}

#[gpui::test]
fn renderer_activates_a_part_and_emits_a_typed_commit(cx: &mut TestAppContext) {
    let events = Commits::default();
    let (view, cx) = cx.add_window_view({
        let events = events.clone();
        |_, _| ToggleView(define_primitive::<Toggle>().create("toggle", events))
    });
    cx.update(|window, cx| view.read(cx).focus_handle(cx).focus(window, cx));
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
    assert!(view.read_with(cx, |toggle, _| toggle.0.value.get()));
}

/// Holds one number, for tests of what every primitive shares.
struct Number(PrimitiveContext<Self>);

impl Primitive for Number {
    const NAME: &'static str = "number";
    type Options = u8;
    type State = u8;
    type Key = ();

    fn state(options: &u8) -> u8 {
        *options
    }

    fn setup(context: &PrimitiveContext<Self>) -> Self {
        Self(context.clone())
    }

    fn sync(&self, _: &u8, context: &PrimitiveContext<Self>) {
        let next = *context.options();
        context
            .store()
            .update(vec![()], true, |state| *state = next);
    }
}

#[test]
fn controller_follows_replacement_and_release() {
    let controller = Controller::<Number>::default();
    let calls = Rc::new(RefCell::new(0));
    let _subscription = controller.subscribe({
        let calls = calls.clone();
        move || *calls.borrow_mut() += 1
    });
    let read = || controller.instance().map(|number| number.store().get());
    assert_eq!(read(), None);
    let first = define_primitive::<Number>().create("first", 1);
    let second = define_primitive::<Number>().create("second", 2);
    controller.attach(&first);
    controller.attach(&second);
    controller.detach(&first);
    assert_eq!(read(), Some(2));
    first.0.store().update(vec![()], false, |state| *state = 9);
    second.0.store().update(vec![()], false, |state| *state = 3);
    assert_eq!(read(), Some(3));
    assert_eq!(*calls.borrow(), 3);
    controller.detach(&second);
    assert!(!controller.is_attached());
    assert_eq!(*calls.borrow(), 4);
    controller.attach(&first);
    drop(first);
    assert_eq!(read(), None);
}

#[test]
fn primitive_destroy_releases_effects_once_and_ignores_later_options() {
    let model = unwatched(|| define_primitive::<Number>().create("number", 0));
    let log = Rc::new(RefCell::new(Vec::new()));
    model.context().when_kept({
        let log = log.clone();
        move || {
            log.borrow_mut().push("start");
            let log = log.clone();
            Some(move || log.borrow_mut().push("stop"))
        }
    });
    model.context().on_destroy({
        let log = log.clone();
        let change = change(store());
        move || {
            log.borrow_mut().push("destroy");
            create_commit(|_, _| panic!("destruction committed an edit"))(&change.get(), details());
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
    model.set_options(1);
    assert_eq!(model.store().get(), 0);
    assert_eq!(*model.options(), 0);
    drop(model);
    assert_eq!(*log.borrow(), ["start", "stop", "start", "stop", "destroy"]);
}

#[test]
fn primitive_drop_releases_kept_work() {
    let model = define_primitive::<Number>().create("number", 0);
    let work = Rc::new(());
    model.context().when_kept({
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

// Upstream test/drag-helpers.test.ts.
#[gpui::test]
fn settle_draft_sees_a_followed_owner_value_before_the_next_write(cx: &mut TestAppContext) {
    for immediate in [true, false] {
        let store = Store::new(1, []);
        let owner = Rc::new(std::cell::Cell::new(if immediate { 2 } else { 1 }));
        store.follow({
            let owner = owner.clone();
            move |_| {
                let mut patch = StatePatch::default();
                patch.set(0, |s| s, owner.get());
                patch
            }
        });
        let cleared = Rc::new(std::cell::Cell::new(false));
        let flag = cleared.clone();
        cx.update(|cx| drop(settle_draft(&store, |s| *s, 1, move || flag.set(true), cx)));
        assert_eq!(cleared.get(), immediate);
        assert_eq!(writes(&store), 0);
        owner.set(2);
        store.touch();
        assert!(cleared.get());
        assert_eq!(store.held(), 1);
    }
}

#[gpui::test]
fn settle_draft_clears_on_immediate_and_late_writes(cx: &mut TestAppContext) {
    let store = Store::new((1, Some(2)), [()]);
    let clear = || {
        let store = store.clone();
        move || {
            store.update(vec![()], false, |state| state.1 = None);
        }
    };

    cx.update(|cx| drop(settle_draft(&store, |state| state.0, 0, clear(), cx)));
    assert_eq!(store.get().1, None);
    store.update(vec![()], false, |state| state.1 = Some(2));
    cx.update(|cx| drop(settle_draft(&store, |state| state.0, 1, clear(), cx)));
    store.update(vec![()], false, |state| state.1 = Some(3));
    cx.executor().advance_clock(Duration::from_millis(50));
    cx.run_until_parked();
    assert_eq!(store.get().1, Some(3));
    store.update(vec![()], false, |state| state.0 = 2);
    assert_eq!(store.get().1, None);
}

#[gpui::test]
fn draft_is_cleared_before_parts_read_the_new_value(cx: &mut TestAppContext) {
    let store = Store::new((1, Some(2)), [()]);
    let clear = {
        let store = store.clone();
        move || {
            store.update(vec![()], false, |state| state.1 = None);
        }
    };
    cx.update(|cx| drop(settle_draft(&store, |state| state.0, 1, clear, cx)));
    let _part = store.subscribe_skipping(vec![], {
        let store = store.clone();
        move |_| assert_eq!(store.get(), (2, None))
    });
    store.update(vec![()], false, |state| state.0 = 2);
}

#[gpui::test]
fn settle_draft_clears_once_at_the_deadline_and_stop_cancels(cx: &mut TestAppContext) {
    let store = Store::new(1, [()]);
    let calls = Rc::new(std::cell::Cell::new(0));
    let clear = || {
        let calls = calls.clone();
        move || calls.set(calls.get() + 1)
    };
    let stop = cx.update(|cx| settle_draft(&store, |value| *value, 1, clear(), cx));
    stop();
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    store.update(vec![()], false, |value| *value = 2);
    assert_eq!(calls.get(), 0);

    cx.update(|cx| drop(settle_draft(&store, |value| *value, 2, clear(), cx)));
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_millis(999));
    cx.run_until_parked();
    assert_eq!(calls.get(), 0);
    cx.executor().advance_clock(Duration::from_millis(1));
    cx.run_until_parked();
    assert_eq!(calls.get(), 1);
    store.update(vec![()], false, |value| *value = 3);
    assert_eq!(calls.get(), 1);
}

#[test]
fn checked_selectors_react_only_when_their_optional_value_enters_or_leaves() {
    let store = Store::new(None, [()]);
    let a = Rc::new(RefCell::new(0));
    let b = Rc::new(RefCell::new(0));
    let null = Rc::new(RefCell::new(0));
    let _subscriptions =
        [("a", a.clone()), ("b", b.clone()), ("null", null.clone())].map(|(needle, runs)| {
            select(
                &store,
                (),
                needle,
                |value| serde_json::json!(value),
                move |_| *runs.borrow_mut() += 1,
            )
        });
    store.update(vec![()], false, |state| *state = Some("a"));
    assert_eq!((*a.borrow(), *null.borrow()), (1, 1));
    for value in ["c", "b"] {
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
        select(
            &store,
            (),
            name,
            |list| serde_json::json!(list),
            move |_| calls.borrow_mut().push(name),
        )
    });
    for (next, expected) in [
        (Some(vec!["a", "b", "c"]), &["a", "b", "c"][..]),
        (Some(vec!["a", "c"]), &["b"][..]),
        (Some(vec!["a", "d", "c"]), &["d"][..]),
        (None, &["a", "d", "c"][..]),
        (Some(vec!["a", "b", "c"]), &["a", "b", "c"][..]),
        (
            Some(vec!["c", "b", "a"]),
            &["a", "b", "c", "c", "b", "a"][..],
        ),
        (Some(vec!["c", "c", "b"]), &["b", "a", "c", "b"][..]),
        (Some(vec!["b"]), &["c", "c"][..]),
        (Some(vec!["d", "b", "a"]), &["b", "d", "b", "a"][..]),
        (
            Some(vec!["a", "b", "d"]),
            &["d", "b", "a", "a", "b", "d"][..],
        ),
        (Some(vec![]), &["a", "b", "d"][..]),
        (Some(vec!["b", "a"]), &["b", "a"][..]),
        (None, &["b", "a"][..]),
    ] {
        store.update(vec![()], false, |state| *state = next);
        assert_eq!(calls.take(), expected);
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
        select(
            &store,
            (),
            name,
            |entries| serde_json::json!(entries),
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
fn replacing_a_record_notifies_the_store_but_not_unchanged_entries() {
    use serde_json::{Value, json};

    // An owner may distinguish record allocations even when the individual
    // fields have not changed. The field reader still compares entries.
    #[derive(Clone)]
    struct Record(Rc<Value>);
    impl PartialEq for Record {
        fn eq(&self, other: &Self) -> bool {
            Rc::ptr_eq(&self.0, &other.0)
        }
    }
    let store = Store::new(Record(Rc::new(json!({"a": true, "b": false}))), []);
    let every = Rc::new(std::cell::Cell::new(0));
    let _every = store.subscribe({
        let every = every.clone();
        move |_| every.set(every.get() + 1)
    });
    let _entries = ["a", "b", "c"].map(|name| {
        select(
            &store,
            (),
            name,
            |s| (*s.0).clone(),
            move |_| panic!("unchanged entry {name}"),
        )
    });
    store.update(vec![()], false, |s| {
        s.0 = Rc::new(json!({"b": false, "a": true}))
    });
    assert_eq!(every.get(), 1);
}

#[gpui::test]
fn opaque_slot_handles_compare_by_entity_identity(cx: &mut TestAppContext) {
    use gpui::AppContext as _;
    use std::{collections::HashMap, time::SystemTime};
    let date = cx.new(|_| SystemTime::UNIX_EPOCH);
    let another = cx.new(|_| SystemTime::UNIX_EPOCH);
    assert!(!same_slot_state(std::slice::from_ref(&date), &[another]));
    assert!(same_slot_state(&Some(date.clone()), &Some(date)));
    let map = cx.new(|_| HashMap::<String, String>::new());
    let other = cx.new(|_| HashMap::<String, String>::new());
    assert!(!same_slot_state(&map, &other));
}

#[test]
fn record_selectors_handle_missing_records_and_prototype_names() {
    use serde_json::{Value, json};
    let store = Store::new(Value::Null, [()]);
    let calls = Rc::new(RefCell::new(Vec::new()));
    let _subscriptions = ["constructor", "toString", "x", "y"].map(|name| {
        let calls = calls.clone();
        select(&store, (), name, Value::clone, move |_| {
            calls.borrow_mut().push(name)
        })
    });
    for next in [
        json!({"x": true}),
        Value::Null,
        json!({"constructor": true}),
        json!({"toString": true}),
    ] {
        store.update(vec![()], false, |state| *state = next);
    }
    assert_eq!(
        calls.take(),
        ["x", "x", "constructor", "constructor", "toString"]
    );
}

#[test]
fn selected_and_skipping_listeners_receive_live_metadata() {
    let store = store();
    let calls = Rc::new(RefCell::new(Vec::new()));
    let _selected = select(&store, Key::Position, "1", |s| s.live_position.into(), {
        let calls = calls.clone();
        move |update| calls.borrow_mut().push(("selected", update.live_only))
    });
    let _skipping = store.subscribe_skipping(vec![Key::Position], {
        let calls = calls.clone();
        move |update| calls.borrow_mut().push(("skipping", update.live_only))
    });
    store.update(vec![Key::Position], false, |s| s.live_position = 1);
    store.update(vec![Key::Checked], false, |s| s.checked = true);
    store.update(vec![Key::Checked, Key::Position], false, |s| {
        s.checked = false;
        s.live_position = 0;
    });
    assert_eq!(
        *calls.borrow(),
        [
            ("selected", true),
            ("skipping", false),
            ("skipping", false),
            ("selected", false)
        ]
    );
}

#[test]
fn unsubscribe_drops_callbacks_that_own_other_subscriptions() {
    let store = store();
    let retained = [Rc::new(()), Rc::new(()), Rc::new(())];
    let selection = select(&store, Key::Checked, "true", |s| s.checked.into(), {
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
fn component_writes_reach_keyed_parts_before_the_original_write_fans_out() {
    let store = Store::new(("a", None), []);
    let heard = Rc::new(RefCell::new(Vec::new()));
    let part_callbacks = ["a", "b"].map(|value| {
        let heard = heard.clone();
        [
            select(&store, "value", value, |state| state.0.into(), {
                let heard = heard.clone();
                move |_| heard.borrow_mut().push(value)
            }),
            select(
                &store,
                "exiting",
                value,
                |state| serde_json::json!(state.1),
                {
                    let heard = heard.clone();
                    move |_| heard.borrow_mut().push(value)
                },
            ),
            store.subscribe_skipping(vec!["value", "exiting"], move |_| {
                heard.borrow_mut().push(value)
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
    type Items = Rc<Vec<(&'static str, bool)>>;
    struct List;
    impl Primitive for List {
        const NAME: &'static str = "list";
        type Options = Items;
        type State = Items;
        type Key = ();

        fn state(items: &Items) -> Items {
            items.clone()
        }

        fn setup(_: &PrimitiveContext<Self>) -> Self {
            Self
        }

        fn sync(&self, _: &Items, context: &PrimitiveContext<Self>) {
            let next = (*context.options()).clone();
            context
                .store()
                .update(vec![()], true, |state| *state = next);
        }
    }
    let mut items = Rc::new(vec![("Alpha", false), ("Beta", false)]);
    let model = define_primitive::<List>().create("list", items.clone());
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

struct Fruit {
    id: u32,
}

impl ItemKey for Fruit {
    fn item_key(&self) -> SharedString {
        self.id.to_string().into()
    }
}

#[test]
fn item_key_passes_strings_through_and_reads_an_objects_own_key() {
    assert_eq!(item_key("apple", None), "apple");
    assert_eq!(item_key(&String::from("pear"), None), "pear");
    assert_eq!(item_key(&42, None), "42");
    assert_eq!(item_key(&1.5, None), "1.5");
    assert_eq!(item_key(&true, None), "true");
    assert_eq!(item_key(&Fruit { id: 7 }, None), "7");
    assert_eq!(item_key(&None::<Fruit>, None), "");
    assert_eq!(item_key(&Some(Fruit { id: 3 }), None), "3");
}

#[test]
fn item_to_value_overrides_the_default_key() {
    let by_double = |fruit: &Fruit| SharedString::from(format!("f{}", fruit.id * 2));
    assert_eq!(item_key(&Fruit { id: 4 }, Some(&by_double)), "f8");
    let absent = Rc::new(None::<Fruit>);
    assert_eq!(item_key(&absent, Some(&|_| panic!("no item"))), "");
    assert_eq!(item_key(&Some(false), Some(&|_| "custom".into())), "custom");
}

#[test]
fn numeric_item_keys_follow_the_core_string_conversion() {
    for (value, expected) in [
        (-0.0, "0"),
        (1e-6, "0.000001"),
        (1e-7, "1e-7"),
        (1e21, "1e+21"),
        (f64::INFINITY, "Infinity"),
        (f64::NEG_INFINITY, "-Infinity"),
    ] {
        assert_eq!(item_key(&value, None), expected);
    }
    assert_eq!(item_key(&1.2_f32, None), "1.2");
}

#[test]
fn id_part_encodes_only_whitespace_and_percent() {
    assert_eq!(id_part("plain-value_1"), "plain-value_1");
    assert_eq!(id_part("New York"), "New%20York");
    assert_eq!(id_part("50%"), "50%25");
    assert_eq!(id_part("a\tb\nc"), "a%09b%0Ac");
    assert_eq!(id_part("a\u{a0}b"), "a%C2%A0b");
    assert_eq!(id_part("a\u{3000}b"), "a%E3%80%80b");
    assert_eq!(id_part("a\u{feff}b"), "a%EF%BB%BFb");
    assert_eq!(id_part("a\u{85}b"), "a\u{85}b");
    assert_eq!(id_part("é/ü"), "é/ü");
}

#[test]
fn button_types_and_the_elements_that_take_them() {
    for kind in ["button", "submit", "reset"] {
        assert!(is_button_type(kind));
    }
    for kind in ["", "Button", "text", "menu"] {
        assert!(!is_button_type(kind));
    }
    for name in ["button", "input", "my-button"] {
        assert!(takes_button_type(name));
    }
    for name in ["div", "a", "select"] {
        assert!(!takes_button_type(name));
    }
}

// Upstream details.test.ts and change-callbacks.test.ts.
#[test]
fn reason_vocabulary_preserves_native_events_and_resolves_nested_sources() {
    let key = KeyDownEvent {
        keystroke: Keystroke::parse("escape").unwrap(),
        is_held: false,
        prefer_character_input: false,
    };
    let escape = ReasonVocabulary::escape_key(Some(key.clone()));
    assert_eq!(escape.source, ChangeSource::Keyboard);
    assert_eq!(escape.event.unwrap().keystroke.key, "escape");
    let options = ChangeOptions {
        reason: Some(ChangeReason::EscapeKey),
        event: Some(InputEvent::Key(key)),
    };
    assert_eq!(
        options.resolve(ChangeReason::Imperative).source,
        ChangeSource::Keyboard
    );
    assert_eq!(
        ReasonVocabulary::parent_close().source,
        ChangeSource::Programmatic
    );
    with_source(ChangeSource::Keyboard, || {
        assert_eq!(
            ReasonVocabulary::parent_close().source,
            ChangeSource::Keyboard
        );
        assert_eq!(
            ChangeReason::ItemPress.source(Some(ChangeSource::Programmatic), Cause::default()),
            ChangeSource::Keyboard
        );
        for reason in [
            ChangeReason::Imperative,
            ChangeReason::ItemRemoved,
            ChangeReason::Unmount,
            ChangeReason::Reset,
            ChangeReason::Restore,
            ChangeReason::Timeout,
            ChangeReason::Resize,
            ChangeReason::PageHide,
            ChangeReason::ImageLoad,
            ChangeReason::ImageError,
        ] {
            assert_eq!(
                reason.source(Some(ChangeSource::Keyboard), Cause::default()),
                ChangeSource::Programmatic
            );
        }
        assert_eq!(
            with_source(None, || ReasonVocabulary::parent_close().source),
            ChangeSource::Programmatic
        );
        assert_eq!(
            with_source(ChangeSource::Agent, || ReasonVocabulary::reset().source),
            ChangeSource::Agent
        );
        assert_eq!(Cause::current().source, Some(ChangeSource::Keyboard));
    });
    assert_eq!(Cause::current(), Cause::default());
}

#[test]
fn dismissal_reasons_distinguish_gestures_from_focus_changes_and_explicit_closes() {
    for reason in ["escape-key", "outside-press", "back", "swipe"] {
        let gesture = reason.parse::<DismissAttemptReason>().unwrap();
        assert!(is_dismissal(gesture));
        assert!(is_dismissal(reason));
    }
    for reason in [ChangeReason::FocusOut, ChangeReason::WindowBlur] {
        assert!(is_dismissal(reason));
        assert!(DismissAttemptReason::try_from(reason).is_err());
    }
    for reason in [
        "trigger-press",
        "close-press",
        "item-press",
        "imperative",
        "action",
        "custom",
    ] {
        assert!(!is_dismissal(reason));
    }
}

#[test]
fn text_proposals_carry_composition_and_can_be_canceled() {
    let change = create_change(Store::new("", []), (), |s| s, |s, value| *s = value);
    let details = ReasonVocabulary::input_change(None);
    assert!(
        !change.request_text("ka", details.clone(), true, |value, details| {
            assert_eq!(*value, "ka");
            assert!(details.composing);
            assert_eq!(details.reason, ChangeReason::InputChange);
            assert!(!details.canceled());
            details.cancel();
            assert!(details.canceled());
        })
    );
    assert_eq!(change.get(), "");
    assert!(
        change.request_text("か", details, false, |_, details| assert!(
            !details.composing
        ))
    );
    assert_eq!(change.get(), "か");
}

#[test]
fn pending_actions_exclude_cancellation_and_popup_results() {
    assert!(!is_promise(&()));
    assert!(!is_promise(&CANCELED_ACTION));
    assert!(matches!(
        CANCELED_ACTION.into_pending(),
        Err(CANCELED_ACTION)
    ));
    let (_, popup) = futures_channel::oneshot::channel::<crate::overlays::OverlayResult>();
    assert!(!is_promise(&popup));
    assert!(matches!(popup.into_pending(), Ok(None)));
    assert!(is_promise(&gpui::Task::ready(42)));
    let pending = gpui::Task::ready(Ok::<(), &str>(()));
    assert!(is_promise(&pending));
    assert!(matches!(pending.into_pending(), Ok(Some(_))));
}

// Upstream part.test.ts, including commits after handler installation.
#[gpui::test]
fn committed_props_reach_listeners_and_already_installed_handlers(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|_, _| {
        ToggleView(define_primitive::<Toggle>().create("toggle", Commits::default()))
    });
    let handle = cx.update(|window, cx| {
        let instance = &view.read(cx).0;
        let handle = instance.context().parts().first("root").unwrap();
        handle.focus().focus(window, cx);
        handle
    });
    let heard = Rc::new(RefCell::new(Vec::new()));
    let listen = |name| {
        let heard = heard.clone();
        let part = Rc::downgrade(&handle);
        handle.on_props(move || {
            heard
                .borrow_mut()
                .push((name, *part.upgrade().unwrap().props::<bool>().unwrap()))
        })
    };
    let _first = listen("first");
    let second = listen("second");
    let disabled = Rc::new(false);
    commit(&handle, disabled.clone());
    commit(&handle, disabled);
    cx.simulate_keystrokes("enter");
    cx.simulate_event(KeyUpEvent {
        keystroke: Keystroke::parse("enter").unwrap(),
    });
    assert!(!view.read_with(cx, |toggle, _| toggle.0.value.get()));
    drop(second);
    commit(&handle, Rc::new(true));
    cx.simulate_keystrokes("enter");
    cx.simulate_event(KeyUpEvent {
        keystroke: Keystroke::parse("enter").unwrap(),
    });
    assert!(view.read_with(cx, |toggle, _| toggle.0.value.get()));
    assert_eq!(
        *heard.borrow(),
        [("first", false), ("second", false), ("first", true)]
    );
}

#[test]
fn typed_store_patches_report_only_changed_fields_and_replace_fanout() {
    let store = Store::new((0, 1), ["live"]);
    let log = Rc::new(RefCell::new(Vec::new()));
    store.set_fanout(|_| panic!("replaced fanout ran"));
    store.set_fanout({
        let log = log.clone();
        move |event| {
            assert_eq!(event.previous, (0, 1));
            assert_eq!(event.changed, ["live"]);
            assert!(event.live_only && !event.delivered);
            log.borrow_mut().push("fanout");
        }
    });
    let _part = store.subscribe_skipping(vec!["constructor"], {
        let log = log.clone();
        move |_| log.borrow_mut().push("part")
    });
    let _component = store.subscribe({
        let log = log.clone();
        move |_| log.borrow_mut().push("component")
    });
    let mut patch = StatePatch::default();
    patch.set("other", |state: &mut (i32, i32)| &mut state.0, 0);
    patch.set("live", |state| &mut state.1, 2);
    store.set(patch.clone(), false);
    store.set(patch, false);
    assert_eq!(store.get(), (0, 2));
    assert_eq!(writes(&store), 1);
    assert_eq!(*log.borrow(), ["component", "part", "fanout"]);
}

#[test]
fn touched_tracks_nullable_fields_lists_records_and_membership() {
    use serde_json::json;
    let before =
        json!({"field":null,"record":{"constructor":1,"same":2},"items":["a","b","c"],"old":true});
    let after = json!({"field":"one","items":["a","d","c"],"new":{"__proto__":true},"record":{"constructor":2,"same":2,"toString":3}});
    let mut heard = Vec::new();
    touched(
        before.as_object().unwrap(),
        after.as_object().unwrap(),
        |key| heard.push(key.to_owned()),
    );
    assert_eq!(
        heard,
        [
            "field",
            "field:null",
            "field:one",
            "items",
            "items:b",
            "items:d",
            "new",
            "new:__proto__",
            "record",
            "record:constructor",
            "record:toString",
            "#keys"
        ]
    );
    touched(
        after.as_object().unwrap(),
        after.clone().as_object().unwrap(),
        |_| panic!("unchanged record"),
    );
    assert!(same_slot_state(&after, &after.clone()));
    assert!(!same_slot_state(&before, &after));
}

#[test]
fn skipping_keys_does_not_skip_prototype_names() {
    let store = Store::new(false, []);
    let heard = Rc::new(std::cell::Cell::new(false));
    let _guard = store.subscribe_skipping(vec!["other"], {
        let heard = heard.clone();
        move |_| heard.set(true)
    });
    store.update(vec!["constructor"], false, |s| *s = true);
    assert!(heard.get());
}

#[gpui::test]
fn only_pending_controlled_requests_warn_after_the_deadline(cx: &mut TestAppContext) {
    use super::dev::{WARNINGS, enabled};
    if !enabled() {
        return;
    }
    WARNINGS.take();
    let instance = define_primitive::<Number>().create("p3", 0);
    let writer = create_change(instance.store().clone(), (), |s| s, |s, next| *s = next);
    writer.sync(Some(0));
    let request = |cx: &mut TestAppContext| {
        cx.update(|cx| {
            writer.request_for(
                instance.context(),
                "value",
                1,
                ReasonVocabulary::imperative(),
                cx,
                |_, _, _| {},
            )
        })
    };
    let advance = |cx: &mut TestAppContext, ms| {
        cx.executor().advance_clock(Duration::from_millis(ms));
        cx.run_until_parked();
    };
    assert!(request(cx));
    advance(cx, 1500);
    let messages = WARNINGS.take();
    assert_eq!(messages.len(), 1);
    assert!(
        messages[0]
            .contains("number#p3: asked for a change to `value` (`imperative`, `programmatic`)")
    );
    for delay in [0, 600] {
        assert!(request(cx));
        advance(cx, delay);
        writer.sync(Some(1));
        writer.sync(Some(0));
        advance(cx, 1500);
        assert!(WARNINGS.take().is_empty());
    }
    assert!(request(cx));
    instance.destroy();
    advance(cx, 1500);
    assert!(WARNINGS.take().is_empty());
}

#[gpui::test]
fn gauges_check_the_applied_name_once_after_labels_mount(cx: &mut TestAppContext) {
    use crate::{
        button::Button,
        meter::{Meter, MeterLabel, MeterValue},
        progress::{Progress, ProgressLabel},
    };
    use gpui::{ParentElement as _, div};
    if !dev::enabled() {
        return;
    }
    struct Gauges(bool);
    impl Render for Gauges {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .child(Button::new().aria_label("Context: 23% used").child(
                    Meter::new(23.).id("hidden").render(|mut props, _, _, _| {
                        props.attrs_mut().hidden = true;
                        props.apply(div())
                    }),
                ))
                .child(
                    Button::new()
                        .aria_label("Context")
                        .render(|mut props, _, _, _| {
                            props.attrs_mut().hidden = true;
                            props.apply(div())
                        })
                        .child(Meter::new(23.).id("nested")),
                )
                .child(Meter::new(23.).id("named").aria_label("Usage"))
                .child(
                    Meter::new(23.)
                        .id("labelled")
                        .child(MeterLabel::new().child("Disk")),
                )
                .child(
                    Progress::new()
                        .id("download")
                        .child(ProgressLabel::new().child("Download")),
                )
                .children(
                    self.0
                        .then(|| Meter::new(23.).id("visible").child(MeterValue::new())),
                )
                .children(
                    self.0
                        .then(|| Progress::new().id("blank").aria_label("   ")),
                )
        }
    }
    dev::WARNINGS.take();
    let (view, cx) = cx.add_window_view(|_, _| Gauges(false));
    crate::testing::settle(cx);
    assert_eq!(dev::WARNINGS.take(), Vec::<String>::new());
    view.update(cx, |view, cx| {
        view.0 = true;
        cx.notify();
    });
    crate::testing::settle(cx);
    let warnings = dev::WARNINGS.take();
    assert_eq!(warnings.len(), 2, "{warnings:?}");
    for (component, part) in [("meter", "Meter"), ("progress", "Progress")] {
        assert!(
            warnings.iter().any(|warning| warning.starts_with(component)
                && warning.ends_with(&format!(
                    "{part} has no accessible name. Add text or an aria-label."
                ))),
            "{warnings:?}"
        );
    }
    crate::testing::settle(cx);
    assert!(dev::WARNINGS.take().is_empty());
}

#[gpui::test]
#[cfg(debug_assertions)]
fn timeline_checks_the_applied_name_once_when_a_feed_binds(cx: &mut TestAppContext) {
    use crate::timeline::Timeline;
    use gpui::{ParentElement as _, div};
    if !dev::enabled() {
        return;
    }

    struct Timelines;
    impl Render for Timelines {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .child(Timeline::new().id("list"))
                .child(Timeline::new().id("named").feed(true).aria_label("Updates"))
                .child(
                    Timeline::new()
                        .id("hidden")
                        .feed(true)
                        .render(|mut props, _, _, _| {
                            props.attrs_mut().hidden = true;
                            props.apply(div())
                        }),
                )
                .child(Timeline::new().id("blank").feed(true).aria_label("  "))
        }
    }

    dev::WARNINGS.take();
    let (_, cx) = cx.add_window_view(|_, _| Timelines);
    crate::testing::settle(cx);
    let warnings = dev::WARNINGS.take();
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].starts_with("timeline#"));
    assert!(warnings[0].ends_with("Timeline has no accessible name. Add text or an aria-label."));
    crate::testing::settle(cx);
    assert!(dev::WARNINGS.take().is_empty());
}

#[gpui::test]
#[cfg(debug_assertions)]
fn accordion_warns_on_early_actions_and_single_mode_open_all(cx: &mut TestAppContext) {
    use crate::accordion::{AccordionApi, create_accordion_controller};
    if !dev::enabled() {
        return;
    }
    dev::WARNINGS.take();
    let controller = create_accordion_controller();
    cx.update(|cx| {
        assert!(!controller.is_open("a"));
        assert!(controller.get_value().is_empty());
        for _ in 0..2 {
            assert!(!controller.open("a", Default::default(), cx));
        }
        let api = define_primitive::<AccordionApi>().create("questions", Default::default());
        assert!(!api.open_all(Default::default(), cx));
    });
    assert_eq!(
        dev::WARNINGS.take(),
        [
            "open() was called before its component attached and did nothing.",
            "accordion#questions: openAll() needs an accordion with `multiple`."
        ]
    );
}
