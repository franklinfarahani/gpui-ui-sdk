mod groups;
mod live_options;
mod restore;

use super::*;
use crate::lists::{ListEntry, ListItem};
use gpui::TestAppContext;

fn frameworks() -> ListData {
    Rc::from([
        ListItem::new("next", "Next.js").into(),
        ListItem::new("astro", "Astro").into(),
    ])
}

fn single(value: impl Into<Value>) -> ComboboxSelection {
    ComboboxSelection::Single(Some(value.into()))
}

#[cfg(debug_assertions)]
#[gpui::test]
fn diagnostics_follow_the_selection_label_and_popup_on_one_root(cx: &mut TestAppContext) {
    use crate::kernel::dev::events::take;
    take("combobox");
    let (view, cx) = cx.add_window_view(|_, cx| {
        let options = ComboboxOptions::default()
            .items(frameworks())
            .debug(true)
            .on_open_change(|_, details| details.cancel());
        Combobox::new(options, cx)
    });
    let id = view.update_in(cx, |combo, window, cx| {
        assert!(combo.set_value(single("astro"), Default::default(), cx));
        assert!(!combo.set_value(single("astro"), Default::default(), cx));
        assert!(!combo.set_open(true, Default::default(), window, cx));
        combo.id().clone()
    });
    let events = take("combobox");
    if !crate::kernel::dev::enabled() {
        assert!(events.is_empty());
        return;
    }
    assert_eq!(events.len(), 4, "{events:?}");
    assert_eq!(events[0]["action"], "create");
    for (event, (key, value, canceled)) in events[1..].iter().zip([
        ("value", serde_json::json!("astro"), false),
        ("query", serde_json::json!("Astro"), false),
        ("open", serde_json::json!(true), true),
    ]) {
        assert_eq!(
            *event,
            serde_json::json!({
                "type":"change", "component":"combobox", "id":id.as_str(), "key":key,
                "value":value, "reason":"imperative", "source":"programmatic",
                "canceled":canceled, "controlled":false
            })
        );
    }
}

#[cfg(debug_assertions)]
#[gpui::test]
fn controlled_proposals_use_public_keys_and_end_with_the_owner(cx: &mut TestAppContext) {
    use crate::kernel::dev::events::take;
    let (_, cx) = cx.add_window_view(|_, _| gpui::Empty);
    take("combobox");
    let view = cx.new(|cx| {
        let mut options = ComboboxOptions::default()
            .item_to_value(|item| item.get::<SharedString>().unwrap().to_lowercase().into());
        options.multiple = true;
        options.value = Some(ComboboxSelection::Multiple(Vec::new()));
        options.open = Some(false);
        Combobox::new(options, cx)
    });
    view.update(cx, |combo, cx| {
        let request = ComboboxSelection::Multiple(vec!["Next".into(), "Astro".into()]);
        assert!(combo.set_value(request, Default::default(), cx));
        assert!(combo.get_value().values().is_empty());
    });
    cx.update(|_, _| drop(view));
    let events = take("combobox");
    if !crate::kernel::dev::enabled() {
        assert!(events.is_empty());
        return;
    }
    assert_eq!(events.len(), 3, "{events:?}");
    assert_eq!(
        events[0]["controlled"],
        serde_json::json!(["open", "value"])
    );
    assert_eq!(events[1]["controlled"], true);
    assert_eq!(events[1]["value"], serde_json::json!(["next", "astro"]));
    assert_eq!(events[2]["action"], "destroy");
    assert_eq!(events[2]["id"], events[0]["id"]);
    assert_eq!(events[2]["controlled"], events[0]["controlled"]);
}

#[gpui::test]
fn agent_keeps_the_configured_mode_when_a_controlled_selection_changes_shape(
    cx: &mut TestAppContext,
) {
    use crate::agent::Control;
    let (view, cx) = cx.add_window_view(|_, cx| {
        let mut options = ComboboxOptions::default().items(frameworks());
        options.multiple = true;
        Combobox::new(options, cx)
    });
    view.update_in(cx, |combo, window, cx| {
        combo.sync(Some(single("astro")), None, None, window, cx);
        let state = combo.inspect();
        assert_eq!(state.value, serde_json::json!(["astro"]));
    });
}

#[gpui::test]
fn a_canceled_choice_keeps_the_previous_label_in_the_native_editor(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|_, cx| {
        let mut options = ComboboxOptions::default()
            .items(frameworks())
            .on_value_change(|_, details| details.cancel());
        options.default_value = Some(single("astro"));
        Combobox::new(options, cx)
    });
    view.update_in(cx, |combo, window, cx| {
        combo.focus(window, cx);
        combo.set_query("ne", Default::default(), window, cx);
        combo.set_open(true, Default::default(), window, cx);
    });
    cx.simulate_keystrokes("down enter");
    view.read_with(cx, |combo, cx| {
        assert_eq!(combo.get_value(), &single("astro"));
        assert_eq!(combo.get_query(), "Astro");
        assert!(!combo.is_open());
        let editor = combo.input_controller().editor().unwrap();
        assert_eq!(editor.read(cx).value(), "Astro");
    });
}

#[gpui::test]
fn pressing_combobox_result_text_keeps_editor_focus_and_selection(cx: &mut TestAppContext) {
    use crate::text::{TextEditorAdapter, TextRange, text_field_adapter};
    use gpui::EntityInputHandler as _;

    let pointer_down = Rc::new(std::cell::Cell::new(false));
    let pressed_result_text = pointer_down.clone();
    let mut view = crate::testing::mount(cx, |_, cx| {
        let mut options = ComboboxOptions::default().items(frameworks());
        options.label = Some("Framework".into());
        let mut combobox = Combobox::new(options, cx);
        combobox.set_parts(
            ComboboxParts {
                item: Rc::new(move |item| {
                    let pressed_result_text = pressed_result_text.clone();
                    div().px_2().py_1().child(
                        div()
                            .debug_selector(|| "combobox-result-text".into())
                            .on_mouse_down(MouseButton::Left, move |_, _, _| {
                                pressed_result_text.set(true);
                            })
                            .child(item.label),
                    )
                }),
                ..Default::default()
            },
            cx,
        );
        combobox
    });
    let root = view.root().clone();
    view.context().update(|window, _| window.activate_window());
    root.update_in(view.context(), |combobox, window, cx| {
        combobox.focus(window, cx);
        assert!(combobox.set_query("Astro", Default::default(), window, cx));
        combobox.set_open(true, Default::default(), window, cx);
    });
    view.settle();
    let editor = view.read(|combobox, _, _| {
        assert!(combobox.is_open());
        assert_eq!(combobox.get_query(), "Astro");
        combobox.input_controller().editor().unwrap()
    });
    let adapter = text_field_adapter(&editor);
    let selection: TextRange = (2..4).into();
    view.context().update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.set_selected_text_range(2..4, window, cx);
        });
    });
    let check_selection = |window: &Window, cx: &App| {
        assert!(adapter.element(cx).unwrap().is_focused(window));
        assert_eq!(adapter.selection(window, cx), Some(selection));
        assert_eq!(editor.read(cx).value(), "Astro");
    };
    view.read(|_, window, cx| check_selection(window, cx));

    let at = view.part("combobox-result-text").unwrap();
    view.context()
        .simulate_mouse_down(at, MouseButton::Left, gpui::Modifiers::none());
    view.settle();
    assert!(pointer_down.get(), "the mouse down reached the result text");
    view.read(|combobox, window, cx| {
        assert!(combobox.is_open());
        assert_eq!(combobox.get_value(), &ComboboxSelection::Single(None));
        check_selection(window, cx);
    });

    // Press alone must leave the editor able to replace the same selection.
    view.type_text("x");
    view.read(|combobox, window, cx| {
        assert!(adapter.element(cx).unwrap().is_focused(window));
        assert_eq!(adapter.selection(window, cx), Some((3..3).into()));
        assert_eq!(editor.read(cx).value(), "Asxo");
        assert_eq!(combobox.get_query(), "Asxo");
    });
    view.context()
        .simulate_mouse_up(at, MouseButton::Left, gpui::Modifiers::none());
}

#[gpui::test]
fn new_data_updates_the_selected_label_until_the_editor_is_dirty(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|_, cx| {
        let options = ComboboxOptions {
            default_value: Some(single("astro")),
            ..Default::default()
        };
        Combobox::new(options, cx)
    });
    view.read_with(cx, |combo, _| assert_eq!(combo.get_query(), "astro"));
    view.update_in(cx, |combo, window, cx| {
        combo.focus(window, cx);
        combo.set_items(frameworks(), window, cx);
    });
    view.read_with(cx, |combo, cx| {
        assert_eq!(combo.get_query(), "Astro");
        let editor = combo.input_controller().editor().unwrap();
        assert_eq!(editor.read(cx).value(), "Astro");
    });
    view.update_in(cx, |combo, window, cx| {
        combo.set_items(
            Rc::from([ListEntry::from(ListItem::new("astro", "Astro 5"))]),
            window,
            cx,
        );
    });
    view.read_with(cx, |combo, _| assert_eq!(combo.get_query(), "Astro 5"));
    cx.simulate_keystrokes("end backspace backspace");
    view.update_in(cx, |combo, window, cx| {
        combo.set_items(
            Rc::from([ListEntry::from(ListItem::new("astro", "Astro 6"))]),
            window,
            cx,
        );
    });
    view.read_with(cx, |combo, cx| {
        assert_eq!(combo.get_query(), "Astro");
        assert_eq!(combo.get_value(), &single("astro"));
        let editor = combo.input_controller().editor().unwrap();
        assert_eq!(editor.read(cx).value(), "Astro");
    });
}

#[gpui::test]
fn delayed_data_resolves_a_selected_object_label_without_proposing_query_text(
    cx: &mut TestAppContext,
) {
    struct Project(u32);
    impl crate::kernel::ItemKey for Project {
        fn item_key(&self) -> SharedString {
            self.0.to_string().into()
        }
    }

    let changes = Rc::new(RefCell::new(Vec::new()));
    let (view, cx) = cx.add_window_view(|_, cx| {
        let changes = changes.clone();
        let mut options = ComboboxOptions::default()
            .is_item_equal_to_value(|item, selected| {
                item.get::<Project>().unwrap().0 == selected.get::<Project>().unwrap().0
            })
            .on_query_change(move |query, details| {
                changes.borrow_mut().push(query.clone());
                details.cancel();
            });
        options.value = Some(single(Project(2)));
        Combobox::new(options, cx)
    });
    crate::testing::settle(cx);
    view.read_with(cx, |combo, _| assert_eq!(combo.get_query(), "2"));
    view.update_in(cx, |combo, window, cx| {
        combo.set_items(
            Rc::from([
                ListItem::new(Project(1), "One").into(),
                ListItem::new(Project(2), "Two").into(),
            ]),
            window,
            cx,
        );
    });
    crate::testing::settle(cx);
    view.read_with(cx, |combo, cx| {
        assert_eq!(combo.get_value().values()[0].get::<Project>().unwrap().0, 2);
        assert_eq!(combo.get_query(), "Two");
        let editor = combo.input_controller().editor().unwrap();
        assert_eq!(editor.read(cx).value(), "Two");
    });
    assert!(changes.borrow().is_empty());
}

#[gpui::test]
fn controlled_query_moves_the_highlight_when_the_owner_applies_it(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|_, cx| {
        let options = ComboboxOptions::default()
            .items(frameworks())
            .default_open(true)
            .query("")
            .auto_highlight(ComboboxAutoHighlight::OnQuery);
        Combobox::new(options, cx)
    });
    view.update_in(cx, |combo, window, cx| {
        assert!(combo.set_query("ne", Default::default(), window, cx));
        assert_eq!(combo.get_query(), "");
        assert!(combo.get_highlighted(cx).is_none());
        combo.sync(None, Some("ne".into()), None, window, cx);
        assert_eq!(combo.get_query(), "ne");
        assert_eq!(combo.get_highlighted(cx), Some("next".into()));
        combo.sync(None, Some("as".into()), Some(false), window, cx);
        assert_eq!(combo.get_query(), "as");
        assert!(combo.get_highlighted(cx).is_none());
    });
}

#[gpui::test]
fn selection_limit_blocks_only_unchosen_rows_and_survives_replacement(cx: &mut TestAppContext) {
    let items = |more: bool| -> ListData {
        let mut items = vec![
            ListItem::new("apple", "Apple").into(),
            ListItem::new("banana", "Banana").into(),
            ListItem::new("grape", "Grape").disabled(true).into(),
        ];
        if more {
            items.push(ListItem::new("mango", "Mango").into());
        }
        items.into()
    };
    // Compare just the option fields exposed by the renderer.
    const AVAILABLE: (bool, bool, bool, bool) = (false, false, false, false);
    const SELECTED: (bool, bool, bool, bool) = (true, false, false, false);
    const BLOCKED: (bool, bool, bool, bool) = (false, true, true, false);
    let rendered = Rc::new(RefCell::new(std::collections::BTreeMap::new()));
    let (view, cx) = cx.add_window_view(|_, cx| {
        let mut options = ComboboxOptions::default()
            .items(items(false))
            .max_selected(2);
        options.multiple = true;
        let mut combo = Combobox::new(options, cx);
        let rows = rendered.clone();
        combo.set_parts(
            ComboboxParts {
                item: Rc::new(move |row| {
                    rows.borrow_mut().insert(
                        row.label.to_string(),
                        (row.selected, row.disabled, row.max_reached, row.highlighted),
                    );
                    div().h(px(24.)).child(row.label)
                }),
                ..Default::default()
            },
            cx,
        );
        combo
    });
    // A forced frame alone could hide a missing entity notification.
    let notified = Rc::new(Cell::new(false));
    let _watch = cx.update(|_, cx| {
        let notified = notified.clone();
        cx.observe(&view, move |_, _| notified.set(true))
    });
    let draw = |cx: &mut gpui::VisualTestContext| {
        if view.read_with(cx, |combo, _| combo.is_open()) {
            assert!(
                notified.replace(false),
                "open control did not signal the change"
            );
        }
        rendered.borrow_mut().clear();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        rendered.take()
    };
    view.update_in(cx, |combo, window, cx| {
        combo.focus(window, cx);
        combo.set_open(true, Default::default(), window, cx);
        assert!(combo.highlight(Some(&"apple".into()), window, cx));
    });
    let start = draw(cx);
    assert_eq!(start.len(), 3);
    assert_eq!(start["Apple"], (false, false, false, true));
    view.update_in(cx, |combo, window, cx| {
        assert!(combo.highlight(Some(&"banana".into()), window, cx));
        assert!(!combo.highlight(Some(&"grape".into()), window, cx));
        assert!(!combo.highlight(Some(&"gone".into()), window, cx));
        assert_eq!(combo.get_highlighted(cx), Some("banana".into()));
    });
    let moved = draw(cx);
    assert_eq!(moved["Apple"], AVAILABLE);
    assert_eq!(moved["Banana"], (false, false, false, true));
    assert_eq!(moved["Grape"], start["Grape"]);
    view.update_in(cx, |combo, window, cx| {
        assert!(combo.highlight(None, window, cx));
        assert_eq!(combo.get_highlighted(cx), None);
        assert!(combo.highlight(Some(&"apple".into()), window, cx));
        assert!(combo.set_query("a", Default::default(), window, cx));
    });
    assert_eq!(draw(cx), start);
    view.update_in(cx, |combo, window, cx| {
        assert!(combo.set_query("an", Default::default(), window, cx));
    });
    let filtered = draw(cx);
    assert_eq!(filtered.len(), 1);
    assert_eq!(filtered["Banana"], AVAILABLE);
    view.update_in(cx, |combo, window, cx| {
        assert_eq!(combo.get_highlighted(cx), None);
        assert!(combo.set_query("p", Default::default(), window, cx));
    });
    let visible = draw(cx);
    assert_eq!(visible.len(), 2);
    assert_eq!(visible["Apple"], AVAILABLE);
    assert_eq!(visible["Grape"], start["Grape"]);
    view.update_in(cx, |combo, window, cx| {
        assert!(combo.set_query("", Default::default(), window, cx));
    });
    assert_eq!(draw(cx).len(), 3);
    view.update_in(cx, |combo, window, cx| {
        assert!(combo.set_query("a", Default::default(), window, cx));
        combo.choose("apple".into(), None, window, cx);
        assert_eq!(combo.get_query(), "");
    });
    let one = draw(cx);
    assert_eq!(one["Apple"], SELECTED);
    view.update_in(cx, |combo, window, cx| {
        combo.choose("banana".into(), None, window, cx);
    });
    let full = draw(cx);
    assert_eq!(full["Apple"], one["Apple"]);
    assert_eq!(full["Banana"], SELECTED);
    assert_eq!(full["Grape"], BLOCKED);
    view.update_in(cx, |combo, window, cx| {
        combo.set_items(items(true), window, cx);
        assert!(!combo.highlight(Some(&"mango".into()), window, cx));
        combo.choose("mango".into(), None, window, cx);
        assert_eq!(
            combo.get_value().values(),
            &[Value::from("apple"), Value::from("banana")]
        );
    });
    let replaced = draw(cx);
    assert_eq!(replaced["Mango"], BLOCKED);
    let fresh = cx.new(|cx| {
        let mut options = ComboboxOptions::default()
            .items(items(true))
            .max_selected(2);
        options.multiple = true;
        options.default_value = Some(ComboboxSelection::Multiple(vec![
            "apple".into(),
            "banana".into(),
        ]));
        Combobox::new(options, cx)
    });
    fresh.read_with(cx, |combo, cx| {
        let results = combo.capture_results(cx);
        assert_eq!(results.rows.len(), replaced.len());
        for row in &*results.rows {
            let state = &row.state;
            assert_eq!(
                replaced[state.label.as_ref()],
                (
                    state.selected,
                    state.disabled,
                    state.max_reached,
                    state.highlighted
                )
            );
        }
    });
    for (label, state) in full {
        assert_eq!(replaced[&label], state);
    }
    view.update_in(cx, |combo, window, cx| {
        combo.choose("apple".into(), None, window, cx)
    });
    let released = draw(cx);
    assert_eq!(released["Apple"], AVAILABLE);
    assert_eq!(released["Banana"], replaced["Banana"]);
    assert_eq!(released["Grape"], (false, true, false, false));
    assert_eq!(released["Mango"], AVAILABLE);
    view.update_in(cx, |combo, window, cx| {
        combo.set_items(items(false), window, cx);
    });
    assert!(!draw(cx).contains_key("Mango"));
    view.update_in(cx, |combo, window, cx| {
        combo.set_items(items(true), window, cx);
        assert!(combo.set_query("e", Default::default(), window, cx));
    });
    assert_eq!(draw(cx), visible);
    view.update_in(cx, |combo, window, cx| {
        assert!(combo.set_query("an", Default::default(), window, cx));
    });
    view.read_with(cx, |combo, cx| {
        assert_eq!(
            combo.input_controller().editor().unwrap().read(cx).value(),
            "an"
        );
    });
    let late = draw(cx);
    assert_eq!(late.len(), 2);
    assert_eq!(late["Mango"], AVAILABLE);
    assert_eq!(late["Banana"], SELECTED);
    view.update_in(cx, |combo, window, cx| {
        assert!(combo.set_open(false, Default::default(), window, cx));
    });
    crate::testing::settle(cx);
    assert!(draw(cx).is_empty());
}

