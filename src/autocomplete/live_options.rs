use super::*;
use crate::lists::ListItem;
use gpui::TestAppContext;
use std::cell::RefCell;

#[gpui::test]
fn live_open_on_focus_matches_the_fresh_default_and_can_be_enabled_then_disabled(
    app: &mut TestAppContext,
) {
    let (view, cx) = app.add_window_view(|_, cx| {
        Autocomplete::new(
            AutocompleteOptions {
                items: Rc::from([ListItem::new("Apple", "Apple").into()]),
                ..Default::default()
            },
            cx,
        )
    });
    cx.update(|window, _| window.activate_window());
    crate::testing::settle(cx);
    for (index, open_on_focus) in [false, true, false].into_iter().enumerate() {
        cx.update(|window, cx| window.blur(cx));
        crate::testing::settle(cx);
        if index > 0 {
            view.update_in(cx, |field, window, cx| {
                field.set_options(
                    AutocompleteOptions {
                        open_on_focus,
                        items: Rc::from([ListItem::new("Apple", "Apple").into()]),
                        ..Default::default()
                    },
                    window,
                    cx,
                );
            });
        }
        view.read_with(cx, |field, cx| assert!(!field.is_open(cx)));
        view.update_in(cx, |field, window, cx| field.focus(window, cx));
        crate::testing::settle(cx);
        view.read_with(cx, |field, cx| assert_eq!(field.is_open(cx), open_on_focus));
        if open_on_focus {
            cx.simulate_keystrokes("escape");
            crate::testing::settle(cx);
            view.read_with(cx, |field, cx| assert!(!field.is_open(cx)));
        }
    }
}

#[gpui::test]
fn live_autocomplete_options_keep_editor_and_api_while_replacing_owner_and_suggestions(
    app: &mut TestAppContext,
) {
    let old = create_autocomplete_controller();
    let next = create_autocomplete_controller();
    let stale_events = Rc::new(RefCell::new(Vec::new()));
    let current_events = Rc::new(RefCell::new(Vec::new()));
    let (view, cx) = app.add_window_view(|_, cx| {
        let events = stale_events.clone();
        Autocomplete::new(
            AutocompleteOptions {
                controller: Some(old.clone()),
                value: Some("Ap".into()),
                items: Rc::from([ListItem::new("Apple", "Apple").into()]),
                ..Default::default()
            }
            .on_value_change(move |value, _| events.borrow_mut().push(value.clone())),
            cx,
        )
    });
    cx.update(|window, _| window.activate_window());
    crate::testing::settle(cx);
    let (api, editor) = view.read_with(cx, |field, cx| {
        let editor = field
            .suggestions
            .read(cx)
            .input_controller()
            .editor()
            .unwrap();
        assert_eq!(old.get_value(cx).as_deref(), Some("Ap"));
        (field.api(), editor.entity_id())
    });

    view.update_in(cx, |field, window, cx| {
        field.focus(window, cx);
        assert!(field.set_value("Old", Default::default(), window, cx));
        let events = current_events.clone();
        field.set_options(
            AutocompleteOptions {
                controller: Some(next.clone()),
                value: Some("Pe".into()),
                open: Some(true),
                items: Rc::from([ListItem::new("Pear", "Pear").into()]),
                ..Default::default()
            }
            .on_value_change(move |value, details| {
                events.borrow_mut().push(value.clone());
                details.cancel();
            }),
            window,
            cx,
        );
    });
    crate::testing::settle(cx);
    cx.simulate_keystrokes("down");
    view.read_with(cx, |field, cx| {
        assert_eq!(field.api().id(), api.id());
        let mounted = field
            .suggestions
            .read(cx)
            .input_controller()
            .editor()
            .unwrap();
        assert_eq!(mounted.entity_id(), editor);
        assert_eq!(mounted.read(cx).value(), "Pe");
        assert_eq!(old.get_value(cx), None);
        assert_eq!(next.get_value(cx).as_deref(), Some("Pe"));
        assert_eq!(api.get_value(cx).as_deref(), Some("Pe"));
        assert_eq!(field.get_highlighted(cx).as_deref(), Some("Pear"));
    });
    assert!(
        current_events.borrow().is_empty(),
        "owner sync is not a proposal"
    );
    view.update_in(cx, |field, window, cx| {
        assert!(!field.set_value("New", Default::default(), window, cx));
    });
    assert_eq!(*stale_events.borrow(), ["Old"]);
    assert_eq!(*current_events.borrow(), ["New"]);
}

#[gpui::test]
fn retained_autocomplete_reset_uses_the_latest_default_and_respects_ownership(
    app: &mut TestAppContext,
) {
    use crate::form::{Form, FormController};
    struct Page {
        field: Entity<Autocomplete>,
        form: FormController,
    }
    impl Render for Page {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl gpui::IntoElement {
            use gpui::ParentElement;
            Form::new().controller(&self.form).child(self.field.clone())
        }
    }
    let (view, cx) = app.add_window_view(|_, cx| Page {
        field: cx.new(|cx| {
            Autocomplete::new(
                AutocompleteOptions {
                    default_value: Some("start".into()),
                    ..Default::default()
                },
                cx,
            )
        }),
        form: FormController::new(),
    });
    crate::testing::settle(cx);
    let heard = Rc::new(RefCell::new(Vec::new()));
    for (controlled, default, before, after, proposed) in [
        (None, Some("revised"), "start", "revised", Some("revised")),
        (Some("owner"), Some("next"), "owner", "owner", Some("next")),
        (Some("owner"), None, "owner", "owner", None),
        (None, None, "owner", "next", Some("next")),
    ] {
        let events = heard.clone();
        view.update_in(cx, |page, window, cx| {
            page.field.update(cx, |field, cx| {
                field.set_options(
                    AutocompleteOptions {
                        value: controlled.map(Into::into),
                        default_value: default.map(Into::into),
                        ..Default::default()
                    }
                    .on_value_change(move |text, details| {
                        assert_eq!(details.reason, AutocompleteValueChangeReason::Reset);
                        events.borrow_mut().push(text.clone());
                    }),
                    window,
                    cx,
                )
            });
            assert_eq!(page.field.read(cx).get_value(cx), before);
            page.form.reset(window, cx);
            assert_eq!(page.field.read(cx).get_value(cx), after);
        });
        assert_eq!(heard.take(), proposed.into_iter().collect::<Vec<_>>());
    }
}
