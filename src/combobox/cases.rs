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
    });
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
            combo.set_query("unfinished search", Default::default(), window, cx);
        });
        view.form.submit(window, cx);
        assert_eq!(
            view.submitted.borrow().get("framework").map(AsRef::as_ref),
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
fn opening_arrow_highlights_an_existing_selection_before_moving(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|_, cx| {
        let mut options = ComboboxOptions::default().items(frameworks());
        options.default_value = Some(single("astro"));
        Combobox::new(options, cx)
    });
    view.update_in(cx, |combo, window, cx| combo.focus(window, cx));
    cx.simulate_keystrokes("down");
    view.read_with(cx, |combo, cx| {
        assert!(combo.is_open());
        assert_eq!(combo.get_highlighted(cx), Some("astro".into()));
        assert_eq!(combo.get_value(), &single("astro"));
    });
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

#[gpui::test]
fn select_all_is_mixed_and_unavailable_when_over_the_limit(cx: &mut TestAppContext) {
    let fruits: ListData = vec![
        "apple".into(),
        "banana".into(),
        "orange".into(),
        ListItem::new("pear", "Pear").disabled(true).into(),
    ]
    .into();
    let (view, cx) = cx.add_window_view(|_, cx| {
        let mut options = ComboboxOptions::default().items(fruits).max_selected(2);
        options.multiple = true;
        options.default_value = Some(ComboboxSelection::Multiple(vec!["banana".into()]));
        Combobox::new(options, cx)
    });
    view.update(cx, |combo, cx| {
        let state = ComboboxSelectAll::state(combo, cx);
        assert!(state.indeterminate && state.disabled && !state.checked);
        combo.toggle_all(cx);
        assert_eq!(combo.get_value().values(), &["banana".into()]);
    });
}

#[gpui::test]
fn group_toggle_limits_changes_to_enabled_search_matches(cx: &mut TestAppContext) {
    let fruits: ListData = vec![
        "apple".into(),
        "banana".into(),
        "orange".into(),
        ListItem::new("plantain", "Plantain").disabled(true).into(),
    ]
    .into();
    let (view, cx) = cx.add_window_view(|_, cx| {
        let mut options = ComboboxOptions::default().items(fruits);
        options.multiple = true;
        options.default_value = Some(ComboboxSelection::Multiple(vec!["apple".into()]));
        Combobox::new(options, cx)
    });
    view.update_in(cx, |combo, window, cx| {
        combo.set_open(true, Default::default(), window, cx);
        combo.set_query("an", Default::default(), window, cx);
        combo.toggle_all(cx);
        assert_eq!(
            combo.get_value().values(),
            &["apple".into(), "banana".into(), "orange".into()]
        );
        assert!(ComboboxSelectAll::state(combo, cx).checked);
        combo.toggle_all(cx);
        assert_eq!(combo.get_value().values(), &["apple".into()]);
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
    root.update_in(cx, |combo, window, cx| {
        combo.set_items(
            Rc::from([ListItem::new("banana", "Banana").into()]),
            window,
            cx,
        );
        assert_eq!(combo.get_highlighted(cx), None);
    });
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
    for multiple in [false, true] {
        let executor = cx.executor();
        let (root, cx) = cx.add_window_view(move |_, cx| {
            let mut options = ComboboxOptions::default()
                .items(Rc::from([ListItem::new("kiwifruit", "Kiwifruit").into()]))
                .auto_highlight(ComboboxAutoHighlight::Always);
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
            if multiple {
                combo.set_query("Ast", Default::default(), window, cx);
            } else {
                combo.set_open(false, Default::default(), window, cx);
                combo.set_open(true, Default::default(), window, cx);
            }
        });
        cx.executor().advance_clock(Duration::from_millis(20));
        cx.run_until_parked();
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
fn combobox_focus_out_emits_a_single_close(cx: &mut TestAppContext) {
    let closes = Rc::new(Cell::new(0));
    let attempts = closes.clone();
    let (view, cx) = cx.add_window_view(|_, cx| {
        let options = ComboboxOptions::default()
            .items(frameworks())
            .default_open(true)
            .on_open_change(move |open, details| {
                assert!(!open);
                assert_eq!(details.reason, ChangeReason::FocusOut);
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