#[gpui::test]
fn hitting_the_selection_limit_preserves_navigation_and_existing_values(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|_, cx| {
        let mut options = ComboboxOptions::default()
            .items(Rc::from([
                ListItem::new("disabled", "Disabled").disabled(true).into(),
                ListItem::new("next", "Next.js").into(),
                ListItem::new("astro", "Astro").into(),
            ]))
            .max_selected(1);
        options.multiple = true;
        Combobox::new(options, cx)
    });
    view.update_in(cx, |combo, window, cx| combo.focus(window, cx));
    cx.simulate_keystrokes("down enter down");
    view.read_with(cx, |combo, cx| {
        assert_eq!(combo.get_highlighted(cx), Some("astro".into()));
        assert_eq!(combo.get_value().values(), &[Value::from("next")]);
    });
    cx.simulate_keystrokes("enter");
    view.read_with(cx, |combo, _| {
        assert_eq!(combo.get_value().values(), &[Value::from("next")]);
    });
    cx.simulate_keystrokes("escape backspace");
    view.read_with(cx, |combo, _| {
        assert!(combo.get_value().values().is_empty());
        assert!(!combo.is_open());
    });
    cx.simulate_keystrokes("down enter");
    view.read_with(cx, |combo, _| {
        assert_eq!(combo.get_value().values(), &[Value::from("next")]);
    });
}

#[gpui::test]
fn controlled_combobox_unmounts_and_completes_an_owner_close_once(cx: &mut TestAppContext) {
    let completed = Rc::new(RefCell::new(Vec::new()));
    let (view, cx) = cx.add_window_view(|_, cx| {
        let completed = completed.clone();
        let mut options = ComboboxOptions::default()
            .items(frameworks())
            .on_open_change_complete(move |open| completed.borrow_mut().push(open));
        options.open = Some(false);
        Combobox::new(options, cx)
    });
    crate::testing::settle(cx);
    for open in [true, false, false] {
        view.update_in(cx, |combo, window, cx| {
            combo.sync(None, None, Some(open), window, cx);
        });
        crate::testing::settle(cx);
        view.read_with(cx, |combo, _| {
            assert_eq!(combo.is_open(), open);
            assert_eq!(combo.popup.state().mounted, open);
        });
    }
    assert_eq!(*completed.borrow(), [true, false]);
}

#[gpui::test]
fn combobox_owner_close_uses_the_requested_reason_only_once(cx: &mut TestAppContext) {
    let changes = Rc::new(RefCell::new(Vec::new()));
    let (view, cx) = cx.add_window_view(|_, cx| {
        let changes = changes.clone();
        let mut options = ComboboxOptions::default()
            .items(frameworks())
            .auto_highlight(ComboboxAutoHighlight::Always)
            .on_query_change(move |query, details| {
                changes.borrow_mut().push((query.clone(), details.reason))
            });
        options.open = Some(true);
        Combobox::new(options, cx)
    });
    crate::testing::settle(cx);
    view.update_in(cx, |combo, window, cx| {
        assert!(combo.set_query("ap", Default::default(), window, cx));
        assert!(combo.close(
            ComboboxChangeOptions {
                reason: Some(ComboboxOpenChangeReason::EscapeKey),
                event: None,
            },
            window,
            cx
        ));
        assert!(combo.is_open());
        assert_eq!(combo.get_query(), "ap");
        combo.sync(None, None, Some(false), window, cx);
        assert!(combo.get_highlighted(cx).is_none());
        combo.sync(None, None, Some(true), window, cx);
        assert!(combo.get_highlighted(cx).is_some());
        assert!(combo.set_query("ba", Default::default(), window, cx));
        combo.sync(None, None, Some(false), window, cx);
    });
    crate::testing::settle(cx);
    assert_eq!(
        *changes.borrow(),
        [
            ("ap".into(), ComboboxQueryChangeReason::Imperative),
            ("".into(), ComboboxQueryChangeReason::EscapeKey),
            ("ba".into(), ComboboxQueryChangeReason::Imperative),
            ("".into(), ComboboxQueryChangeReason::Imperative),
        ]
    );
    view.read_with(cx, |combo, cx| {
        assert!(combo.get_highlighted(cx).is_none());
        assert_eq!(combo.get_query(), "");
        assert_eq!(
            combo.input_controller().editor().unwrap().read(cx).value(),
            ""
        );
    });
}

#[gpui::test]
fn escape_restores_the_selection_deleted_in_the_current_edit(cx: &mut TestAppContext) {
    let changes = Rc::new(std::cell::RefCell::new(Vec::new()));
    let recorded = changes.clone();
    let (view, cx) = cx.add_window_view(move |_, cx| {
        let mut options = ComboboxOptions::default()
            .items(frameworks())
            .default_open(true)
            .on_value_change(move |value, _| recorded.borrow_mut().push(value.clone()));
        options.default_value = Some(single("astro"));
        Combobox::new(options, cx)
    });
    view.update_in(cx, |combo, window, cx| combo.focus(window, cx));
    cx.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-a backspace"
    } else {
        "ctrl-a backspace"
    });
    view.read_with(cx, |combo, _| {
        assert_eq!(combo.get_value(), &ComboboxSelection::Single(None));
        assert_eq!(combo.get_query(), "");
    });
    assert_eq!(*changes.borrow(), [ComboboxSelection::Single(None)]);
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    view.read_with(cx, |combo, cx| {
        assert!(!combo.is_open());
        assert_eq!(combo.get_value(), &single("astro"));
        assert_eq!(combo.get_query(), "Astro");
        let editor = combo.input_controller().editor().unwrap();
        assert_eq!(editor.read(cx).value(), "Astro");
    });
    assert_eq!(
        *changes.borrow(),
        [ComboboxSelection::Single(None), single("astro")]
    );
}

#[gpui::test]
fn clearing_an_unselected_combobox_still_empties_its_query(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|_, cx| Combobox::new(ComboboxOptions::default(), cx));
    view.update_in(cx, |combo, window, cx| {
        combo.set_query("a search", Default::default(), window, cx);
        assert!(combo.clear(Default::default(), window, cx));
        assert_eq!(combo.get_query(), "");
    });
}

struct FormView {
    combo: Entity<Combobox>,
    submitted: Rc<RefCell<crate::form::FormData>>,
    form: crate::form::FormController,
}

impl Render for FormView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let submitted = self.submitted.clone();
        crate::form::Form::new()
            .controller(&self.form)
            .on_submit(move |data, _, _| {
                submitted.replace(data.clone());
            })
            .child(Combobox::bind(&self.combo))
    }
}

#[gpui::test]
fn native_form_submits_selected_keys_instead_of_search_text(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|_, cx| {
        let combo = cx.new(|cx| {
            let mut options = ComboboxOptions::default()
                .items(frameworks())
                .name(Some("framework".into()));
            options.default_value = Some(single("astro"));
            Combobox::new(options, cx)
        });
        FormView {
            combo,
            submitted: Rc::default(),
            form: crate::form::FormController::new(),
        }
    });
    view.update_in(cx, |view, window, cx| {
        view.combo.update(cx, |combo, cx| {
            combo.focus(window, cx);
            combo.set_query("unfinished search", Default::default(), window, cx);
        });
    });
    cx.simulate_keystrokes("enter");
    crate::testing::settle(cx);
    view.read_with(cx, |view, _| {
        assert_eq!(
            view.submitted
                .borrow()
                .get("framework")
                .and_then(crate::forms::FormValue::as_text)
                .map(AsRef::as_ref),
            Some("astro")
        );
    });
}

#[gpui::test]
fn closed_enter_uses_custom_text_without_choosing_a_hidden_highlight(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|_, cx| {
        let mut options = ComboboxOptions::default()
            .allow_custom_value(true)
            .auto_highlight(ComboboxAutoHighlight::Always)
            .items(Rc::from([
                ListItem::new("alpha", "alpha").into(),
                ListItem::new("alps", "alps").into(),
            ]))
            .on_open_change(|open, details| {
                if *open {
                    details.cancel();
                }
            });
        options.multiple = true;
        Combobox::new(options, cx)
    });
    view.update_in(cx, |combo, window, cx| combo.focus(window, cx));
    cx.simulate_keystrokes("a l down enter");
    view.read_with(cx, |combo, _| {
        assert!(!combo.is_open());
        assert_eq!(combo.get_value().values(), &[Value::from("al")]);
        assert_eq!(combo.get_query(), "");
    });
}

#[gpui::test]
fn clear_part_follows_the_locked_root_and_keep_mounted(cx: &mut TestAppContext) {
    let controller = create_combobox_controller();
    let (view, cx) = cx.add_window_view(|_, cx| {
        let mut options = ComboboxOptions::default()
            .items(frameworks())
            .read_only(true);
        options.controller = Some(controller.clone());
        options.default_value = Some(single("astro"));
        Combobox::new(options, cx)
    });
    let visible = |keep_mounted, disabled, cx: &App| {
        ComboboxClear::bind(
            crate::button::Button::new(),
            ComboboxClearState { disabled },
            ComboboxClearProps { keep_mounted },
            controller.clone(),
            cx,
        )
        .is_some()
    };
    cx.update(|_, cx| {
        assert!(!visible(false, false, cx));
        assert!(visible(true, false, cx));
        view.update(cx, |combo, _| combo.options.read_only = false);
        assert!(visible(false, false, cx));
        assert!(!visible(false, true, cx));
        view.update(cx, |combo, cx| combo.set_disabled(true, cx));
        assert!(!visible(false, false, cx));
    });
}

#[gpui::test]
fn clear_respects_read_only_and_vetoed_selection(cx: &mut TestAppContext) {
    let veto = Rc::new(Cell::new(false));
    let guard = veto.clone();
    let (view, cx) = cx.add_window_view(move |_, cx| {
        let mut options = ComboboxOptions::default()
            .items(frameworks())
            .read_only(true)
            .on_value_change(move |_, details| {
                if guard.get() {
                    details.cancel();
                }
            });
        options.default_value = Some(single("astro"));
        Combobox::new(options, cx)
    });
    view.update_in(cx, |combo, window, cx| {
        assert!(!combo.clear(Default::default(), window, cx));
        assert_eq!(combo.get_query(), "Astro");
        combo.options.read_only = false;
        veto.set(true);
        assert!(!combo.clear(Default::default(), window, cx));
        assert_eq!(combo.get_value(), &single("astro"));
        assert_eq!(combo.get_query(), "Astro");
        veto.set(false);
        assert!(combo.clear(Default::default(), window, cx));
        assert_eq!(combo.get_value(), &ComboboxSelection::Single(None));
        assert_eq!(combo.get_query(), "");
    });
}

#[gpui::test]
fn an_owner_veto_prevents_escape_from_restoring_a_deleted_value(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|_, cx| {
        let mut options = ComboboxOptions::default()
            .items(frameworks())
            .on_value_change(|value, details| {
                if !value.values().is_empty() {
                    details.cancel();
                }
            });
        options.default_value = Some(single("astro"));
        Combobox::new(options, cx)
    });
    view.update_in(cx, |combo, window, cx| combo.focus(window, cx));
    cx.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-a backspace"
    } else {
        "ctrl-a backspace"
    });
    view.read_with(cx, |combo, _| {
        assert_eq!(combo.get_value(), &ComboboxSelection::Single(None))
    });
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    view.read_with(cx, |combo, _| {
        assert!(!combo.is_open());
        assert_eq!(combo.get_value(), &ComboboxSelection::Single(None));
    });
}

#[gpui::test]
fn opening_arrows_respect_the_configured_highlight_policy(cx: &mut TestAppContext) {
    use ComboboxAutoHighlight::{Always, Off, Selected};
    for (policy, selected, first, second) in [
        (Off, Some("Todo"), "Backlog", "Todo"),
        (Always, Some("Todo"), "Todo", "Done"),
        (Always, None, "Backlog", "Todo"),
        (Selected, Some("Todo"), "Todo", "Done"),
        (Selected, None, "Backlog", "Todo"),
    ] {
        let (view, cx) = cx.add_window_view(|_, cx| {
            let mut options = ComboboxOptions::default()
                .items(Rc::from(["Backlog".into(), "Todo".into(), "Done".into()]))
                .auto_highlight(policy);
            options.default_value = selected.map(single);
            Combobox::new(options, cx)
        });
        view.update_in(cx, |combo, window, cx| {
            combo.focus(window, cx);
            if policy == Selected {
                combo.set_open(true, Default::default(), window, cx);
                assert_eq!(combo.get_highlighted(cx), selected.map(Value::from));
                if selected.is_none() {
                    combo.set_open(false, Default::default(), window, cx);
                }
            }
        });
        crate::testing::settle(cx);
        if policy != Selected || selected.is_none() {
            cx.simulate_keystrokes("down");
        }
        view.read_with(cx, |combo, cx| {
            assert!(combo.is_open());
            assert_eq!(combo.get_highlighted(cx), Some(first.into()), "{policy:?}");
        });
        cx.simulate_keystrokes("down");
        view.read_with(cx, |combo, cx| {
            assert_eq!(combo.get_highlighted(cx), Some(second.into()), "{policy:?}");
            assert_eq!(
                combo.get_value(),
                &ComboboxSelection::Single(selected.map(Value::from))
            );
        });
    }
}

#[gpui::test]
fn async_inline_completion_uses_only_results_for_the_current_edit(cx: &mut TestAppContext) {
    use crate::lists::AsyncOptionsOptions;
    use std::time::Duration;

    let (root, cx) = cx.add_window_view(|_, cx| {
        let options = ComboboxOptions {
            text_value: true,
            inline_complete: true,
            ..Default::default()
        };
        Combobox::new(options, cx)
    });
    root.update_in(cx, |combo, window, cx| {
        let source = cx.new(|cx| {
            AsyncOptions::new(
                AsyncOptionsOptions {
                    immediate: true,
                    debounce: Duration::from_millis(200),
                    load: Box::new(|query, _| {
                        Box::pin(async move {
                            let label = match query.as_str() {
                                "" | "ap" => "Apple",
                                "a" => "Apricot",
                                _ => return Ok(Vec::new().into()),
                            };
                            Ok(vec![ListItem::new(label, label).into()].into())
                        })
                    }),
                    ..Default::default()
                },
                cx,
            )
        });
        combo.connect_options(source, window, cx);
        combo.focus(window, cx);
    });
    cx.run_until_parked();
    cx.simulate_keystrokes("a");
    root.read_with(cx, |combo, cx| {
        let editor = combo.input_controller().editor().unwrap();
        assert_eq!(editor.read(cx).value(), "a");
        assert!(combo.list.read(cx).visible_rows().is_empty());
    });
    cx.executor().advance_clock(Duration::from_millis(200));
    cx.run_until_parked();
    root.read_with(cx, |combo, cx| {
        let editor = combo.input_controller().editor().unwrap();
        assert_eq!(combo.get_query(), "a");
        assert_eq!(editor.read(cx).value(), "apricot");
        assert_eq!(combo.get_highlighted(cx), Some("Apricot".into()));
    });
    cx.simulate_keystrokes("p");
    root.read_with(cx, |combo, cx| {
        let editor = combo.input_controller().editor().unwrap();
        assert_eq!(editor.read(cx).value(), "ap");
        assert!(combo.get_highlighted(cx).is_none());
    });
    cx.simulate_keystrokes("down enter");
    root.read_with(cx, |combo, _| assert_eq!(combo.get_query(), "ap"));
    cx.executor().advance_clock(Duration::from_millis(200));
    cx.run_until_parked();
    root.read_with(cx, |combo, cx| {
        let editor = combo.input_controller().editor().unwrap();
        assert_eq!(editor.read(cx).value(), "ap");
    });
}

