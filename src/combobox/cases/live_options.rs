use super::*;

fn retitled_items() -> ListData {
    Rc::from([
        ListItem::new("astro", "Fresh Astro").into(),
        ListItem::new("next", "Fresh Next").into(),
        ListItem::new("old", "Archived").into(),
    ])
}

fn updated_options() -> ComboboxOptions {
    let mut options = ComboboxOptions::default().items(retitled_items());
    options.multiple = true;
    options.value = Some(ComboboxSelection::Multiple(vec!["astro".into()]));
    options.query = Some("Fresh".into());
    options.open = Some(true);
    options.max_selected = Some(1);
    options
}

#[gpui::test]
fn mounted_option_updates_match_fresh_combobox_without_proposals(app: &mut TestAppContext) {
    let attempts = Rc::new(RefCell::new(Vec::new()));
    let (view, cx) = app.add_window_view(|_, cx| {
        let mut options = ComboboxOptions::default().items(frameworks());
        options.multiple = true;
        options.value = Some(ComboboxSelection::Multiple(vec!["next".into()]));
        options.query = Some("Next.js".into());
        options.open = Some(false);
        Combobox::new(options, cx)
    });
    crate::testing::settle(cx);
    let editor = view.read_with(cx, |combo, _| combo.input_controller().editor().unwrap());
    view.update_in(cx, |combo, window, cx| {
        let queried = attempts.clone();
        let opened = attempts.clone();
        let chosen = attempts.clone();
        combo.set_options(
            updated_options()
                .on_query_change(move |_, _| queried.borrow_mut().push("query"))
                .on_value_change(move |_, _| chosen.borrow_mut().push("value"))
                .on_open_change(move |_, _| opened.borrow_mut().push("open")),
            window,
            cx,
        );
    });
    crate::testing::settle(cx);

    let state = |combo: &Combobox, cx: &App| {
        (
            combo.get_value().clone(),
            combo.get_query(),
            combo.is_open(),
            combo
                .list
                .read(cx)
                .visible_rows()
                .iter()
                .map(|row| row.label.clone())
                .collect::<Vec<_>>(),
        )
    };
    let live = view.read_with(cx, |combo, cx| {
        let after = combo.input_controller().editor().unwrap();
        assert_eq!(after.entity_id(), editor.entity_id());
        assert_eq!(after.read(cx).value(), "Fresh");
        state(combo, cx)
    });
    assert_eq!(live.0, ComboboxSelection::Multiple(vec!["astro".into()]));
    assert!(live.2);
    assert_eq!(
        live.3,
        [SharedString::from("Fresh Astro"), "Fresh Next".into()]
    );
    view.update_in(cx, |combo, window, cx| {
        assert!(!combo.set_value(
            ComboboxSelection::Multiple(vec!["astro".into(), "next".into()]),
            Default::default(),
            cx,
        ));
        let mut locked = updated_options();
        locked.open = Some(false);
        locked.read_only = true;
        combo.set_options(locked.clone(), window, cx);
        assert!(!combo.is_open());
        assert!(combo.read_only());
        assert!(!combo.set_value(
            ComboboxSelection::Multiple(vec!["next".into()]),
            Default::default(),
            cx,
        ));
        locked.disabled = true;
        locked.read_only = false;
        combo.set_options(locked, window, cx);
        assert!(combo.is_disabled());
        assert!(!combo.set_value(
            ComboboxSelection::Multiple(vec!["next".into()]),
            Default::default(),
            cx,
        ));
    });
    assert!(attempts.borrow().is_empty(), "{attempts:?}");

    let (fresh, cx) = app.add_window_view(|_, cx| Combobox::new(updated_options(), cx));
    crate::testing::settle(cx);
    assert_eq!(fresh.read_with(cx, state), live);
}

#[gpui::test]
fn swapping_combobox_controllers_retains_the_uncontrolled_edit_and_editor(
    app: &mut TestAppContext,
) {
    let first = create_combobox_controller();
    let next = create_combobox_controller();
    let (view, cx) = app.add_window_view(|_, cx| {
        Combobox::new(
            ComboboxOptions::default()
                .items(frameworks())
                .controller(Some(first.clone())),
            cx,
        )
    });
    crate::testing::settle(cx);
    let editor = view.read_with(cx, |combo, _| combo.input_controller().editor().unwrap());
    cx.update(|window, cx| {
        assert!(first.set_value(single("next"), Default::default(), cx));
        assert!(first.set_query("as", Default::default(), window, cx));
        first.focus(window, cx);
    });
    view.update_in(cx, |combo, window, cx| {
        let mut options = ComboboxOptions::default()
            .items(retitled_items())
            .controller(Some(next.clone()));
        options.default_value = Some(single("astro"));
        options.default_query = Some("Fresh".into());
        combo.set_options(options, window, cx);
    });
    crate::testing::settle(cx);
    cx.update(|window, cx| {
        assert!(first.get_value(cx).is_none());
        assert!(!first.set_query("obsolete", Default::default(), window, cx));
        assert_eq!(next.get_value(cx), Some(single("next")));
        assert_eq!(next.get_query(cx).as_deref(), Some("as"));
        let after = view.read(cx).input_controller().editor().unwrap();
        assert_eq!(after.entity_id(), editor.entity_id());
        assert!(after.read(cx).focus().is_focused(window));
        assert!(next.set_query("Fresh", Default::default(), window, cx));
        assert_eq!(view.read(cx).get_query(), "Fresh");
    });
}

