use super::*;
use crate::lists::ListItem;
use gpui::{EntityInputHandler, TestAppContext};
use std::cell::RefCell;

fn fruit() -> AutocompleteOptions {
    AutocompleteOptions {
        items: Rc::from([
            ListItem::new("red", "Crabapple").into(),
            ListItem::new("green", "Apple").into(),
            ListItem::new("orange", "Apricot").into(),
            ListItem::new("yellow", "Banana").into(),
            ListItem::new("cherry", "Cherry").disabled(true).into(),
        ]),
        inline_complete: true,
        ..Default::default()
    }
}

#[gpui::test]
fn inline_text_is_the_value_while_only_typed_text_filters(cx: &mut TestAppContext) {
    let heard = Rc::new(RefCell::new(Vec::new()));
    let (view, cx) = cx.add_window_view(|_, cx| {
        let heard = heard.clone();
        Autocomplete::new(
            fruit().on_value_change(move |text, d| {
                heard
                    .borrow_mut()
                    .push((text.clone(), d.reason, d.item.clone(), d.event.clone()));
            }),
            cx,
        )
    });
    let (api, editor) = view.update_in(cx, |field, window, cx| {
        field.focus(window, cx);
        (
            field.api(),
            field
                .suggestions
                .read(cx)
                .input_controller()
                .editor()
                .unwrap(),
        )
    });
    cx.simulate_keystrokes("b a n");
    cx.update(|window, cx| {
        assert_eq!(api.get_value(cx).unwrap(), "banana");
        assert_eq!(api.get_highlighted(cx).unwrap(), "yellow");
        assert!(!api.set_value("banana", Default::default(), window, cx));
        editor.update(cx, |editor, cx| {
            assert_eq!(editor.value(), "banana");
            assert_eq!(
                editor.selected_text_range(false, window, cx).unwrap().range,
                3..6
            );
        });
    });
    view.read_with(cx, |field, cx| {
        assert_eq!(field.suggestions.read(cx).get_query(), "ban")
    });
    assert_eq!(heard.borrow().len(), 1);
    assert_eq!(heard.borrow()[0].0, "banana");
    assert_eq!(
        heard.borrow()[0].1,
        AutocompleteValueChangeReason::InputChange
    );
    cx.simulate_keystrokes("escape");
    view.read_with(cx, |field, cx| {
        assert_eq!(field.get_value(cx), "ban");
        assert_eq!(editor.read(cx).value(), "ban");
    });
    let events = heard.borrow();
    assert_eq!(events.len(), 2);
    assert_eq!(events[1].0, "ban");
    assert_eq!(events[1].1, AutocompleteValueChangeReason::EscapeKey);
    assert!(matches!(&events[1].3, Some(InputEvent::Key(event)) if event.keystroke.key=="escape"));
}

#[gpui::test]
fn inline_arrows_fill_the_label_and_keep_the_query_until_acceptance(cx: &mut TestAppContext) {
    let heard = Rc::new(RefCell::new(Vec::new()));
    let (view, cx) = cx.add_window_view(|_, cx| {
        let heard = heard.clone();
        Autocomplete::new(
            fruit().on_value_change(move |text, d| {
                heard
                    .borrow_mut()
                    .push((text.clone(), d.reason, d.event.clone()));
            }),
            cx,
        )
    });
    view.update_in(cx, |field, window, cx| field.focus(window, cx));
    cx.simulate_keystrokes("a p");
    view.read_with(cx, |field, cx| {
        assert_eq!(field.get_value(cx), "apple");
        assert_eq!(field.get_highlighted(cx).unwrap(), "green");
    });
    cx.simulate_keystrokes("down");
    view.read_with(cx, |field, cx| {
        assert_eq!(field.get_value(cx), "Apricot");
        assert_eq!(field.get_highlighted(cx).unwrap(), "orange");
    });
    {
        let events = heard.borrow();
        let (text, reason, event) = events.last().unwrap();
        assert_eq!(text, "Apricot");
        assert_eq!(*reason, AutocompleteValueChangeReason::ListNavigation);
        assert!(matches!(event, Some(InputEvent::Key(event)) if event.keystroke.key=="down"));
    }
    let count = heard.borrow().len();
    cx.simulate_keystrokes("right escape");
    view.read_with(cx, |field, cx| {
        assert_eq!(field.get_value(cx), "Apricot");
        assert!(!field.is_open(cx));
    });
    assert_eq!(heard.borrow().len(), count);
}