#[gpui::test]
fn escape_restores_only_the_most_recent_deleted_value(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|_, cx| {
        let mut options = ComboboxOptions::default().items(frameworks());
        options.default_value = Some(single("astro"));
        Combobox::new(options, cx)
    });
    let erase = if cfg!(target_os = "macos") {
        "cmd-a backspace"
    } else {
        "ctrl-a backspace"
    };
    view.update_in(cx, |combo, window, cx| combo.focus(window, cx));
    cx.simulate_keystrokes(erase);
    view.update_in(cx, |combo, window, cx| {
        assert_eq!(combo.get_value(), &ComboboxSelection::Single(None));
        combo.clear(Default::default(), window, cx);
    });
    cx.simulate_keystrokes("n escape");
    view.read_with(cx, |combo, _| {
        assert_eq!(combo.get_value(), &ComboboxSelection::Single(None));
    });
    view.update(cx, |combo, cx| {
        combo.set_value(single("astro"), Default::default(), cx);
    });
    cx.run_until_parked();
    cx.simulate_keystrokes(erase);
    view.update(cx, |combo, cx| {
        combo.set_value(single("next"), Default::default(), cx);
    });
    cx.run_until_parked();
    cx.simulate_keystrokes(erase);
    cx.simulate_keystrokes("escape");
    view.read_with(cx, |combo, _| {
        assert_eq!(combo.get_value(), &single("next"));
        assert_eq!(combo.get_query(), "Next.js");
    });
}

fn multiple_fruits() -> ComboboxOptions {
    let mut options = ComboboxOptions::default().items(Rc::from([
        ListItem::new("apple", "Apple").into(),
        ListItem::new("banana", "Banana").into(),
        ListItem::new("cherry", "Cherry").disabled(true).into(),
        ListItem::new("orange", "Orange").into(),
    ]));
    options.multiple = true;
    options
}

#[gpui::test]
fn combobox_select_all_toggles_enabled_matches_in_order(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|_, cx| {
        let mut combo = Combobox::new(multiple_fruits(), cx);
        combo.set_parts(
            ComboboxParts {
                select_all: Some(Rc::new(|_| div().child("Select all"))),
                ..Default::default()
            },
            cx,
        );
        combo
    });
    view.update_in(cx, |combo, window, cx| combo.focus(window, cx));
    cx.simulate_keystrokes("down enter");
    let enabled: [Value; 3] = ["apple".into(), "banana".into(), "orange".into()];
    view.read_with(cx, |combo, cx| {
        let state = ComboboxSelectAll::state(combo, cx);
        assert!(state.checked && state.highlighted && !state.indeterminate);
        assert_eq!(combo.get_value().values(), enabled);
    });
    cx.simulate_keystrokes("enter");
    view.update(cx, |combo, cx| {
        assert!(combo.get_value().values().is_empty());
        assert!(combo.set_value(
            ComboboxSelection::Multiple(vec!["apple".into()]),
            Default::default(),
            cx
        ));
    });
    cx.simulate_keystrokes("a n down enter");
    view.read_with(cx, |combo, cx| {
        assert_eq!(combo.get_query(), "an");
        let state = ComboboxSelectAll::state(combo, cx);
        assert!(state.checked && state.highlighted && !state.indeterminate);
        assert_eq!(combo.get_value().values(), enabled);
    });
    cx.simulate_keystrokes("enter");
    view.read_with(cx, |combo, _| {
        assert_eq!(combo.get_value().values(), &["apple".into()])
    });
}

#[gpui::test]
fn combobox_select_all_rejects_a_bulk_choice_over_the_limit(cx: &mut TestAppContext) {
    let (view, cx) =
        cx.add_window_view(|_, cx| Combobox::new(multiple_fruits().max_selected(2), cx));
    view.update(cx, |combo, cx| {
        let state = ComboboxSelectAll::state(combo, cx);
        assert!(state.disabled && !state.indeterminate && !state.checked);
        combo.toggle_scoped_all(&SelectAllScope::All, None, cx);
        assert!(combo.get_value().values().is_empty());
        assert!(combo.set_value(
            ComboboxSelection::Multiple(vec!["banana".into()]),
            Default::default(),
            cx
        ));
        let state = ComboboxSelectAll::state(combo, cx);
        assert!(state.indeterminate && state.disabled && !state.checked);
        combo.toggle_scoped_all(&SelectAllScope::All, None, cx);
        assert_eq!(combo.get_value().values(), &["banana".into()]);
    });
}

#[gpui::test]
fn group_toggle_limits_changes_to_enabled_search_matches(cx: &mut TestAppContext) {
    let fruits = Rc::from([
        ListEntry::Group {
            label: "Citrus and mango".into(),
            items: vec![
                ListItem::new("orange", "Orange"),
                ListItem::new("mango", "Mango"),
                ListItem::new("lemon", "Lemon"),
            ],
        },
        ListEntry::Group {
            label: "Orchard".into(),
            items: vec![
                ListItem::new("apple", "Apple"),
                ListItem::new("banana", "Banana"),
                ListItem::new("plantain", "Plantain").disabled(true),
            ],
        },
    ]);
    let (view, cx) = cx.add_window_view(|_, cx| {
        let mut options = ComboboxOptions::default().items(fruits).max_selected(3);
        options.multiple = true;
        options.default_value = Some(ComboboxSelection::Multiple(vec!["apple".into()]));
        let mut combo = Combobox::new(options, cx);
        combo.set_parts(
            ComboboxParts {
                select_all: Some(Rc::new(|_| div().child("Select all"))),
                group_select_all: Some(Rc::new(|label, _| {
                    div()
                        .h(px(32.))
                        .debug_selector({
                            let label = label.clone();
                            move || format!("bulk-{label}")
                        })
                        .child(label)
                })),
                content: Rc::new(|| div().h(px(240.))),
                item: Rc::new(|row| div().h(px(25.)).child(row.label)),
                ..Default::default()
            },
            cx,
        );
        combo
    });
    view.update_in(cx, |combo, window, cx| combo.focus(window, cx));
    cx.simulate_keystrokes("a n");
    crate::testing::settle(cx);
    view.read_with(cx, |combo, cx| {
        assert!(ComboboxSelectAll::state(combo, cx).disabled);
    });
    cx.simulate_keystrokes("down enter");
    view.read_with(cx, |combo, cx| {
        let citrus = SelectAllScope::Group("group-0".into());
        let orchard = SelectAllScope::Group("group-1".into());
        let rows = combo.list.read(cx).visible_rows();
        assert_eq!(*combo.select_all_highlighted.borrow(), Some(citrus.clone()));
        assert!(ComboboxSelectAll::scoped_state(combo, &citrus, &rows).checked);
        assert!(ComboboxSelectAll::scoped_state(combo, &orchard, &rows).disabled);
        assert_eq!(
            combo.get_value().values(),
            &["apple".into(), "orange".into(), "mango".into()]
        );
        assert_eq!(combo.get_query(), "an");
    });
    cx.simulate_keystrokes("enter");
    view.read_with(cx, |combo, _| {
        assert_eq!(combo.get_value().values(), &["apple".into()])
    });
    #[cfg(debug_assertions)]
    {
        crate::testing::settle(cx);
        let orchard = cx.debug_bounds("bulk-Orchard").unwrap().center();
        cx.simulate_click(orchard, gpui::Modifiers::default());
    }
    #[cfg(not(debug_assertions))]
    view.update(cx, |combo, cx| {
        combo.toggle_scoped_all(&SelectAllScope::Group("group-1".into()), None, cx);
    });
    view.read_with(cx, |combo, _| {
        assert_eq!(
            combo.get_value().values(),
            &["apple".into(), "banana".into()]
        );
    });
    view.update_in(cx, |combo, window, cx| {
        combo.set_query("ba", Default::default(), window, cx);
        assert!(ComboboxSelectAll::state(combo, cx).checked);
        combo.toggle_scoped_all(&SelectAllScope::All, None, cx);
        assert_eq!(combo.get_value().values(), &["apple".into()]);
        combo.set_query("or", Default::default(), window, cx);
        combo.toggle_scoped_all(&SelectAllScope::All, None, cx);
        assert_eq!(
            combo.get_value().values(),
            &["apple".into(), "orange".into()]
        );
    });
}

#[gpui::test]
fn editing_text_filters_rows_and_replacing_items_clears_the_highlight(cx: &mut TestAppContext) {
    let queries = Rc::new(std::cell::RefCell::new(Vec::new()));
    let recorded = queries.clone();
    let (root, cx) = cx.add_window_view(move |_, cx| {
        let mut options = ComboboxOptions::default()
            .items(Rc::from([
                ListItem::new("apple", "Apple").into(),
                ListItem::new("apricot", "Apricot").into(),
                ListItem::new("banana", "Banana").into(),
            ]))
            .on_query_change(move |query, _| recorded.borrow_mut().push(query.clone()));
        options.text_value = true;
        Combobox::new(options, cx)
    });
    root.update_in(cx, |combo, window, cx| combo.focus(window, cx));
    cx.simulate_keystrokes("a p down");
    assert_eq!(
        queries.borrow().last().map(SharedString::as_ref),
        Some("ap")
    );
    root.read_with(cx, |combo, cx| {
        assert_eq!(combo.get_query(), "ap");
        assert!(combo.is_open());
        let rows = combo.list.read(cx).visible_rows();
        assert_eq!(
            rows.iter()
                .map(|row| row.label.as_ref())
                .collect::<Vec<_>>(),
            ["Apple", "Apricot"]
        );
        assert_eq!(combo.get_highlighted(cx), Some("apple".into()));
    });
    let deliveries = Rc::new(RefCell::new(Vec::new()));
    let _watch = cx.update(|_, cx| {
        let deliveries = deliveries.clone();
        cx.observe(&root, move |root, cx| {
            let combo = root.read(cx);
            let rows = combo.list.read(cx).visible_rows();
            deliveries.borrow_mut().push((
                combo.get_highlighted(cx),
                rows.iter().map(|row| row.label.clone()).collect::<Vec<_>>(),
            ));
        })
    });
    root.update_in(cx, |combo, window, cx| {
        combo.set_items(Rc::from([ListItem::new("snap", "Snap").into()]), window, cx);
        assert_eq!(combo.get_highlighted(cx), None);
    });
    assert_eq!(
        deliveries.borrow().as_slice(),
        &[(None, vec![SharedString::from("Snap")])]
    );
}

#[gpui::test]
fn replacement_suggestions_and_select_all_discard_the_old_suffix(cx: &mut TestAppContext) {
    let (root, cx) = cx.add_window_view(|_, cx| {
        let mut options =
            ComboboxOptions::default()
                .items(Rc::from([ListItem::new("black", "blackberry").into()]));
        options.text_value = true;
        options.inline_complete = true;
        Combobox::new(options, cx)
    });
    root.update_in(cx, |combo, window, cx| combo.focus(window, cx));
    cx.simulate_keystrokes("b");
    root.update_in(cx, |combo, window, cx| {
        combo.set_items(
            Rc::from([ListItem::new("blue", "blueberry").into()]),
            window,
            cx,
        );
    });
    cx.simulate_keystrokes("right escape");
    root.read_with(cx, |combo, _| assert_eq!(combo.get_query(), "blueberry"));
    root.update_in(cx, |combo, window, cx| {
        combo.set_query("", Default::default(), window, cx);
    });
    cx.simulate_keystrokes(if cfg!(target_os = "macos") {
        "b cmd-a x"
    } else {
        "b ctrl-a x"
    });
    root.read_with(cx, |combo, _| assert_eq!(combo.get_query(), "x"));
}

#[gpui::test]
fn custom_text_is_trimmed_and_proposed_as_input_once_on_enter_or_close(cx: &mut TestAppContext) {
    for enter in [true, false] {
        let changes = Rc::new(RefCell::new(Vec::new()));
        let (view, cx) = cx.add_window_view(|_, cx| {
            let changes = changes.clone();
            Combobox::new(
                ComboboxOptions::default()
                    .allow_custom_value(true)
                    .on_value_change(move |value, details| {
                        changes.borrow_mut().push((
                            value.clone(),
                            details.reason,
                            matches!(details.event, Some(InputEvent::Key(_))),
                        ));
                    }),
                cx,
            )
        });
        view.update_in(cx, |combo, window, cx| {
            combo.focus(window, cx);
            combo.set_query("  Librarian  ", Default::default(), window, cx);
            combo.set_open(true, Default::default(), window, cx);
            if !enter {
                combo.close(Default::default(), window, cx);
            }
        });
        if enter {
            cx.simulate_keystrokes("enter");
        }
        crate::testing::settle(cx);
        assert_eq!(
            changes.take(),
            [(
                single("Librarian"),
                ComboboxValueChangeReason::InputChange,
                enter
            )]
        );
        view.read_with(cx, |combo, _| {
            assert_eq!(combo.get_value(), &single("Librarian"));
            assert!(!combo.is_open());
        });
    }
}

#[gpui::test]
fn enter_chooses_an_exact_label_before_treating_the_text_as_custom(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|_, cx| {
        Combobox::new(
            ComboboxOptions::default()
                .items(frameworks())
                .allow_custom_value(true),
            cx,
        )
    });
    view.update_in(cx, |combo, window, cx| {
        combo.focus(window, cx);
        combo.set_query("NEXT.js", Default::default(), window, cx);
        combo.set_open(true, Default::default(), window, cx);
        assert!(combo.get_highlighted(cx).is_none());
    });
    cx.simulate_keystrokes("enter");
    view.read_with(cx, |combo, _| {
        assert_eq!(combo.get_value(), &single("next"));
        assert_eq!(combo.get_query(), "Next.js");
    });
}

#[gpui::test]
fn a_disabled_exact_label_is_not_accepted_as_free_text_on_enter(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|_, cx| {
        Combobox::new(
            ComboboxOptions::default()
                .items(Rc::from([ListItem::new("unavailable", "  Café  ")
                    .disabled(true)
                    .into()]))
                .allow_custom_value(true),
            cx,
        )
    });
    view.update_in(cx, |combo, window, cx| {
        combo.focus(window, cx);
        combo.set_query("cafe", Default::default(), window, cx);
        combo.set_open(true, Default::default(), window, cx);
    });
    cx.simulate_keystrokes("enter");
    view.read_with(cx, |combo, _| {
        assert!(combo.get_value().values().is_empty());
        assert_eq!(combo.get_query(), "cafe");
        assert!(combo.is_open());
    });
}

#[gpui::test]
fn submitting_an_existing_custom_chip_keeps_it_and_clears_the_editor(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|_, cx| {
        let mut options = ComboboxOptions::default()
            .allow_custom_value(true)
            .on_value_change(|_, _| panic!("a duplicate chip must not request a selection change"));
        options.multiple = true;
        options.default_value = Some(ComboboxSelection::Multiple(vec!["Librarian".into()]));
        Combobox::new(options, cx)
    });
    view.update_in(cx, |combo, window, cx| {
        combo.focus(window, cx);
        combo.set_query("Librarian", Default::default(), window, cx);
    });
    cx.simulate_keystrokes("enter");
    view.read_with(cx, |combo, _| {
        assert_eq!(combo.get_value().values(), &[Value::from("Librarian")]);
        assert_eq!(combo.get_query(), "");
    });
}

#[gpui::test]
fn rejected_custom_value_on_blur_restores_the_selected_label(cx: &mut TestAppContext) {
    let (root, cx) = cx.add_window_view(|_, cx| {
        let mut options = ComboboxOptions::default()
            .items(frameworks())
            .allow_custom_value(true)
            .on_value_change(|_, details| details.cancel());
        options.default_value = Some(single("astro"));
        Combobox::new(options, cx)
    });
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    root.update_in(cx, |combo, window, cx| combo.focus(window, cx));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.simulate_keystrokes("end r");
    root.read_with(cx, |combo, _| {
        assert_eq!(combo.get_query(), "Astror");
        assert!(combo.is_open());
    });
    cx.update(|window, cx| {
        window.blur(cx);
        window.draw(cx).clear(cx);
    });
    cx.run_until_parked();
    root.read_with(cx, |combo, cx| {
        assert!(!combo.is_open());
        assert_eq!(combo.get_query(), "Astro");
        assert_eq!(combo.get_value(), &single("astro"));
        let editor = combo.input_controller().editor().unwrap();
        assert_eq!(editor.read(cx).value(), "Astro");
    });
}