#[gpui::test]
fn reconfigure_relabels_the_new_selection_and_rekeys_cached_items(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|_, cx| {
        let mut options = ComboboxOptions::default().items(frameworks());
        options.value = Some(single("next"));
        Combobox::new(options, cx)
    });
    let changes = Rc::new(RefCell::new(Vec::new()));
    let heard = changes.clone();
    view.update_in(cx, |combo, window, cx| {
        assert_eq!(combo.get_query(), "Next.js");
        let mut next = ComboboxOptions::default()
            .items(retitled_items())
            .on_query_change(move |label, details| {
                heard.borrow_mut().push(label.clone());
                // An owner-supplied selection has already set its display text.
                details.cancel();
            });
        next.value = Some(single("astro"));
        combo.set_options(next.clone(), window, cx);
        assert_eq!(combo.get_query(), "Fresh Astro");
        assert_eq!(*changes.borrow(), ["Fresh Astro"]);

        next.items = frameworks();
        combo.set_options(next.clone(), window, cx);
        assert_eq!(combo.get_query(), "Astro");
        assert_eq!(*changes.borrow(), ["Fresh Astro"]);
        let list = combo.list.clone();
        assert_eq!(list.read(cx).visible_rows()[0].key, "next");
        next =
            next.item_to_value(|key| format!("id-{}", key.get::<SharedString>().unwrap()).into());
        combo.set_options(next, window, cx);
        assert_eq!(list.read(cx).visible_rows()[0].key, "id-next");
        combo.set_options(ComboboxOptions::default().items(frameworks()), window, cx);
        assert!(combo.set_query("Ast", Default::default(), window, cx));
        combo.set_options(
            ComboboxOptions::default().items(retitled_items()),
            window,
            cx,
        );
        assert_eq!(combo.get_query(), "Ast");
    });
}

#[gpui::test]
fn a_controller_keeps_its_latest_owner_when_the_previous_root_updates(cx: &mut TestAppContext) {
    let controller = create_combobox_controller();
    let options = ComboboxOptions::default().controller(Some(controller.clone()));
    let (view, cx) = cx.add_window_view(|_, cx| Combobox::new(options.clone(), cx));
    let other = cx.new(|cx| Combobox::new(options.clone(), cx));
    view.update_in(cx, |combo, window, cx| {
        combo.set_options(options, window, cx);
        assert_eq!(controller.entity(), Some(other.clone()));
        combo.set_options(ComboboxOptions::default(), window, cx);
        assert_eq!(controller.entity(), Some(other.clone()));
    });
}

#[gpui::test]
fn changing_multiple_reshapes_both_the_selection_and_the_reset_default(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|_, cx| FormView {
        combo: cx.new(|cx| Combobox::new(ComboboxOptions::default().items(frameworks()), cx)),
        submitted: Rc::default(),
        form: crate::form::FormController::new(),
    });
    crate::testing::settle(cx);
    view.update_in(cx, |view, window, cx| {
        view.combo.update(cx, |combo, cx| {
            let mut options = ComboboxOptions::default().items(frameworks());
            options.default_value = Some(single("astro"));
            assert!(combo.set_value(single("next"), Default::default(), cx));
            combo.set_options(options.clone(), window, cx);
            assert_eq!(combo.get_value(), &single("next"));
            options.default_value = None;
            options.multiple = true;
            combo.set_options(options, window, cx);
            assert_eq!(
                combo.get_value(),
                &ComboboxSelection::Multiple(vec!["next".into()])
            );
        });
        view.form.reset(window, cx);
        view.combo.update(cx, |combo, cx| {
            assert_eq!(
                combo.get_value(),
                &ComboboxSelection::Multiple(vec!["astro".into()])
            );
            assert_eq!(combo.get_query(), "");
            assert!(combo.set_value(
                ComboboxSelection::Multiple(vec!["next".into(), "astro".into()]),
                Default::default(),
                cx
            ));
            combo.set_options(ComboboxOptions::default().items(frameworks()), window, cx);
            assert_eq!(combo.get_value(), &single("next"));
            assert_eq!(combo.get_query(), "Next.js");
        });
        view.form.reset(window, cx);
        assert_eq!(view.combo.read(cx).get_value(), &single("astro"));
        assert_eq!(view.combo.read(cx).get_query(), "Astro");
    });
}

#[gpui::test]
fn enabling_auto_highlight_does_not_move_a_live_keyboard_highlight(cx: &mut TestAppContext) {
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
        let next = ComboboxOptions::default()
            .items(frameworks())
            .auto_highlight(ComboboxAutoHighlight::Always);
        combo.set_options(next, window, cx);
        assert_eq!(combo.get_highlighted(cx), Some("astro".into()));
    });
}

#[gpui::test]
fn refreshing_a_label_keeps_select_all_as_the_keyboard_target(cx: &mut TestAppContext) {
    let mut options = multiple_fruits();
    let (view, cx) = cx.add_window_view(|_, cx| {
        let mut combo = Combobox::new(options.clone(), cx);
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
    cx.simulate_keystrokes("down");
    view.update_in(cx, |combo, window, cx| {
        assert!(ComboboxSelectAll::state(combo, cx).highlighted);
        options.label = Some("Refresh fruit".into());
        combo.set_options(options, window, cx);
        assert!(ComboboxSelectAll::state(combo, cx).highlighted);
    });
    cx.simulate_keystrokes("enter");
    view.read_with(cx, |combo, cx| {
        assert!(ComboboxSelectAll::state(combo, cx).checked)
    });
}