#[gpui::test]
fn inline_owner_acknowledgement_retains_filter_and_replacement_starts_a_new_one(
    cx: &mut TestAppContext,
) {
    let events = Rc::new(RefCell::new(Vec::new()));
    let (view, cx) = cx.add_window_view(|_, cx| {
        let events = events.clone();
        let mut options = fruit().on_value_change(move |value, _| {
            events.borrow_mut().push(value.clone());
        });
        options.value = Some("".into());
        Autocomplete::new(options, cx)
    });
    view.update_in(cx, |field, window, cx| field.focus(window, cx));
    cx.simulate_keystrokes("a");
    let accept = |value: &'static str, cx: &mut gpui::VisualTestContext| {
        view.update_in(cx, |field, window, cx| {
            field.sync(Some(value.into()), Some(true), window, cx);
            assert_eq!(field.get_value(cx), value);
        });
    };
    assert_eq!(*events.borrow(), ["apple"]);
    view.read_with(cx, |field, cx| assert_eq!(field.get_value(cx), ""));
    accept("apple", cx);
    cx.simulate_keystrokes("down");
    assert_eq!(*events.borrow(), ["apple", "Apricot"]);
    accept("Apricot", cx);
    view.read_with(cx, |field, cx| {
        assert_eq!(field.get_highlighted(cx).as_deref(), Some("orange"));
        assert_eq!(field.suggestions.read(cx).get_query(), "a");
    });
    accept("ban", cx);
    crate::testing::settle(cx);
    view.read_with(cx, |field, cx| {
        assert_eq!(field.get_highlighted(cx).as_deref(), Some("yellow"));
        let combo = field.suggestions.read(cx);
        assert_eq!(combo.get_query(), "ban");
        assert_eq!(
            combo.input_controller().editor().unwrap().read(cx).value(),
            "ban"
        );
    });
    assert_eq!(*events.borrow(), ["apple", "Apricot"]);
}

#[gpui::test]
fn inline_rejected_text_and_escape_each_offer_one_change(cx: &mut TestAppContext) {
    let seen = Rc::new(RefCell::new(Vec::new()));
    let (view, cx) = cx.add_window_view(|_, cx| {
        let seen = seen.clone();
        Autocomplete::new(
            fruit().on_value_change(move |text, d| {
                seen.borrow_mut().push(text.clone());
                if text == "banana" || d.reason == AutocompleteValueChangeReason::EscapeKey {
                    d.cancel();
                }
            }),
            cx,
        )
    });
    view.update_in(cx, |field, window, cx| field.focus(window, cx));
    cx.simulate_keystrokes("b");
    view.read_with(cx, |field, cx| assert_eq!(field.get_value(cx), ""));
    cx.simulate_keystrokes("a escape");
    view.read_with(cx, |field, cx| {
        assert_eq!(field.get_value(cx), "apple");
        let editor = field
            .suggestions
            .read(cx)
            .input_controller()
            .editor()
            .unwrap();
        assert_eq!(editor.read(cx).value(), "apple");
    });
    assert_eq!(*seen.borrow(), ["banana", "apple", "a"]);
}

#[gpui::test]
fn inline_form_and_controller_read_the_same_text_before_and_after_a_pick(cx: &mut TestAppContext) {
    use crate::form::{Form, FormController, FormData};
    use gpui::ParentElement;
    struct Page {
        field: Entity<Autocomplete>,
        form: FormController,
        submitted: Rc<RefCell<FormData>>,
    }
    impl Render for Page {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl gpui::IntoElement {
            let submitted = self.submitted.clone();
            Form::new()
                .controller(&self.form)
                .on_submit(move |data, _, _| {
                    submitted.replace(data.clone());
                })
                .child(self.field.clone())
        }
    }
    let (view, cx) = cx.add_window_view(|_, cx| Page {
        field: cx.new(|cx| {
            let mut options = fruit();
            options.name = Some("fruit".into());
            Autocomplete::new(options, cx)
        }),
        form: FormController::new(),
        submitted: Rc::default(),
    });
    view.update_in(cx, |page, window, cx| {
        page.field.read(cx).api().focus(window, cx)
    });
    for (keys, expected, open) in [("b a", "banana", true), ("enter", "Banana", false)] {
        cx.simulate_keystrokes(keys);
        view.update_in(cx, |page, window, cx| {
            let field = page.field.read(cx);
            assert_eq!(field.api().get_value(cx).as_deref(), Some(expected));
            assert_eq!(field.is_open(cx), open);
            page.form.submit(window, cx);
            assert_eq!(
                page.submitted
                    .borrow()
                    .get("fruit")
                    .and_then(crate::forms::FormValue::as_text)
                    .map(AsRef::as_ref),
                Some(expected)
            );
        });
    }
}

#[gpui::test]
fn inline_finishing_the_selected_suffix_by_typing_preserves_the_whole_word(
    cx: &mut TestAppContext,
) {
    let (view, cx) = cx.add_window_view(|_, cx| Autocomplete::new(fruit(), cx));
    view.update_in(cx, |field, window, cx| field.focus(window, cx));
    cx.simulate_keystrokes("b a n a n a escape");
    view.read_with(cx, |field, cx| {
        assert_eq!(field.get_value(cx), "banana");
        assert_eq!(field.suggestions.read(cx).get_query(), "banana");
        assert!(!field.is_open(cx));
    });
}