#[gpui::test]
fn async_creation_preserves_a_reopened_popup_and_new_text(cx: &mut TestAppContext) {
    for (multiple, controlled) in [(false, false), (false, true), (true, false)] {
        let proposals = Rc::new(RefCell::new(Vec::new()));
        let observed = proposals.clone();
        let executor = cx.executor();
        let (root, cx) = cx.add_window_view(move |_, cx| {
            let mut options = ComboboxOptions::default()
                .items(Rc::from([ListItem::new("kiwifruit", "Kiwifruit").into()]))
                .auto_highlight(ComboboxAutoHighlight::Always)
                .on_open_change(move |open, _| observed.borrow_mut().push(*open));
            options.multiple = multiple;
            let mut combo = Combobox::new(options, cx);
            combo.set_parts(
                ComboboxParts {
                    create: Some((
                        ComboboxCreateProps {
                            min_length: 2,
                            on_create: Rc::new(move |query| {
                                assert_eq!(query, "Kiwi");
                                let timer = executor.timer(Duration::from_millis(20));
                                Box::pin(async move {
                                    timer.await;
                                    Ok(None)
                                })
                            }),
                        },
                        Rc::new(|state| div().child(state.query)),
                    )),
                    ..Default::default()
                },
                cx,
            );
            combo
        });
        root.update_in(cx, |combo, window, cx| combo.focus(window, cx));
        cx.simulate_keystrokes("K i w i down enter");
        root.update_in(cx, |combo, window, cx| {
            assert!(combo.create_task.is_some());
            combo.create(None, window, cx);
            if controlled {
                combo.sync(None, None, Some(false), window, cx);
                combo.sync(None, None, Some(true), window, cx);
            } else if multiple {
                combo.set_query("Ast", Default::default(), window, cx);
            } else {
                combo.set_open(false, Default::default(), window, cx);
                combo.set_open(true, Default::default(), window, cx);
            }
        });
        proposals.borrow_mut().clear();
        cx.executor().advance_clock(Duration::from_millis(20));
        cx.run_until_parked();
        assert!(
            proposals.borrow().is_empty(),
            "a stale create requested another close"
        );
        root.read_with(cx, |combo, _| {
            assert!(combo.create_task.is_none());
            assert!(combo.get_value().values().is_empty());
            if multiple {
                assert_eq!(combo.get_query(), "Ast");
            } else {
                assert!(combo.is_open());
            }
        });
    }
}

#[gpui::test]
fn combobox_pages_stop_at_the_edges_but_arrows_wrap(cx: &mut TestAppContext) {
    let letters: ListData = ('a'..='l')
        .map(|letter| {
            let label = SharedString::from(letter.to_string());
            ListItem::new(label.clone(), label).into()
        })
        .collect::<Vec<_>>()
        .into();
    let (view, cx) =
        cx.add_window_view(|_, cx| Combobox::new(ComboboxOptions::default().items(letters), cx));
    view.update_in(cx, |combo, window, cx| combo.focus(window, cx));
    for (keys, expected) in [
        ("up", "l"),
        ("pagedown", "l"),
        ("pageup", "b"),
        ("pageup", "a"),
        ("up", "l"),
    ] {
        cx.simulate_keystrokes(keys);
        view.read_with(cx, |combo, cx| {
            assert_eq!(combo.get_highlighted(cx), Some(expected.into()), "{keys}")
        });
    }
}

#[gpui::test]
fn clearing_a_controlled_combobox_query_clears_its_selection(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|_, cx| {
        let mut options = ComboboxOptions::default().items(frameworks());
        options.default_value = Some(single("astro"));
        options.query = Some("Astro".into());
        Combobox::new(options, cx)
    });
    view.update_in(cx, |combo, w, cx| combo.focus(w, cx));
    cx.simulate_keystrokes("ctrl-a backspace");
    view.update_in(cx, |combo, w, cx| {
        assert_eq!(combo.get_query(), "Astro");
        assert_eq!(combo.get_value(), &ComboboxSelection::Single(None));
        combo.sync(None, Some("".into()), None, w, cx);
        assert_eq!(combo.get_value(), &ComboboxSelection::Single(None));
    });
}

#[gpui::test]
fn sheet_keeps_the_query_when_the_editor_loses_focus_to_nothing(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|_, cx| {
        let mut options = ComboboxOptions::default()
            .items(frameworks())
            .default_open(true);
        options.presentation = Some(ComboboxPresentation::Sheet);
        Combobox::new(options, cx)
    });
    cx.update(|window, _| window.activate_window());
    crate::testing::settle(cx);
    view.update_in(cx, |combo, window, cx| combo.focus(window, cx));
    crate::testing::settle(cx);
    cx.simulate_keystrokes("a s");
    crate::testing::settle(cx);
    view.read_with(cx, |combo, _| assert_eq!(combo.get_query(), "as"));
    cx.update(|window, cx| window.blur(cx));
    crate::testing::settle(cx);
    view.read_with(cx, |combo, _| {
        assert!(combo.is_open());
        assert_eq!(combo.get_query(), "as");
    });
}

#[gpui::test]
fn combobox_focus_out_emits_a_single_close(cx: &mut TestAppContext) {
    let closes = Rc::new(Cell::new(0));
    let attempts = closes.clone();
    let (view, cx) = cx.add_window_view(|_, cx| {
        let options = ComboboxOptions::default()
            .items(frameworks())
            .default_open(true)
            .on_open_change(move |open, details| {
                assert!(!open);
                assert_eq!(details.reason, ComboboxOpenChangeReason::FocusOut);
                let n = attempts.get();
                attempts.set(n + 1);
                if n == 0 {
                    details.cancel();
                }
            });
        Combobox::new(options, cx)
    });
    cx.update(|w, _| w.activate_window());
    for i in 1..=2 {
        view.update_in(cx, |combo, w, cx| combo.focus(w, cx));
        crate::testing::settle(cx);
        cx.update(|w, cx| w.blur(cx));
        crate::testing::settle(cx);
        assert_eq!(closes.get(), i);
        assert_eq!(view.read_with(cx, |combo, _| combo.is_open()), i == 1);
    }
}

#[gpui::test]
fn anchored_combobox_allows_tab_out_of_its_popup_and_reports_focus_out(cx: &mut TestAppContext) {
    struct Host {
        input: Entity<Combobox>,
        next: FocusHandle,
    }

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().child(self.input.clone()).child(
                div()
                    .id("next-control")
                    .track_focus(&self.next)
                    .child("Next field"),
            )
        }
    }

    let requests = Rc::new(RefCell::new(Vec::new()));
    let (host, cx) = cx.add_window_view(|_, cx| Host {
        input: cx.new(|cx| {
            let requests = requests.clone();
            let mut combo = Combobox::new(
                ComboboxOptions::default()
                    .default_open(true)
                    .items(frameworks())
                    .on_open_change(move |open, details| {
                        requests.borrow_mut().push((*open, details.reason));
                        if !*open && details.reason == ComboboxOpenChangeReason::FocusOut {
                            details.cancel();
                        }
                    }),
                cx,
            );
            combo.set_parts(
                ComboboxParts {
                    input_placement: ComboboxInputPlacement::Popup,
                    ..Default::default()
                },
                cx,
            );
            combo
        }),
        // Place the outside control after the popup editor even though
        // deferred popup painting adds that editor after ordinary siblings.
        next: cx.focus_handle().tab_index(1).tab_stop(true),
    });
    crate::testing::settle(cx);
    let input = host.read_with(cx, |host, _| host.input.clone());
    input.update_in(cx, |combo, window, cx| {
        assert_eq!(combo.popup.state().modal, Modal::None);
        combo.focus(window, cx);
    });
    crate::testing::settle(cx);
    cx.update(|window, cx| {
        let editor = input.read(cx).input_controller().editor().unwrap();
        assert!(editor.read(cx).focus().is_focused(window));
    });
    cx.simulate_keystrokes("tab");
    crate::testing::settle(cx);
    cx.update(|window, cx| {
        assert!(host.read(cx).next.is_focused(window));
        assert!(input.read(cx).is_open());
    });
    assert_eq!(
        requests.borrow().as_slice(),
        &[(false, ComboboxOpenChangeReason::FocusOut)]
    );
}

#[gpui::test]
fn external_autocomplete_text_replaces_the_filter(cx: &mut TestAppContext) {
    let (root, cx) = cx.add_window_view(|_, cx| {
        let mut options = ComboboxOptions::default().items(frameworks());
        options.text_value = true;
        Combobox::new(options, cx)
    });
    root.update_in(cx, |combo, window, cx| {
        assert!(combo.set_query("astr", Default::default(), window, cx));
        let rows = combo.list.read(cx).visible_rows();
        assert_eq!(
            rows.iter().map(|row| row.key.as_ref()).collect::<Vec<_>>(),
            ["astro"]
        );
    });
}

#[gpui::test]
fn projection_create_yields_to_late_results_and_can_be_cleared_by_the_controller(
    cx: &mut TestAppContext,
) {
    let controller = create_combobox_controller();
    let (root, cx) = cx.add_window_view(|_, cx| {
        let mut options = ComboboxOptions::default()
            .default_open(true)
            .auto_highlight(ComboboxAutoHighlight::OnQuery);
        options.controller = Some(controller.clone());
        let mut combo = Combobox::new(options, cx);
        combo.set_parts(
            ComboboxParts {
                create: Some((
                    ComboboxCreateProps {
                        min_length: 2,
                        on_create: Rc::new(|_| panic!("creation must not run")),
                    },
                    Rc::new(|state| div().child(state.query)),
                )),
                ..Default::default()
            },
            cx,
        );
        combo
    });
    cx.update(|window, cx| {
        assert!(controller.set_query("ap", Default::default(), window, cx));
        assert_eq!(controller.get_highlighted(cx), None);
        assert!(controller.highlight(None, window, cx));
        assert!(!controller.highlight(None, window, cx));
    });
    root.update_in(cx, |combo, window, cx| {
        assert!(!combo.create_state().unwrap().highlighted);
        assert!(combo.set_query("app", Default::default(), window, cx));
        assert!(combo.create_state().unwrap().highlighted);
        combo.set_items(Rc::from(["Apple".into()]), window, cx);
        assert_eq!(combo.get_highlighted(cx), Some("Apple".into()));
        assert!(!combo.create_state().unwrap().highlighted);
    });
}

#[gpui::test]
fn projection_policy_changes_keep_manual_highlights_and_stop_tracking_when_off(
    cx: &mut TestAppContext,
) {
    let (view, cx) = cx.add_window_view(|_, cx| {
        Combobox::new(
            ComboboxOptions::default()
                .items(frameworks())
                .default_open(true),
            cx,
        )
    });
    view.update_in(cx, |combo, window, cx| {
        assert!(combo.highlight(Some(&"astro".into()), window, cx));
        combo.set_auto_highlight(ComboboxAutoHighlight::Always, window, cx);
        assert_eq!(combo.get_highlighted(cx), Some("astro".into()));
        combo.set_items(Rc::from(["Apple".into(), "Pear".into()]), window, cx);
        assert_eq!(combo.get_highlighted(cx), Some("Apple".into()));
        combo.set_auto_highlight(ComboboxAutoHighlight::Off, window, cx);
        combo.set_items(Rc::from(["Orange".into(), "Apple".into()]), window, cx);
        assert_eq!(combo.get_highlighted(cx), Some("Apple".into()));
    });
}

#[gpui::test]
fn projection_selected_uses_list_order_and_prefers_the_search_result(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|_, cx| {
        let mut options = ComboboxOptions::default()
            .default_open(true)
            .auto_highlight(ComboboxAutoHighlight::Selected);
        options.multiple = true;
        options.default_value = Some(ComboboxSelection::Multiple(vec![
            "Apricot".into(),
            "Apple".into(),
        ]));
        Combobox::new(options, cx)
    });
    view.update_in(cx, |combo, window, cx| {
        assert_eq!(combo.get_highlighted(cx), None);
        combo.set_items(
            Rc::from(["Apex".into(), "Apple".into(), "Apricot".into()]),
            window,
            cx,
        );
        assert_eq!(combo.get_highlighted(cx), Some("Apple".into()));
        assert!(combo.set_query("ap", Default::default(), window, cx));
        assert_eq!(combo.get_highlighted(cx), Some("Apex".into()));
        assert!(combo.set_query("", Default::default(), window, cx));
        assert_eq!(combo.get_highlighted(cx), Some("Apple".into()));
    });
}

#[gpui::test]
fn projection_opening_a_filtered_list_picks_the_first_match_before_the_selection(
    cx: &mut TestAppContext,
) {
    for mode in [
        ComboboxAutoHighlight::OnQuery,
        ComboboxAutoHighlight::Selected,
        ComboboxAutoHighlight::Always,
    ] {
        let (view, cx) = cx.add_window_view(|_, cx| {
            let mut options = ComboboxOptions::default()
                .items(Rc::from(["Apple".into(), "Apricot".into()]))
                .query("ap")
                .default_open(true)
                .auto_highlight(mode);
            options.default_value = Some(single("Apricot"));
            Combobox::new(options, cx)
        });
        view.read_with(cx, |combo, cx| {
            assert_eq!(combo.get_highlighted(cx), Some("Apple".into()), "{mode:?}")
        });
    }
}

#[gpui::test]
fn combobox_retries_automatic_highlight_but_retains_keyboard_highlight(cx: &mut TestAppContext) {
    let (root, cx) = cx.add_window_view(|_, cx| {
        Combobox::new(
            ComboboxOptions::default()
                .items(Rc::from([ListItem::new("ada", "Ada").into()]))
                .default_open(true)
                .auto_highlight(ComboboxAutoHighlight::Always),
            cx,
        )
    });
    root.update_in(cx, |combo, window, cx| combo.focus(window, cx));
    cx.simulate_keystrokes("a");
    let replace = |cx: &mut gpui::VisualTestContext, values: &[&'static str], expected: &str| {
        root.update_in(cx, |combo, window, cx| {
            combo.set_items(
                values.iter().map(|&value| value.into()).collect(),
                window,
                cx,
            );
            assert_eq!(
                combo.get_highlighted(cx),
                Some(Value::from(expected.to_owned()))
            );
        });
    };
    root.update_in(cx, |combo, window, cx| {
        combo.set_items(Rc::from(["Bob".into()]), window, cx);
        assert_eq!(combo.get_highlighted(cx), None);
    });
    replace(cx, &["Ada", "Anna"], "Ada");
    replace(cx, &["Ava", "Ada"], "Ava");
    cx.simulate_keystrokes("down");
    root.read_with(cx, |combo, cx| {
        assert_eq!(combo.get_highlighted(cx), Some("Ada".into()))
    });
    replace(cx, &["Ava", "Ada", "Anna"], "Ada");
    cx.simulate_keystrokes("up");
    root.read_with(cx, |combo, cx| {
        assert_eq!(combo.get_highlighted(cx), Some("Ava".into()))
    });
    replace(cx, &["Grace", "Ava"], "Ava");
}

#[gpui::test]
fn combobox_chips_expose_native_group_and_toolbar_names(cx: &mut TestAppContext) {
    struct ChipField(Entity<Combobox>);
    impl Render for ChipField {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            crate::field::Field::new()
                .name("frameworks")
                .child(crate::field::FieldLabel::new().child("Frameworks"))
                .child(Combobox::bind(&self.0))
        }
    }

    for custom in [None, Some("Chosen frameworks")] {
        let (_, cx) = cx.add_window_view(|_, cx| {
            let combo = cx.new(|cx| {
                let mut combo = Combobox::new(
                    ComboboxOptions {
                        multiple: true,
                        default_value: Some(ComboboxSelection::Multiple(vec!["astro".into()])),
                        ..Default::default()
                    }
                    .items(frameworks()),
                    cx,
                );
                combo.set_parts(
                    ComboboxParts {
                        chips_label: custom.map(Into::into),
                        chip: Some(Rc::new(|state, remove| {
                            let label = format!("Remove {}", state.label);
                            div()
                                .child(state.label)
                                .child(remove.bind(div().child("×"), label))
                        })),
                        ..Default::default()
                    },
                    cx,
                );
                combo
            });
            ChipField(combo)
        });
        cx.simulate_accessibility_activation();
        crate::testing::settle(cx);
        let json = cx
            .update(|window, _| window.debug_a11y_tree_json())
            .unwrap();
        let tree: serde_json::Value = serde_json::from_str(&json).unwrap();
        let nodes = tree["nodes"].as_object().unwrap();
        let named = |role, label| {
            nodes
                .values()
                .any(|node| node["aria"]["role"] == role && node["aria"]["label"] == label)
        };
        assert!(named("Group", "Astro"), "{json}");
        assert!(named("Toolbar", custom.unwrap_or("Frameworks")), "{json}");
    }
}

#[gpui::test]
fn creation_checks_hidden_group_labels_and_ignores_an_unedited_value(cx: &mut TestAppContext) {
    let (root, cx) = cx.add_window_view(|_, cx| {
        let mut options = ComboboxOptions::default().items(Rc::from([ListEntry::Group {
            label: "Cities".into(),
            items: vec![ListItem::new("montreal", "Montréal")],
        }]));
        options.filter = ListFilter::Custom(Rc::new(|_, _| false));
        options.default_value = Some(single("Existing"));
        let mut combo = Combobox::new(options, cx);
        combo.set_parts(
            ComboboxParts {
                create: Some((
                    ComboboxCreateProps {
                        min_length: 2,
                        on_create: Rc::new(|_| panic!("a hidden match must not be created")),
                    },
                    Rc::new(|state| div().child(state.query)),
                )),
                ..Default::default()
            },
            cx,
        );
        combo
    });
    root.update_in(cx, |combo, window, cx| {
        assert_eq!(combo.get_query(), "Existing");
        assert!(combo.create_state().is_none());
        combo.set_query("montreal", Default::default(), window, cx);
        assert!(combo.list.read(cx).visible_rows().is_empty());
        assert!(combo.create_state().is_none());
        combo.create(None, window, cx);
        combo.set_query("Vancouver", Default::default(), window, cx);
        assert_eq!(combo.create_state().unwrap().query, "Vancouver");
    });
}

#[gpui::test]
fn combobox_async_creation_rejects_retries_and_cancels(cx: &mut TestAppContext) {
    let executor = cx.executor();
    let attempts = Rc::new(Cell::new(0));
    let (root, cx) = cx.add_window_view(|_, cx| {
        let mut combo = Combobox::new(ComboboxOptions::default().items(frameworks()), cx);
        combo.set_parts(
            ComboboxParts {
                create: Some((
                    ComboboxCreateProps {
                        min_length: 2,
                        on_create: Rc::new(move |_| {
                            let attempt = attempts.get();
                            attempts.set(attempt + 1);
                            let timer = executor.timer(Duration::from_millis(20));
                            Box::pin(async move {
                                timer.await;
                                if attempt == 0 {
                                    Err("offline".into())
                                } else {
                                    Ok(None)
                                }
                            })
                        }),
                    },
                    Rc::new(|state| div().child(state.query)),
                )),
                ..Default::default()
            },
            cx,
        );
        combo
    });
    root.update_in(cx, |combo, window, cx| {
        combo.set_open(true, Default::default(), window, cx);
        combo.set_query("Astro", Default::default(), window, cx);
        combo.create(None, window, cx);
        assert!(combo.create_task.is_none());
        combo.set_query("Kiwi", Default::default(), window, cx);
        combo.create(None, window, cx);
        assert!(combo.create_task.is_some());
        assert!(combo.create_state().unwrap().pending);
        combo.set_query("K", Default::default(), window, cx);
        assert!(combo.create_state().is_none());
        combo.set_query("Kiwi", Default::default(), window, cx);
        assert!(combo.create_state().unwrap().pending);
    });
    cx.executor().advance_clock(Duration::from_millis(20));
    cx.run_until_parked();
    root.update_in(cx, |combo, window, cx| {
        assert_eq!(combo.create_error.as_deref(), Some("offline"));
        assert!(combo.create_task.is_none());
        assert!(combo.is_open());
        assert_eq!(combo.get_query(), "Kiwi");
        combo.create(None, window, cx);
        assert!(combo.create_error.is_none());
        assert!(combo.create_task.is_some());
        combo.cancel_create(cx);
    });
    cx.executor().advance_clock(Duration::from_millis(20));
    cx.run_until_parked();
    root.update_in(cx, |combo, window, cx| {
        assert!(combo.create_task.is_none());
        assert!(combo.create_error.is_none());
        assert!(combo.is_open());
        combo.create(None, window, cx);
        assert!(combo.create_task.is_some());
    });
    cx.executor().advance_clock(Duration::from_millis(20));
    cx.run_until_parked();
    root.read_with(cx, |combo, _| {
        assert!(!combo.is_open());
        assert!(combo.create_task.is_none());
    });
}

#[gpui::test]
async fn read_only_controller_refuses_new_opens_but_can_follow_and_close_an_open_session(
    app: &mut TestAppContext,
) {
    for open in [false, true] {
        let changes = Rc::new(RefCell::new(Vec::new()));
        let heard = changes.clone();
        let controller = create_combobox_controller();
        let (_, cx) = app.add_window_view(|_, cx| {
            let mut options = ComboboxOptions::default()
                .read_only(true)
                .default_open(open)
                .on_open_change(move |value, _| heard.borrow_mut().push(*value));
            options.controller = Some(controller.clone());
            Combobox::new(options, cx)
        });
        cx.update(|window, cx| {
            assert_eq!(controller.is_open(cx), open);
            assert!(!controller.set_open(true, Default::default(), window, cx));
            if !open {
                assert!(!controller.toggle(Default::default(), window, cx));
            }
        });
        let (abort, signal) = futures_channel::oneshot::channel();
        abort.send(()).unwrap();
        let canceled = cx.update(|window, cx| {
            controller.open(
                crate::lists::ListOpenOptions {
                    reason: Some(crate::combobox::ComboboxOpenChangeReason::TriggerPress),
                    signal: Some(signal),
                    ..Default::default()
                },
                window,
                cx,
            )
        });
        assert_eq!(canceled.await.reason, ChangeReason::Imperative);
        assert_eq!(cx.update(|_, cx| controller.is_open(cx)), open);
        let result = cx.update(|window, cx| {
            controller.open(
                crate::lists::ListOpenOptions {
                    reason: Some(crate::combobox::ComboboxOpenChangeReason::TriggerPress),
                    ..Default::default()
                },
                window,
                cx,
            )
        });
        assert_eq!(cx.update(|_, cx| controller.is_open(cx)), open);
        assert!(changes.borrow().is_empty());
        if open {
            assert!(cx.update(|window, cx| controller.close(Default::default(), window, cx)));
            assert_eq!(*changes.borrow(), [false]);
        }
        let result = result.await;
        assert_eq!(
            result.reason,
            if open {
                ChangeReason::Imperative
            } else {
                ChangeReason::TriggerPress
            }
        );
        assert_eq!(result.source, crate::kernel::ChangeSource::Programmatic);
    }
}

#[gpui::test]
async fn opening_requests_stay_with_their_original_combobox(app: &mut TestAppContext) {
    let (_, cx) = app.add_window_view(|_, _| gpui::Empty);
    let controller = create_combobox_controller();
    let mount = |cx: &mut gpui::VisualTestContext| {
        cx.new(|cx| {
            Combobox::new(
                ComboboxOptions::default().controller(Some(controller.clone())),
                cx,
            )
        })
    };
    let first = mount(cx);
    let request = cx.update(|window, cx| controller.open(Default::default(), window, cx));
    assert!(first.read_with(cx, |combo, _| combo.is_open()));
    let replacement = mount(cx);
    // GPUI releases the last handle when it flushes the app update.
    cx.update(|_, _| drop(first));
    assert_eq!(request.await.reason, ChangeReason::Unmount);
    assert!(!replacement.read_with(cx, |combo, _| combo.is_open()));
    cx.update(|_, _| drop(replacement));
    let detached = cx.update(|window, cx| controller.open(Default::default(), window, cx));
    assert_eq!(detached.await.reason, ChangeReason::Unmount);
}

#[gpui::test]
async fn aborting_a_combobox_open_request_closes_with_the_imperative_reason(
    cx: &mut TestAppContext,
) {
    let (root, cx) = cx.add_window_view(|_, cx| Combobox::new(ComboboxOptions::default(), cx));
    let (abort, signal) = futures_channel::oneshot::channel();
    let result = root.update_in(cx, |combo, window, cx| {
        combo.open(
            crate::lists::ListOpenOptions {
                signal: Some(signal),
                ..Default::default()
            },
            window,
            cx,
        )
    });
    assert!(root.read_with(cx, |combo, _| combo.is_open()));
    abort.send(()).unwrap();
    cx.run_until_parked();
    assert_eq!(result.await.reason, ChangeReason::Imperative);
    assert!(!root.read_with(cx, |combo, _| combo.is_open()));
}

#[gpui::test]
async fn a_preaborted_combobox_open_request_never_opens(cx: &mut TestAppContext) {
    let (root, cx) = cx.add_window_view(|_, cx| Combobox::new(ComboboxOptions::default(), cx));
    let (abort, signal) = futures_channel::oneshot::channel();
    abort.send(()).unwrap();
    let result = root.update_in(cx, |combo, window, cx| {
        combo.open(
            crate::lists::ListOpenOptions {
                signal: Some(signal),
                ..Default::default()
            },
            window,
            cx,
        )
    });
    cx.run_until_parked();
    assert_eq!(result.await.reason, ChangeReason::Imperative);
    assert!(!root.read_with(cx, |combo, _| combo.is_open()));
}

#[gpui::test]
fn combobox_exit_keeps_filter_until_unmount_and_reopens_with_new_text(cx: &mut TestAppContext) {
    for (multiple, choose, recent) in [
        (false, false, false),
        (true, false, false),
        (false, true, false),
        (false, false, true),
    ] {
        let completed = Rc::new(RefCell::new(Vec::new()));
        let recorded = completed.clone();
        let (root, cx) = cx.add_window_view(|_, cx| {
            let mut options = ComboboxOptions::default()
                .items(Rc::from(
                    ["Angular", "Astro", "Next.js", "Nuxt"]
                        .map(|name| ListItem::new(name, name).into()),
                ))
                .on_open_change_complete(move |open| recorded.borrow_mut().push(open));
            options.multiple = multiple;
            options.empty_items =
                recent.then(|| Rc::from([ListItem::new("Recent", "Recent").into()]) as ListData);
            let mut combo = Combobox::new(options, cx);
            combo.set_parts(
                ComboboxParts {
                    content_props: ComboboxContentProps {
                        exit_duration: Duration::from_millis(100),
                        ..Default::default()
                    },
                    item: Rc::new(|row| div().child(row.label)),
                    ..Default::default()
                },
                cx,
            );
            combo
        });
        let labels = |combo: &Combobox, cx: &App| {
            if !combo.is_open() && combo.popup.state().mounted {
                combo
                    .displayed_results
                    .as_ref()
                    .unwrap()
                    .rows
                    .iter()
                    .map(|row| row.key.clone())
                    .collect::<Vec<_>>()
            } else {
                combo
                    .list
                    .read(cx)
                    .visible_rows()
                    .iter()
                    .map(|row| row.key.clone())
                    .collect()
            }
        };
        root.update_in(cx, |combo, window, cx| combo.focus(window, cx));
        cx.simulate_keystrokes("n");
        crate::testing::settle(cx);
        root.read_with(cx, |combo, cx| {
            assert_eq!(labels(combo, cx), ["Angular", "Next.js", "Nuxt"])
        });
        if choose {
            root.update_in(cx, |combo, window, cx| {
                combo.choose("Nuxt".into(), None, window, cx)
            });
        } else {
            cx.simulate_keystrokes("escape");
        }
        cx.update(|window, cx| window.draw(cx).clear(cx));
        root.read_with(cx, |combo, cx| {
            assert!(!combo.is_open());
            assert!(combo.popup.state().mounted);
            assert_eq!(combo.get_query(), if choose { "Nuxt" } else { "" });
            assert_eq!(labels(combo, cx), ["Angular", "Next.js", "Nuxt"]);
        });
        assert_eq!(*completed.borrow(), [true]);
        cx.executor().advance_clock(Duration::from_millis(100));
        cx.run_until_parked();
        root.read_with(cx, |combo, cx| {
            assert!(!combo.popup.state().mounted);
            if recent {
                assert_eq!(labels(combo, cx), ["Recent"]);
            } else {
                assert_eq!(labels(combo, cx), ["Angular", "Astro", "Next.js", "Nuxt"]);
            }
        });
        assert_eq!(*completed.borrow(), [true, false]);
        if !choose {
            root.update_in(cx, |combo, window, cx| {
                combo.set_query("", Default::default(), window, cx);
                combo.focus(window, cx);
            });
            crate::testing::settle(cx);
            cx.update(|window, cx| {
                let combo = root.read(cx);
                let focus = combo.editor.as_ref().unwrap().read(cx).focus();
                assert!(
                    focus.is_rendered(window),
                    "anchor editor missing after exit"
                );
                assert!(
                    focus.is_focused(window),
                    "anchor editor lost focus after exit"
                );
            });
            cx.simulate_keystrokes("n");
            root.read_with(cx, |combo, cx| {
                let editor = combo.editor.as_ref().unwrap().read(cx);
                assert!(
                    combo.is_open(),
                    "second open, query {}, editor {}",
                    combo.get_query(),
                    editor.value()
                );
            });
            crate::testing::settle(cx);
            cx.simulate_keystrokes("escape");
            cx.update(|window, cx| window.draw(cx).clear(cx));
            root.read_with(cx, |combo, _| {
                assert!(!combo.is_open(), "second close");
                assert!(combo.popup.state().mounted, "second exit did not mount");
            });
            cx.update(|window, cx| {
                let focus = root.read(cx).editor.as_ref().unwrap().read(cx).focus();
                assert!(
                    focus.is_focused(window),
                    "closing took away the anchor editor focus"
                );
            });
            cx.simulate_keystrokes("a s");
            root.read_with(cx, |combo, cx| {
                assert!(combo.is_open());
                assert_eq!(labels(combo, cx), ["Astro"]);
            });
            cx.executor().advance_clock(Duration::from_millis(100));
            cx.run_until_parked();
            root.read_with(cx, |combo, _| assert!(combo.popup.state().mounted));
            assert_eq!(*completed.borrow(), [true, false, true, true]);
        }
    }
}

#[gpui::test]
fn combobox_popup_editor_keeps_selection_but_sheet_editor_clears_it(cx: &mut TestAppContext) {
    for presentation in [ComboboxPresentation::Popover, ComboboxPresentation::Sheet] {
        let (root, cx) = cx.add_window_view(|_, cx| {
            let mut options = ComboboxOptions::default().items(Rc::from([
                ListItem::new("jp", "Japan").into(),
                ListItem::new("de", "Germany").into(),
            ]));
            options.default_value = Some(single("jp"));
            options.presentation = Some(presentation);
            options.label = Some("Search countries".into());
            let mut combo = Combobox::new(options, cx);
            combo.set_parts(
                ComboboxParts {
                    trigger_label: Some("Country".into()),
                    input_placement: ComboboxInputPlacement::Popup,
                    trigger: Some(Rc::new(|_, trigger| div().child(trigger.child("Country")))),
                    ..Default::default()
                },
                cx,
            );
            combo
        });
        cx.update(|window, _| window.activate_window());
        cx.simulate_accessibility_activation();
        root.update_in(cx, |combo, window, cx| combo.focus(window, cx));
        crate::testing::settle(cx);
        let named = |cx: &mut gpui::VisualTestContext, role: &str, name: &str| {
            let json = cx
                .update(|window, _| window.debug_a11y_tree_json())
                .unwrap();
            let tree: serde_json::Value = serde_json::from_str(&json).unwrap();
            tree["nodes"]
                .as_object()
                .unwrap()
                .values()
                .any(|node| node["aria"]["role"] == role && node["aria"]["label"] == name)
        };
        assert!(cx.debug_bounds("combobox-header").is_none());
        assert!(named(cx, "Button", "Country"));
        assert!(!named(cx, "ComboBox", "Search countries"));
        cx.simulate_keystrokes("enter");
        crate::testing::settle(cx);
        root.read_with(cx, |combo, _| {
            assert!(combo.is_open());
            assert_eq!(combo.popup.state().presentation, presentation.into());
            assert_eq!(crate::agent::Control::name(combo), ("combobox", "Country"));
        });
        #[cfg(debug_assertions)]
        for part in ["popup-viewport", "combobox-header"] {
            assert_eq!(
                cx.debug_bounds(part).is_some(),
                presentation == ComboboxPresentation::Sheet,
                "{part}"
            );
        }
        assert!(named(cx, "ComboBox", "Search countries"));
        assert_eq!(
            named(cx, "Dialog", "Country"),
            presentation == ComboboxPresentation::Sheet
        );
        cx.simulate_keystrokes(if cfg!(target_os = "macos") {
            "cmd-a g e r cmd-a backspace"
        } else {
            "ctrl-a g e r ctrl-a backspace"
        });
        let outside = cx.update(|_, cx| cx.focus_handle());
        cx.update(|window, cx| {
            window.draw(cx).clear(cx);
            outside.focus(window, cx);
            window.draw(cx).clear(cx);
        });
        crate::testing::settle(cx);
        assert!(cx.debug_bounds("combobox-header").is_none());
        root.read_with(cx, |combo, _| {
            assert!(!combo.is_open());
            assert_eq!(
                combo.get_value(),
                &if presentation == ComboboxPresentation::Sheet {
                    ComboboxSelection::Single(None)
                } else {
                    single("jp")
                }
            );
        });
    }
}

#[gpui::test]
#[cfg(debug_assertions)]
fn inline_trigger_keeps_focus_and_forwards_cancelable_clicks(cx: &mut TestAppContext) {
    let proposals = Rc::new(RefCell::new(Vec::new()));
    let captured = proposals.clone();
    let (root, cx) = cx.add_window_view(|_, cx| {
        let options = ComboboxOptions::default()
            .items(frameworks())
            .on_open_change(move |open, details| {
                let mut log = captured.borrow_mut();
                log.push((
                    *open,
                    details.reason,
                    matches!(details.event, Some(InputEvent::Click(_))),
                ));
                if log.len() == 1 {
                    details.cancel();
                }
            });
        let mut combo = Combobox::new(options, cx);
        combo.set_parts(
            ComboboxParts {
                trigger: Some(Rc::new(|_, button| {
                    div()
                        .debug_selector(|| "combo-action".into())
                        .w(gpui::px(120.))
                        .child(button.w_full().h(gpui::px(32.)).child("Toggle"))
                })),
                ..Default::default()
            },
            cx,
        );
        combo
    });
    cx.update(|window, cx| {
        window.activate_window();
        root.update(cx, |combo, cx| combo.focus(window, cx));
    });
    crate::testing::settle(cx);
    for open in [false, true, false] {
        let at = cx.debug_bounds("combo-action").unwrap().center();
        cx.simulate_mouse_down(at, gpui::MouseButton::Left, Default::default());
        crate::testing::settle(cx);
        cx.update(|window, cx| {
            assert!(
                root.read(cx)
                    .editor
                    .as_ref()
                    .unwrap()
                    .read(cx)
                    .focus()
                    .is_focused(window)
            )
        });
        cx.simulate_mouse_up(at, gpui::MouseButton::Left, Default::default());
        crate::testing::settle(cx);
        assert_eq!(root.read_with(cx, |combo, _| combo.is_open()), open);
    }
    assert_eq!(
        *proposals.borrow(),
        [true, true, false].map(|open| (open, ComboboxOpenChangeReason::TriggerPress, true))
    );
}

#[gpui::test]
#[cfg(debug_assertions)]
fn adaptive_popup_avoids_the_keyboard_on_touch(cx: &mut TestAppContext) {
    use gpui::{TouchEvent, TouchId, TouchPhase, px, size};

    let proposals = Rc::new(RefCell::new(Vec::new()));
    let captured = proposals.clone();
    let (root, cx) = cx.add_window_view(|_, cx| {
        let mut options = ComboboxOptions::default()
            .items(frameworks())
            .on_open_change(move |open, details| {
                captured
                    .borrow_mut()
                    .push((*open, details.reason, details.event.clone()))
            });
        options.presentation = Some(ComboboxPresentation::Auto);
        let mut combo = Combobox::new(options, cx);
        combo.set_parts(
            ComboboxParts {
                input_placement: ComboboxInputPlacement::Popup,
                trigger: Some(Rc::new(move |_, button| {
                    div()
                        .debug_selector(|| "combobox-test-trigger".to_string())
                        .w(px(120.))
                        .child(button.w_full().h(px(32.)).child("Open options"))
                })),
                ..Default::default()
            },
            cx,
        );
        combo
    });
    cx.update(|window, _| window.activate_window());
    cx.simulate_resize(size(px(480.), px(540.)));
    crate::testing::settle(cx);
    let bounds = cx.debug_bounds("combobox-test-trigger").unwrap();
    let point = gpui::point(bounds.origin.x + px(15.), bounds.origin.y + px(15.));
    for phase in [TouchPhase::Started, TouchPhase::Ended] {
        cx.simulate_event(TouchEvent {
            id: TouchId(1),
            phase,
            position: point,
            ..Default::default()
        });
    }
    crate::testing::settle(cx);
    root.read_with(cx, |combo, _| {
        assert!(
            combo.is_open(),
            "touch open proposals: {:?}",
            proposals.borrow()
        );
        assert_eq!(combo.popup.state().presentation, Presentation::Sheet);
    });
    cx.update(|window, cx| {
        let editor = root.read(cx).editor.as_ref().unwrap();
        assert!(!editor.read(cx).focus().is_focused(window));
    });
    assert!(matches!(
        proposals.borrow().as_slice(),
        [(
            true,
            ComboboxOpenChangeReason::TriggerPress,
            Some(InputEvent::Click(gpui::ClickEvent::Touch(_)))
        )]
    ));
    cx.simulate_resize(size(px(800.), px(540.)));
    crate::testing::settle(cx);
    root.read_with(cx, |combo, _| {
        assert_eq!(combo.popup.state().presentation, Presentation::Sheet)
    });
    root.update_in(cx, |combo, window, cx| combo.focus(window, cx));
    cx.simulate_keystrokes("escape");
    crate::testing::settle(cx);
    root.update_in(cx, |combo, window, cx| combo.focus(window, cx));
    cx.simulate_keystrokes("enter");
    crate::testing::settle(cx);
    root.read_with(cx, |combo, _| {
        assert!(combo.is_open());
        assert_eq!(combo.popup.state().presentation, Presentation::Popover);
    });
    assert!(matches!(
        proposals.borrow().last(),
        Some((
            true,
            ComboboxOpenChangeReason::TriggerPress,
            Some(InputEvent::Key(_))
        ))
    ));
}

#[gpui::test]
fn search_forms_reset_and_agent_actions_follow_current_policy(cx: &mut TestAppContext) {
    use crate::agent::Control;
    use crate::autocomplete::{Autocomplete, AutocompleteOptions};
    use crate::form::{Form, FormController, FormData};
    use serde_json::json;

    struct SearchForm {
        combo: Entity<Combobox>,
        text: Entity<Autocomplete>,
        form: FormController,
        submitted: Rc<RefCell<FormData>>,
    }

    impl Render for SearchForm {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let submitted = self.submitted.clone();
            Form::new()
                .controller(&self.form)
                .on_submit(move |data, _, _| {
                    submitted.replace(data.clone());
                })
                .child(Combobox::bind(&self.combo))
                .child(self.text.clone())
        }
    }

    let form = FormController::new();
    let submitted = Rc::new(RefCell::new(FormData::default()));
    let (root, cx) = cx.add_window_view(|_, cx| SearchForm {
        combo: cx.new(|cx| {
            let mut options = ComboboxOptions::default()
                .name(Some("choice".into()))
                .items(Rc::from([
                    ListItem::new(1, "One").into(),
                    ListItem::new(2, "Two").into(),
                    ListItem::new(3, "Blocked").disabled(true).into(),
                ]));
            options.default_value = Some(single(1));
            Combobox::new(options, cx)
        }),
        text: cx.new(|cx| {
            Autocomplete::new(
                AutocompleteOptions {
                    name: Some("city".into()),
                    default_value: Some("Initial".into()),
                    ..Default::default()
                },
                cx,
            )
        }),
        form: form.clone(),
        submitted: submitted.clone(),
    });
    let (combo, text) = root.read_with(cx, |root, _| (root.combo.clone(), root.text.clone()));
    combo.update(cx, |combo, cx| {
        combo.apply("setValue", &[json!("Two")], cx).unwrap();
        assert!(combo.apply("setValue", &[json!(3)], cx).is_err());
        combo.options.read_only = true;
        assert!(combo.apply("clear", &[], cx).is_err());
    });
    text.update_in(cx, |text, window, cx| {
        text.apply_in("setValue", &[json!("Replacement")], window, cx)
            .unwrap();
    });
    cx.update(|window, cx| form.submit(window, cx));
    assert_eq!(
        submitted
            .borrow()
            .get("choice")
            .and_then(crate::forms::FormValue::as_text)
            .map(AsRef::as_ref),
        Some("2")
    );
    assert_eq!(
        submitted
            .borrow()
            .get("city")
            .and_then(crate::forms::FormValue::as_text)
            .map(AsRef::as_ref),
        Some("Replacement")
    );

    combo.update(cx, |combo, cx| combo.set_disabled(true, cx));
    text.update(cx, |text, cx| text.set_disabled(true, cx));
    crate::testing::settle(cx);
    text.read_with(cx, |text, _| assert!(text.inspect().actions.is_empty()));
    cx.update(|window, cx| {
        form.submit(window, cx);
        form.reset(window, cx);
    });
    assert!(submitted.borrow().iter().next().is_none());

    text.update(cx, |text, cx| text.set_disabled(false, cx));
    combo.update(cx, |combo, cx| {
        combo.options.read_only = false;
        combo.set_disabled(false, cx);
    });
    crate::testing::settle(cx);
    cx.update(|window, cx| form.submit(window, cx));
    assert_eq!(
        submitted
            .borrow()
            .get("choice")
            .and_then(crate::forms::FormValue::as_text)
            .map(AsRef::as_ref),
        Some("1")
    );
    assert_eq!(
        submitted
            .borrow()
            .get("city")
            .and_then(crate::forms::FormValue::as_text)
            .map(AsRef::as_ref),
        Some("Initial")
    );
    combo.update(cx, |combo, cx| {
        assert_eq!(combo.get_query(), "One");
        combo.apply("setValue", &[json!(2)], cx).unwrap();
    });
}

#[gpui::test]
fn default_open_and_live_auto_highlight_use_current_list_policy(cx: &mut TestAppContext) {
    for (policy, selected, highlighted) in [
        (ComboboxAutoHighlight::Always, None, Some("next")),
        (ComboboxAutoHighlight::Selected, None, None),
        (
            ComboboxAutoHighlight::Selected,
            Some("astro"),
            Some("astro"),
        ),
    ] {
        let (root, cx) = cx.add_window_view(|_, cx| {
            let mut options = ComboboxOptions::default()
                .default_open(true)
                .items(frameworks())
                .auto_highlight(policy);
            options.default_value = selected.map(single);
            Combobox::new(options, cx)
        });
        root.read_with(cx, |combo, cx| {
            assert_eq!(combo.get_highlighted(cx), highlighted.map(Value::from));
        });
    }
    let (root, cx) = cx
        .add_window_view(|_, cx| Combobox::new(ComboboxOptions::default().items(frameworks()), cx));
    root.update_in(cx, |combo, window, cx| combo.focus(window, cx));
    cx.simulate_keystrokes("a s");
    root.update_in(cx, |combo, window, cx| {
        assert_eq!(combo.get_highlighted(cx), None);
        combo.set_auto_highlight(ComboboxAutoHighlight::OnQuery, window, cx);
        assert_eq!(combo.get_highlighted(cx), Some("astro".into()));
    });
}

#[gpui::test]
fn composition_commits_and_reports_one_later_input(cx: &mut TestAppContext) {
    use gpui::EntityInputHandler as _;

    let changes = Rc::new(RefCell::new(Vec::new()));
    let reported = changes.clone();
    let (root, cx) = cx.add_window_view(|_, cx| {
        Combobox::new(
            ComboboxOptions::default().on_query_change(move |query, details| {
                reported
                    .borrow_mut()
                    .push((query.clone(), details.composing));
            }),
            cx,
        )
    });
    root.update_in(cx, |combo, w, cx| combo.focus(w, cx));
    let editor = root.read_with(cx, |combo, _| combo.editor.clone().unwrap());
    editor.update_in(cx, |e, w, cx| {
        e.replace_and_mark_text_in_range(None, "z¨", None, w, cx)
    });
    cx.run_until_parked();
    editor.update_in(cx, |e, w, cx| e.unmark_text(w, cx));
    cx.run_until_parked();
    for _ in 0..2 {
        editor.update_in(cx, |e, w, cx| {
            e.replace_text_in_range(Some(0..2), "zü", w, cx)
        });
        cx.run_until_parked();
    }
    let changes = changes.borrow();
    assert_eq!(
        changes
            .iter()
            .map(|(text, composing)| (text.as_ref(), *composing))
            .collect::<Vec<_>>(),
        [("z¨", true), ("z¨", false), ("zü", false)],
    );
}

#[gpui::test]
fn empty_items_appear_for_empty_input_but_not_a_selected_label_or_its_composition(
    cx: &mut TestAppContext,
) {
    use gpui::EntityInputHandler as _;

    let (root, cx) = cx.add_window_view(|_, cx| {
        let mut options = ComboboxOptions::default().items(Rc::from([
            ListItem::new("tokyo", "東京").into(),
            ListItem::new("osaka", "大阪").into(),
        ]));
        options.default_value = Some(single("tokyo"));
        options.empty_items = Some(Rc::from([ListItem::new("recent", "Recent").into()]));
        Combobox::new(options, cx)
    });
    root.update_in(cx, |combo, w, cx| combo.focus(w, cx));
    let result = |combo: &Combobox, cx: &App| {
        combo
            .list
            .read(cx)
            .visible_rows()
            .iter()
            .map(|row| row.key.clone())
            .collect::<Vec<_>>()
    };
    root.read_with(cx, |combo, cx| {
        assert_eq!(result(combo, cx), ["tokyo", "osaka"])
    });
    let editor = root.read_with(cx, |combo, _| combo.editor.clone().unwrap());
    editor.update_in(cx, |e, w, cx| {
        e.replace_and_mark_text_in_range(None, "東京お", None, w, cx)
    });
    root.read_with(cx, |combo, cx| {
        assert_eq!(result(combo, cx), ["tokyo", "osaka"])
    });
    editor.update_in(cx, |e, w, cx| e.unmark_text(w, cx));
    root.update_in(cx, |combo, w, cx| {
        combo.set_query("", Default::default(), w, cx);
        assert_eq!(result(combo, cx), ["recent"]);
    });
}

fn live_marked_text(
    cx: &mut TestAppContext,
    os: gpui::OperatingSystem,
    labels: [&'static str; 3],
    steps: [&str; 3],
) {
    use gpui::EntityInputHandler as _;

    cx.set_platform_info(gpui::PlatformInfo {
        os,
        target: gpui::PlatformTarget::Native,
    });
    let seen = Rc::new(RefCell::new(Vec::new()));
    let reported = seen.clone();
    let (root, cx) = cx.add_window_view(|_, cx| {
        Combobox::new(
            ComboboxOptions::default()
                .items(Rc::from(
                    labels.map(|label| ListItem::new(label, label).into()),
                ))
                .on_query_change(move |query, _| reported.borrow_mut().push(query.clone())),
            cx,
        )
    });
    root.update_in(cx, |combo, w, cx| combo.focus(w, cx));
    let editor = root.read_with(cx, |combo, _| combo.editor.clone().unwrap());
    for text in steps {
        editor.update_in(cx, |e, w, cx| {
            e.replace_and_mark_text_in_range(None, text, None, w, cx)
        });
        cx.run_until_parked();
    }
    root.read_with(cx, |combo, cx| {
        let rows = combo.list.read(cx).visible_rows();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].label, labels[0]);
        assert!(editor.read(cx).is_composing());
    });
    assert_eq!(*seen.borrow(), steps);
}

#[gpui::test]
fn android_combobox_filters_each_marked_word_edit(cx: &mut TestAppContext) {
    live_marked_text(
        cx,
        gpui::OperatingSystem::Android,
        ["Brazil", "Belgium", "France"],
        ["b", "br", "bra"],
    );
}

#[gpui::test]
fn combobox_filters_hangul_as_each_syllable_is_marked(cx: &mut TestAppContext) {
    live_marked_text(
        cx,
        gpui::OperatingSystem::Linux,
        ["한국", "하노이", "東京"],
        ["ㅎ", "하", "한"],
    );
}

#[gpui::test]
fn apple_control_n_opens_a_closed_combobox(cx: &mut TestAppContext) {
    cx.set_platform_info(gpui::PlatformInfo {
        os: gpui::OperatingSystem::Mac,
        target: gpui::PlatformTarget::Native,
    });
    let (root, cx) = cx
        .add_window_view(|_, cx| Combobox::new(ComboboxOptions::default().items(frameworks()), cx));
    root.update_in(cx, |combo, w, cx| combo.focus(w, cx));
    cx.simulate_keystrokes("ctrl-n");
    root.read_with(cx, |combo, cx| {
        assert!(combo.is_open());
        assert_eq!(combo.get_highlighted(cx), Some("next".into()));
    });
}

#[gpui::test]
fn controlled_value_and_new_items_report_the_new_label_once(cx: &mut TestAppContext) {
    let changes = Rc::new(RefCell::new(Vec::new()));
    let recorded = changes.clone();
    let (root, cx) = cx.add_window_view(|_, cx| {
        let mut options = ComboboxOptions::default()
            .items(Rc::from([
                ListItem::new("a", "Apple").into(),
                ListItem::new("b", "Banana").into(),
            ]))
            .on_query_change(move |query, details| {
                recorded.borrow_mut().push((query.clone(), details.reason))
            });
        options.value = Some(single("a"));
        Combobox::new(options, cx)
    });
    root.update_in(cx, |combo, w, cx| {
        combo.set_items(
            Rc::from([
                ListItem::new("a", "Apricot").into(),
                ListItem::new("b", "Blackberry").into(),
            ]),
            w,
            cx,
        );
        combo.sync(Some(single("b")), None, None, w, cx);
        assert_eq!(combo.get_query(), "Blackberry");
    });
    assert_eq!(
        *changes.borrow(),
        [(
            SharedString::from("Blackberry"),
            ComboboxQueryChangeReason::Imperative
        )]
    );
}

#[gpui::test]
fn multiple_combobox_keeps_query_after_selecting_and_replacing_items(cx: &mut TestAppContext) {
    let (root, cx) = cx.add_window_view(|_, cx| {
        let mut options = ComboboxOptions::default()
            .items(frameworks())
            .keep_query(true);
        options.multiple = true;
        Combobox::new(options, cx)
    });
    root.update_in(cx, |combo, w, cx| {
        combo.set_query("astro", Default::default(), w, cx);
        combo.choose("astro".into(), None, w, cx);
        assert_eq!(combo.get_value().values(), &[Value::from("astro")]);
        combo.set_items(frameworks(), w, cx);
        assert_eq!(combo.get_query(), "astro");
    });
}

#[gpui::test]
fn closing_with_unmatched_text_only_retains_it_when_custom_values_are_allowed(
    cx: &mut TestAppContext,
) {
    for allow in [true, false] {
        let (root, cx) = cx.add_window_view(|_, cx| {
            Combobox::new(
                ComboboxOptions::default()
                    .items(frameworks())
                    .allow_custom_value(allow),
                cx,
            )
        });
        root.update_in(cx, |combo, w, cx| {
            combo.set_open(true, Default::default(), w, cx);
            combo.set_query("Kiwi", Default::default(), w, cx);
            combo.close(Default::default(), w, cx);
        });
        crate::testing::settle(cx);
        root.read_with(cx, |combo, _| {
            assert_eq!(combo.get_query(), if allow { "Kiwi" } else { "" });
            assert_eq!(
                combo.get_value(),
                &if allow {
                    single("Kiwi")
                } else {
                    ComboboxSelection::Single(None)
                }
            );
        });
    }
}

#[gpui::test]
fn empty_closed_multiple_combobox_allows_native_form_submission(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|_, cx| {
        let mut before = crate::form::FormData::default();
        before.append("sentinel", "unsubmitted");
        FormView {
            combo: cx.new(|cx| {
                Combobox::new(
                    ComboboxOptions {
                        multiple: true,
                        ..Default::default()
                    }
                    .allow_custom_value(true),
                    cx,
                )
            }),
            submitted: Rc::new(RefCell::new(before)),
            form: crate::form::FormController::new(),
        }
    });
    view.update_in(cx, |view, window, cx| {
        view.combo.update(cx, |combo, cx| combo.focus(window, cx));
    });
    crate::testing::settle(cx);
    let result = cx.update(|window, cx| {
        window.dispatch_event(
            gpui::PlatformInput::KeyDown(KeyDownEvent {
                keystroke: gpui::Keystroke::parse("enter").unwrap(),
                is_held: false,
                prefer_character_input: false,
            }),
            cx,
        )
    });
    assert!(result.propagate);
    assert!(!result.default_prevented);
    crate::testing::settle(cx);
    view.read_with(cx, |view, cx| {
        let combo = view.combo.read(cx);
        assert!(!combo.is_open());
        assert!(combo.get_value().values().is_empty());
        assert!(view.submitted.borrow().iter().next().is_none());
        view.submitted.borrow_mut().append("sentinel", "submitted");
    });
    cx.simulate_event(KeyDownEvent {
        keystroke: gpui::Keystroke::parse("enter").unwrap(),
        is_held: true,
        prefer_character_input: false,
    });
    crate::testing::settle(cx);
    view.read_with(cx, |view, _| {
        assert!(view.submitted.borrow().get("sentinel").is_some());
    });
}

#[gpui::test]
fn programmatic_combobox_highlight_respects_open_state_and_filtered_options(
    cx: &mut TestAppContext,
) {
    let seen = Rc::new(RefCell::new(Vec::new()));
    let (view, cx) = cx.add_window_view(|_, cx| {
        Combobox::new(
            ComboboxOptions::default()
                .items(Rc::from([
                    ListItem::new("backlog", "Backlog").into(),
                    ListItem::new("todo", "Todo").disabled(true).into(),
                    ListItem::new("done", "Done").into(),
                ]))
                .on_highlight({
                    let seen = seen.clone();
                    move |value, _| seen.borrow_mut().push(value.cloned())
                }),
            cx,
        )
    });
    view.update_in(cx, |combo, window, cx| {
        assert!(!combo.highlight(Some(&"done".into()), window, cx));
        assert!(combo.set_open(true, Default::default(), window, cx));
        assert!(combo.highlight(Some(&"done".into()), window, cx));
        assert_eq!(combo.get_highlighted(cx), Some("done".into()));
        assert_eq!(seen.borrow().last(), Some(&Some("done".into())));
        assert!(!combo.highlight(Some(&"todo".into()), window, cx));
        assert!(!combo.highlight(Some(&"missing".into()), window, cx));
        assert!(combo.highlight(None, window, cx));
        assert_eq!(combo.get_highlighted(cx), None);
        combo.set_query("Back", Default::default(), window, cx);
        assert!(!combo.highlight(Some(&"done".into()), window, cx));
        assert!(combo.highlight(Some(&"backlog".into()), window, cx));
        combo.highlight_create(window, cx);
        assert_eq!(combo.get_highlighted(cx), None);
    });
}

#[gpui::test]
fn combobox_change_reports_programmatic_source_and_no_cancellation(cx: &mut TestAppContext) {
    let heard = Rc::new(RefCell::new(Vec::new()));
    let (view, cx) = cx.add_window_view(|_, cx| {
        Combobox::new(
            ComboboxOptions::default()
                .items(frameworks())
                .on_value_change({
                    let heard = heard.clone();
                    move |value, details| {
                        heard.borrow_mut().push((
                            value.clone(),
                            details.reason,
                            details.source,
                            details.canceled(),
                        ))
                    }
                }),
            cx,
        )
    });
    view.update_in(cx, |combo, _, cx| {
        assert!(combo.set_value(single("astro"), Default::default(), cx));
    });
    assert_eq!(
        *heard.borrow(),
        [(
            single("astro"),
            ComboboxValueChangeReason::Imperative,
            crate::kernel::ChangeSource::Programmatic,
            false
        )]
    );
}

fn movie_page(query: &str, count: usize) -> ListData {
    (0..count)
        .map(|index| {
            let name = format!("{query} {index}");
            ListItem::new(name.clone(), name).into()
        })
        .collect()
}

fn paged_combobox(
    cx: &mut TestAppContext,
) -> (
    Entity<Combobox>,
    Rc<Cell<usize>>,
    &mut gpui::VisualTestContext,
) {
    let calls = Rc::new(Cell::new(0));
    let (view, cx) = cx.add_window_view(|_, cx| {
        Combobox::new(
            ComboboxOptions::default()
                .items(movie_page("the", 12))
                .filter(ListFilter::Off)
                .on_load_more({
                    let calls = calls.clone();
                    move || calls.set(calls.get() + 1)
                }),
            cx,
        )
    });
    (view, calls, cx)
}

#[gpui::test]
fn empty_results_follow_the_current_query_and_loading_status(cx: &mut TestAppContext) {
    let observed = Rc::new(RefCell::new(None));
    let (view, cx) = cx.add_window_view(|_, cx| {
        let observed = observed.clone();
        let mut combo = Combobox::new(ComboboxOptions::default().items(frameworks()), cx);
        combo.set_parts(
            ComboboxParts {
                empty: Some(Rc::new(move |state| {
                    observed.replace(Some((state.empty, state.loading, state.query)));
                    div().child("No matches")
                })),
                ..Default::default()
            },
            cx,
        );
        combo
    });
    cx.simulate_accessibility_activation();
    let has_status = |cx: &mut gpui::VisualTestContext| {
        crate::testing::settle(cx);
        let tree = cx
            .update(|window, _| window.debug_a11y_tree_json())
            .unwrap();
        let tree: serde_json::Value = serde_json::from_str(&tree).unwrap();
        tree["nodes"]
            .as_object()
            .unwrap()
            .values()
            .any(|node| node["aria"]["role"] == "Status")
    };
    view.update_in(cx, |combo, window, cx| {
        combo.set_status(AsyncOptionsStatus::Loading, cx);
        combo.set_query("xyz", Default::default(), window, cx);
        combo.set_open(true, Default::default(), window, cx);
    });
    assert!(has_status(cx));
    assert_eq!(observed.take(), Some((true, true, "xyz".into())));
    view.update_in(cx, |combo, window, cx| {
        combo.set_query("new", Default::default(), window, cx);
        combo.set_status(AsyncOptionsStatus::Idle, cx);
    });
    assert!(has_status(cx));
    assert_eq!(observed.take(), Some((true, false, "new".into())));
    view.update_in(cx, |combo, window, cx| {
        combo.set_query("astro", Default::default(), window, cx);
    });
    assert!(!has_status(cx));
    assert!(observed.take().is_none());
}

#[gpui::test]
fn combobox_requests_once_per_result_count_and_retries_errors(cx: &mut TestAppContext) {
    let (view, calls, cx) = paged_combobox(cx);
    view.update_in(cx, |combo, window, cx| {
        combo.set_open(true, Default::default(), window, cx);
        assert!(combo.highlight(Some(&"the 11".into()), window, cx));
        assert_eq!(calls.get(), 1);
        combo.set_items(movie_page("the", 12), window, cx);
        assert!(combo.highlight(Some(&"the 0".into()), window, cx));
        assert!(combo.highlight(Some(&"the 11".into()), window, cx));
        assert_eq!(calls.get(), 1);
        combo.set_status(AsyncOptionsStatus::Loading, cx);
        combo.set_items(movie_page("the", 22), window, cx);
        assert!(combo.highlight(Some(&"the 21".into()), window, cx));
        assert_eq!(calls.get(), 1);
        combo.set_status(AsyncOptionsStatus::Idle, cx);
        assert!(combo.highlight(Some(&"the 0".into()), window, cx));
        assert!(combo.highlight(Some(&"the 21".into()), window, cx));
        assert_eq!(calls.get(), 2);
        combo.set_status(AsyncOptionsStatus::Error, cx);
        assert!(combo.highlight(Some(&"the 0".into()), window, cx));
        assert!(combo.highlight(Some(&"the 21".into()), window, cx));
        assert_eq!(calls.get(), 3);
    });
}

#[gpui::test]
fn combobox_new_query_requests_more_even_at_the_same_page_length(cx: &mut TestAppContext) {
    let (view, calls, cx) = paged_combobox(cx);
    view.update_in(cx, |combo, window, cx| {
        combo.set_open(true, Default::default(), window, cx);
        combo.set_query("the", Default::default(), window, cx);
        assert!(combo.highlight(Some(&"the 11".into()), window, cx));
        assert_eq!(calls.get(), 1);
        combo.set_items(movie_page("the", 22), window, cx);
        combo.set_query("for", Default::default(), window, cx);
        combo.set_items(movie_page("for", 12), window, cx);
        assert!(combo.highlight(Some(&"for 11".into()), window, cx));
        assert_eq!(calls.get(), 2);
    });
}

#[gpui::test]
fn autocomplete_highlights_programmatically_without_changing_input(cx: &mut TestAppContext) {
    use crate::autocomplete::{Autocomplete, AutocompleteOptions};

    let (view, cx) = cx.add_window_view(|_, cx| {
        Autocomplete::new(
            AutocompleteOptions {
                default_open: true,
                items: Rc::from([
                    ListItem::new("Apple", "Apple").into(),
                    ListItem::new("Banana", "Banana").into(),
                    ListItem::new("Cherry", "Cherry").into(),
                ]),
                ..Default::default()
            },
            cx,
        )
    });
    crate::testing::settle(cx);
    let api = view.read_with(cx, |input, _| input.api());
    cx.update(|window, cx| {
        assert!(api.highlight(Some("Cherry".into()), window, cx));
        assert_eq!(api.get_highlighted(cx).as_deref(), Some("Cherry"));
    });
    view.read_with(cx, |input, cx| {
        assert_eq!(input.get_highlighted(cx).as_deref(), Some("Cherry"));
    });
}

#[cfg(debug_assertions)]
#[gpui::test]
fn combobox_field_label_focuses_inline_editor_and_only_editor_press_opens(cx: &mut TestAppContext) {
    use crate::field::{Field, FieldLabel};

    struct Labeled(Entity<Combobox>, bool);

    impl Render for Labeled {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let label = FieldLabel::new().child("Status");
            if self.1 {
                Field::new().child(label.child(Combobox::bind(&self.0)))
            } else {
                Field::new()
                    .child(
                        div()
                            .debug_selector(|| "status-label".to_owned())
                            .child(label),
                    )
                    .child(Combobox::bind(&self.0))
            }
        }
    }

    for nested in [false, true] {
        let presses = Rc::new(Cell::new(0));
        let seen = presses.clone();
        let (view, cx) = cx.add_window_view(|_, cx| {
            Labeled(
                cx.new(|cx| {
                    let mut combo =
                        Combobox::new(ComboboxOptions::default().items(frameworks()), cx);
                    combo.set_parts(
                        ComboboxParts {
                            input: Rc::new(move |input| {
                                let seen = seen.clone();
                                div().flex().child(
                                    input
                                        .w(px(164.))
                                        .h(px(36.))
                                        .on_mouse_down(MouseButton::Left, move |_, _, _| {
                                            seen.set(seen.get() + 1)
                                        }),
                                )
                            }),
                            ..Default::default()
                        },
                        cx,
                    );
                    combo
                }),
                nested,
            )
        });
        crate::testing::settle(cx);
        cx.update(|window, cx| window.draw(cx).clear(cx));
        if !nested {
            let label = cx.debug_bounds("status-label").unwrap().center();
            cx.simulate_click(label, gpui::Modifiers::default());
            crate::testing::settle(cx);
            view.update_in(cx, |view, window, cx| {
                let combo = view.0.read(cx);
                let editor = combo.input_controller().editor().unwrap();
                assert!(editor.read(cx).focus().is_focused(window));
                assert!(!combo.is_open());
            });
        }
        let editor = cx.debug_bounds("input").unwrap();
        assert_eq!(editor.size.width, px(164.));
        assert_eq!(editor.size.height, px(36.));
        cx.simulate_click(editor.center(), gpui::Modifiers::default());
        assert_eq!(presses.get(), 1);
        crate::testing::settle(cx);
        view.read_with(cx, |view, cx| {
            assert!(view.0.read(cx).is_open(), "{nested}")
        });
    }
}

#[gpui::test]
fn field_ownership_distinguishes_popup_only_input_from_a_relocated_sheet_editor(
    cx: &mut TestAppContext,
) {
    use crate::field::{Field, FieldDescription, FieldLabel};

    struct Project(Entity<Combobox>);
    impl Render for Project {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            Field::new()
                .invalid(true)
                .child(
                    div()
                        .debug_selector(|| "project-label".into())
                        .child(FieldLabel::new().child("Project")),
                )
                .child(FieldDescription::new().child("Where the file goes"))
                .child(Combobox::bind(&self.0))
        }
    }

    for (placement, explicit_trigger) in [
        (ComboboxInputPlacement::Popup, None),
        (ComboboxInputPlacement::Popup, Some("Show projects")),
        (ComboboxInputPlacement::Sheet, Some("Show projects")),
    ] {
        let dedicated = placement == ComboboxInputPlacement::Popup;
        let mut view = crate::testing::mount(cx, |_, cx| {
            Project(cx.new(|cx| {
                let mut options = ComboboxOptions::default()
                    .items(Rc::from([ListItem::new("studio", "Studio library").into()]))
                    .default_open(!dedicated);
                options.default_value = Some(single("studio"));
                options.presentation = Some(if dedicated {
                    ComboboxPresentation::Popover
                } else {
                    ComboboxPresentation::Sheet
                });
                options.label = dedicated.then(|| "Search projects".into());
                let mut combo = Combobox::new(options, cx);
                combo.set_parts(
                    ComboboxParts {
                        input_placement: placement,
                        trigger_label: explicit_trigger.map(Into::into),
                        ..Default::default()
                    },
                    cx,
                );
                combo
            }))
        });
        view.settle();
        let root = view.root().clone();
        let trigger = explicit_trigger.unwrap_or("Project Studio library");
        let check = |tree: serde_json::Value, check_editor: bool| {
            let container = tree["nodes"].as_object().unwrap();
            let button = container
                .values()
                .find(|node| node["aria"]["role"] == "Button" && node["aria"]["label"] == trigger)
                .unwrap();
            if dedicated {
                assert_eq!(
                    button["aria"]["description"],
                    "Invalid. Where the file goes"
                );
            } else {
                assert!(button["aria"]["description"].is_null());
            }
            if check_editor {
                let editor = container
                    .values()
                    .find(|node| {
                        node["aria"]["role"] == "TextInput"
                            && node["aria"]["label"]
                                == if dedicated {
                                    "Search projects"
                                } else {
                                    "Project"
                                }
                    })
                    .unwrap_or_else(|| {
                        panic!("missing native editor ({placement:?}): {container:?}")
                    });
                let list = container
                    .values()
                    .find(|node| node["aria"]["role"] == "ListBox")
                    .expect("missing results list");
                assert_eq!(list["aria"]["label"], editor["aria"]["label"]);
                if dedicated {
                    assert!(
                        !editor["aria"]["description"]
                            .as_str()
                            .unwrap_or_default()
                            .contains("Where the file goes")
                    );
                } else {
                    assert_eq!(
                        editor["aria"]["description"],
                        "Invalid. Where the file goes"
                    );
                }
            }
        };
        check(view.accessibility_tree().unwrap(), !dedicated);

        if dedicated {
            let label = view
                .context()
                .debug_bounds("project-label")
                .unwrap()
                .center();
            view.context().simulate_click(label, Default::default());
            view.settle();
            view.context().update(|window, cx| {
                let combo = root.read(cx).0.read(cx);
                assert!(!combo.is_open());
                let control = combo.trigger_control.borrow();
                assert!(control.as_ref().unwrap().is_focused(window));
            });
            view.keys("enter");
            view.settle();
            view.context()
                .update(|_, cx| assert!(root.read(cx).0.read(cx).is_open()));
            check(view.accessibility_tree().unwrap(), true);
        }
    }
}

#[gpui::test]
fn controller_writes_distinguish_a_proposal_from_an_equal_value_or_query(cx: &mut TestAppContext) {
    let controller = create_combobox_controller();
    let changes = Rc::new(RefCell::new(Vec::new()));
    let heard = changes.clone();
    let (_, cx) = cx.add_window_view(|_, cx| {
        let mut options = ComboboxOptions::default().on_query_change(move |query, details| {
            heard.borrow_mut().push((query.clone(), details.composing));
        });
        options.controller = Some(controller.clone());
        Combobox::new(options, cx)
    });
    cx.update(|window, cx| {
        assert!(controller.set_value(single("a"), Default::default(), cx));
        assert!(!controller.set_value(single("a"), Default::default(), cx));
        assert!(controller.set_query("x", Default::default(), window, cx));
        assert!(!controller.set_query("x", Default::default(), window, cx));
        assert!(controller.clear(Default::default(), window, cx));
        assert!(!controller.clear(Default::default(), window, cx));
    });
    let changes = changes.borrow();
    assert_eq!(
        changes
            .iter()
            .map(|(text, composing)| (text.as_ref(), *composing))
            .collect::<Vec<_>>(),
        [("a", false), ("x", false), ("", false)]
    );
}

#[gpui::test]
fn writing_the_displayed_label_starts_a_search_without_a_query_event(cx: &mut TestAppContext) {
    for (reason, mode) in [
        (None, ComboboxAutoHighlight::OnQuery),
        (
            Some(ComboboxQueryChangeReason::ItemPress),
            ComboboxAutoHighlight::Selected,
        ),
    ] {
        let controller = create_combobox_controller();
        let (view, cx) = cx.add_window_view(|_, cx| {
            let mut options = ComboboxOptions::default()
                .items(frameworks())
                .on_query_change(|_, _| panic!("no text changed"));
            options.default_value = Some(single("astro"));
            options.auto_highlight = mode;
            options.controller = Some(controller.clone());
            Combobox::new(options, cx)
        });
        view.update_in(cx, |combo, window, cx| {
            combo.set_open(true, Default::default(), window, cx);
            assert_eq!(combo.list.read(cx).visible_rows().len(), 2);
        });
        cx.update(|window, cx| {
            assert!(!controller.set_query(
                "Astro",
                ComboboxChangeOptions {
                    reason,
                    event: None
                },
                window,
                cx
            ));
            assert_eq!(controller.get_highlighted(cx), Some("astro".into()));
            assert!(controller.highlight(None, window, cx));
            assert_eq!(controller.get_highlighted(cx), None);
            assert!(!controller.set_query("Astro", Default::default(), window, cx));
            assert_eq!(controller.get_highlighted(cx), Some("astro".into()));
        });
        view.update_in(cx, |combo, window, cx| {
            assert_eq!(combo.list.read(cx).visible_rows().len(), 1);
            combo.set_items(
                Rc::from([ListItem::new("astro", "Renamed").into()]),
                window,
                cx,
            );
            assert_eq!(combo.get_query(), "Astro");
            assert!(combo.list.read(cx).visible_rows().is_empty());
            assert_eq!(combo.get_value(), &single("astro"));
        });
    }
}

#[gpui::test]
fn a_search_equal_to_the_label_survives_a_new_selection_until_close(cx: &mut TestAppContext) {
    for owner in [false, true] {
        let changes = Rc::new(RefCell::new(Vec::new()));
        let heard = changes.clone();
        let (view, cx) = cx.add_window_view(|_, cx| {
            let mut options = ComboboxOptions::default()
                .items(frameworks())
                .on_query_change(move |text, _| heard.borrow_mut().push(text.clone()));
            if owner {
                options.value = Some(single("astro"));
            } else {
                options.default_value = Some(single("astro"));
            }
            Combobox::new(options, cx)
        });
        view.update_in(cx, |combo, window, cx| {
            combo.set_open(true, Default::default(), window, cx);
            assert!(!combo.set_query("Astro", Default::default(), window, cx));
            if owner {
                combo.sync(Some(single("next")), None, None, window, cx);
            } else {
                assert!(combo.set_value(single("next"), Default::default(), cx));
            }
            assert_eq!(combo.get_value(), &single("next"));
            assert_eq!(combo.get_query(), "Astro");
            assert!(changes.borrow().is_empty());
            combo.close(Default::default(), window, cx);
        });
        crate::testing::settle(cx);
        view.read_with(cx, |combo, _| assert_eq!(combo.get_query(), "Next.js"));
        assert_eq!(*changes.borrow(), [SharedString::from("Next.js")]);
    }
}

#[gpui::test]
fn public_combobox_writes_distinguish_restore_reset_clear_and_query(cx: &mut TestAppContext) {
    for multiple in [false, true] {
        for guard in ["disabled", "read-only", "fieldset"] {
            let controller = create_combobox_controller();
            let (root, cx) = cx.add_window_view(|_, cx| {
                let mut options = ComboboxOptions::default()
                    .disabled(guard == "disabled")
                    .read_only(guard == "read-only")
                    .controller(Some(controller.clone()))
                    .on_value_change(|_, details| {
                        assert_eq!(details.reason, ComboboxValueChangeReason::Reset)
                    });
                options.multiple = multiple;
                let mut combo = Combobox::new(options, cx);
                combo.field.disabled = guard == "fieldset";
                combo
            });
            let empty = if multiple {
                ComboboxSelection::Multiple(Vec::new())
            } else {
                ComboboxSelection::Single(None)
            };
            let value = if multiple {
                ComboboxSelection::Multiple(vec!["b".into()])
            } else {
                single("b")
            };
            cx.update(|window, cx| {
                let options = |reason| ComboboxChangeOptions {
                    reason: Some(reason),
                    event: None,
                };
                assert!(!controller.set_value(
                    value.clone(),
                    options(ComboboxValueChangeReason::Restore),
                    cx
                ));
                assert_eq!(controller.get_value(cx).as_ref(), Some(&empty), "{guard}");
                assert!(controller.set_value(
                    value.clone(),
                    options(ComboboxValueChangeReason::Reset),
                    cx
                ));
                assert!(!controller.clear(options(ComboboxValueChangeReason::Reset), window, cx));
                assert_eq!(controller.get_value(cx).as_ref(), Some(&value), "{guard}");
                assert!(controller.set_query("abc", Default::default(), window, cx));
                assert!(!controller.set_query("abc", Default::default(), window, cx));
            });
            root.read_with(cx, |combo, _| assert_eq!(combo.get_query(), "abc"));
        }
    }
}

#[gpui::test]
fn combobox_value_icon_only_requests_the_one_selected_item(cx: &mut TestAppContext) {
    let selection = |keys: &[&'static str]| {
        ComboboxSelection::Multiple(keys.iter().copied().map(Value::from).collect())
    };
    let (view, cx) = cx.add_window_view(|_, cx| {
        let mut options = ComboboxOptions::default().items(frameworks());
        options.multiple = true;
        options.default_value = Some(selection(&["next"]));
        Combobox::new(options, cx)
    });
    let check = |cx: &mut gpui::VisualTestContext, expected: Option<&str>| {
        crate::testing::settle(cx);
        view.read_with(cx, |combo, _| {
            let icon = ComboboxValueIcon::bind(combo, |value| {
                assert_eq!(
                    value.get::<SharedString>().map(|key| key.as_ref()),
                    expected
                );
                Some(div())
            });
            assert_eq!(icon.is_some(), expected.is_some());
            assert!(ComboboxValueIcon::bind(combo, |_| None).is_none());
        });
    };
    check(cx, Some("next"));
    for (keys, expected) in [
        (&["next", "astro"][..], None),
        (&["astro"][..], Some("astro")),
        (&[][..], None),
    ] {
        view.update(cx, |combo, cx| {
            assert!(combo.set_value(selection(keys), Default::default(), cx));
        });
        check(cx, expected);
    }
}

#[gpui::test]
fn locale_changes_reformat_mounted_combobox_value_for_anchor_and_popup_inputs(
    cx: &mut TestAppContext,
) {
    struct Summary {
        combo: Entity<Combobox>,
        label: Option<SharedString>,
        localized_count: bool,
        limit: usize,
    }

    impl Render for Summary {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let props = ComboboxValueProps {
                max_labels: Some(self.limit),
                get_more_label: if self.localized_count {
                    Some(Rc::new(|count| format!("{count} más").into()))
                } else {
                    None
                },
            };
            div()
                .child(ComboboxValue::bind(self.combo.read(cx), &props, |state| {
                    self.label = state.label.clone();
                    div().children(state.label)
                }))
                .child(self.combo.clone())
        }
    }

    fn selection(keys: &[&'static str]) -> ComboboxSelection {
        ComboboxSelection::Multiple(keys.iter().copied().map(Value::from).collect())
    }

    fn summary(
        cx: &mut Context<Summary>,
        placement: ComboboxInputPlacement,
        controller: ComboboxController,
        locale: Option<&'static str>,
        keys: &[&'static str],
    ) -> Summary {
        Summary {
            combo: cx.new(|cx| {
                let mut options = ComboboxOptions::default().items(Rc::from([
                    ListItem::new("apple", "Apple").into(),
                    ListItem::new("banana", "Banana").into(),
                    ListItem::new("orange", "Orange").into(),
                    ListItem::new("pear", "Pear").into(),
                ]));
                options.controller = Some(controller);
                options.multiple = true;
                options.locale = locale.map(SharedString::from);
                options.default_value = Some(selection(keys));
                let mut combo = Combobox::new(options, cx);
                combo.set_parts(
                    ComboboxParts {
                        input_placement: placement,
                        trigger: Some(Rc::new(|_, trigger| div().child(trigger.child("Fruit")))),
                        ..Default::default()
                    },
                    cx,
                );
                combo
            }),
            label: None,
            localized_count: true,
            limit: 2,
        }
    }

    fn label(view: &Entity<Summary>, cx: &mut gpui::VisualTestContext) -> SharedString {
        crate::testing::settle(cx);
        view.read_with(cx, |view, _| view.label.clone().expect("mounted label"))
    }

    for placement in [
        ComboboxInputPlacement::Anchor,
        ComboboxInputPlacement::Popup,
    ] {
        let controller = create_combobox_controller();
        let (view, visual) = cx.add_window_view(|_, cx| Summary {
            limit: 1,
            ..summary(
                cx,
                placement,
                controller.clone(),
                None,
                &["apple", "banana", "orange"],
            )
        });
        assert_eq!(label(&view, visual), "Apple and 2 más");
        let combo = view.read_with(visual, |view, _| view.combo.clone());
        visual.update(|window, cx| {
            assert!(controller.set_open(true, Default::default(), window, cx));
            combo.update(cx, |combo, cx| combo.set_locale(Some("es".into()), cx));
            // The sibling summary reads the live ComboBox.
            view.update(cx, |_, cx| cx.notify());
        });
        assert_eq!(label(&view, visual), "Apple y 2 más");

        visual.update(|_, cx| {
            assert!(controller.is_open(cx));
            assert_eq!(controller.get_value(cx).unwrap().values().len(), 3);
            assert!(controller.set_value(
                selection(&["apple", "banana", "orange", "pear"]),
                Default::default(),
                cx
            ));
        });
        view.update(visual, |view, cx| {
            view.limit = 2;
            view.localized_count = false;
            cx.notify();
        });
        assert_eq!(label(&view, visual), "Apple, Banana, and 2 more");

        let samples = [
            (&["apple", "banana", "pear"][..], "Apple, Banana y 1 más"),
            (&["apple", "banana"][..], "Apple y Banana"),
        ];
        // Finish exercising the live window before borrowing the test context for a fresh one.
        let mut live_labels = Vec::new();
        for (keys, expected) in samples {
            visual.update(|_, cx| {
                assert!(controller.set_value(selection(keys), Default::default(), cx));
                view.update(cx, |view, cx| {
                    view.localized_count = true;
                    cx.notify();
                });
            });
            let live = label(&view, visual);
            assert_eq!(live, expected);
            visual.update(|_, cx| {
                assert!(controller.is_open(cx));
                assert_eq!(controller.get_value(cx).unwrap().values().len(), keys.len());
            });

            live_labels.push(live);
        }
        for ((keys, _), live) in samples.into_iter().zip(live_labels) {
            let (fresh_view, fresh) = cx.add_window_view(|_, cx| {
                summary(
                    cx,
                    placement,
                    create_combobox_controller(),
                    Some("es"),
                    keys,
                )
            });
            assert_eq!(label(&fresh_view, fresh), live);
        }
    }
}

#[gpui::test]
fn combobox_reset_uses_the_initial_selection_instead_of_the_mount_query(cx: &mut TestAppContext) {
    for (multiple, controlled, has_default, expected) in [
        (true, false, true, ""),
        (false, false, true, "Astro"),
        (false, true, true, "Astro"),
        (false, true, false, "mount search"),
    ] {
        let initial = if multiple {
            ComboboxSelection::Multiple(vec!["astro".into()])
        } else {
            single("astro")
        };
        let proposals = Rc::new(RefCell::new(Vec::new()));
        let heard = proposals.clone();
        let (view, cx) = cx.add_window_view(|_, cx| FormView {
            combo: cx.new(|cx| {
                let mut options = ComboboxOptions::default()
                    .items(frameworks())
                    .on_value_change(move |value, details| {
                        heard.borrow_mut().push((value.clone(), details.reason));
                    });
                options.multiple = multiple;
                options.default_query = Some("mount search".into());
                options.value = controlled.then(|| single("next"));
                options.default_value = has_default.then(|| initial.clone());
                Combobox::new(options, cx)
            }),
            submitted: Rc::default(),
            form: crate::form::FormController::new(),
        });
        view.update_in(cx, |view, window, cx| {
            assert_eq!(view.combo.read(cx).get_query(), "mount search");
            view.form.reset(window, cx);
            let combo = view.combo.read(cx);
            assert_eq!(combo.get_query(), expected);
            if controlled {
                assert_eq!(combo.get_value(), &single("next"));
            }
            if controlled && has_default {
                assert_eq!(
                    *proposals.borrow(),
                    [(initial, ComboboxValueChangeReason::Reset)]
                );
            } else {
                assert!(proposals.borrow().is_empty());
            }
        });
    }
}

#[gpui::test]
fn a_native_form_reset_can_restore_a_disabled_combobox(cx: &mut TestAppContext) {
    let controller = create_combobox_controller();
    let (view, cx) = cx.add_window_view(|_, cx| FormView {
        combo: cx.new(|cx| {
            let mut options = ComboboxOptions::default().items(frameworks());
            options.default_value = Some(single("astro"));
            options.controller = Some(controller.clone());
            Combobox::new(options, cx)
        }),
        submitted: Rc::default(),
        form: crate::form::FormController::new(),
    });
    cx.update(|_, cx| assert!(controller.set_value(single("next"), Default::default(), cx)));
    view.update_in(cx, |view, _, cx| {
        view.combo
            .update(cx, |combo, cx| combo.set_disabled(true, cx));
    });
    crate::testing::settle(cx);
    view.update_in(cx, |view, window, cx| {
        assert!(!controller.set_value(
            single("astro"),
            ComboboxChangeOptions {
                reason: Some(ComboboxValueChangeReason::Restore),
                event: None
            },
            cx,
        ));
        view.form.reset(window, cx);
        assert_eq!(controller.get_value(cx), Some(single("astro")));
        assert_eq!(controller.get_query(cx).as_deref(), Some("Astro"));
    });
}

#[gpui::test]
fn combobox_orders_scored_matches_and_preserves_source_order_for_contains(cx: &mut TestAppContext) {
    let ranked = ListFilter::Rank(Rc::new(|item, query| {
        let score = crate::text::fuzzy_score(&item.label, query);
        if score >= 0.6 { score } else { 0. }
    }));
    let items: ListData =
        Rc::from(["JavaScript", "Lava", "Java"].map(|name| ListItem::new(name, name).into()));
    for initial in [ListFilter::Contains, ranked.clone()] {
        let (view, cx) = cx.add_window_view(|_, cx| {
            Combobox::new(
                ComboboxOptions::default()
                    .items(items.clone())
                    .filter(initial.clone()),
                cx,
            )
        });
        view.update_in(cx, |combo, window, cx| combo.focus(window, cx));
        cx.simulate_keystrokes("j a v a");
        let check = |combo: &Combobox, cx: &App, filter: &ListFilter| {
            let rows = combo.list.read(cx).visible_rows();
            let labels = rows
                .iter()
                .map(|row| row.label.as_ref())
                .collect::<Vec<_>>();
            assert_eq!(
                labels,
                if matches!(filter, ListFilter::Rank(_)) {
                    ["Java", "JavaScript"]
                } else {
                    ["JavaScript", "Java"]
                }
            );
        };
        view.read_with(cx, |combo, cx| check(combo, cx, &initial));
        for filter in [ranked.clone(), ListFilter::Contains] {
            view.update_in(cx, |combo, window, cx| {
                combo.set_filter(filter.clone(), window, cx)
            });
            cx.run_until_parked();
            view.read_with(cx, |combo, cx| check(combo, cx, &filter));
        }
    }
}

#[gpui::test]
fn animated_suggestions_report_only_settled_open_and_close_sessions(cx: &mut TestAppContext) {
    let completed = Rc::new(RefCell::new(Vec::new()));
    let heard = completed.clone();
    let (root, cx) = cx.add_window_view(|_, cx| {
        let options = ComboboxOptions::default()
            .items(frameworks())
            .on_open_change_complete(move |open| heard.borrow_mut().push(open));
        let mut combo = Combobox::new(options, cx);
        combo.set_parts(
            ComboboxParts {
                content_props: ComboboxContentProps {
                    enter_duration: Duration::from_millis(100),
                    exit_duration: Duration::from_millis(100),
                    ..Default::default()
                },
                ..Default::default()
            },
            cx,
        );
        combo
    });
    for value in [true, false, true] {
        root.update_in(cx, |combo, w, cx| {
            assert!(combo.set_open(value, Default::default(), w, cx))
        });
        crate::testing::settle(cx);
        cx.executor().advance_clock(Duration::from_millis(50));
        cx.run_until_parked();
        assert!(completed.borrow().is_empty());
    }
    cx.executor().advance_clock(Duration::from_millis(50));
    cx.run_until_parked();
    assert_eq!(*completed.borrow(), [true]);
    root.update_in(cx, |combo, w, cx| {
        assert!(combo.set_open(false, Default::default(), w, cx))
    });
    crate::testing::settle(cx);
    assert_eq!(*completed.borrow(), [true]);
    cx.executor().advance_clock(Duration::from_millis(100));
    cx.run_until_parked();
    assert_eq!(*completed.borrow(), [true, false]);
}
