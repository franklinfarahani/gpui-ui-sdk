use super::*;
use crate::{agent::Control, form::FormController};
use serde_json::json;

struct Choice(u8);
impl crate::kernel::ItemKey for Choice {
    fn item_key(&self) -> SharedString {
        self.0.to_string().into()
    }
}

fn page(id: u8) -> ListData {
    Rc::from([ListItem::new(Choice(id), if id == 1 { "One" } else { "Two" }).into()])
}

fn choices(multiple: bool) -> ComboboxOptions {
    ComboboxOptions {
        multiple,
        ..Default::default()
    }
    .name(Some("choice".into()))
    .item_to_value(|value| {
        value.get::<Choice>().map_or_else(
            || value.get::<SharedString>().unwrap().clone(),
            |choice| choice.0.to_string().into(),
        )
    })
}

#[gpui::test]
fn combobox_history_submits_saved_keys_and_fills_late_items_quietly(cx: &mut TestAppContext) {
    for multiple in [false, true] {
        let reasons = Rc::new(RefCell::new(Vec::new()));
        let (view, cx) = cx.add_window_view(|_, cx| {
            let reasons = reasons.clone();
            let mut options = choices(multiple)
                .on_value_change(move |_, details| reasons.borrow_mut().push(details.reason))
                .on_query_change(|_, _| panic!("restoring labels should not propose a search"));
            if multiple {
                options.items = page(1);
            }
            FormView {
                combo: cx.new(|cx| Combobox::new(options, cx)),
                submitted: Rc::default(),
                form: FormController::new(),
            }
        });
        let combo = view.read_with(cx, |view, _| view.combo.clone());
        let saved = if multiple {
            json!(["1", "2"])
        } else {
            json!("2")
        };
        combo.update(cx, |combo, cx| {
            assert!(
                combo
                    .apply("setValue", std::slice::from_ref(&saved), cx)
                    .is_err()
            );
            combo.restore(&saved, cx).unwrap();
            assert_eq!(combo.inspect().value, saved);
            assert!(combo.get_value().values().last().unwrap().is_restored_key());
        });
        for loaded in [false, true] {
            if loaded {
                combo.update_in(cx, |combo, window, cx| combo.set_items(page(2), window, cx));
            }
            crate::testing::settle(cx);
            view.update_in(cx, |view, window, cx| {
                view.form.submit(window, cx);
                let data = view.submitted.take();
                let keys = data
                    .get_all("choice")
                    .into_iter()
                    .map(|v| v.as_text().unwrap().as_ref())
                    .collect::<Vec<_>>();
                assert_eq!(keys, if multiple { vec!["1", "2"] } else { vec!["2"] });
                let combo = view.combo.read(cx);
                assert_eq!(combo.inspect().value, saved);
                if loaded {
                    let values = combo
                        .get_value()
                        .values()
                        .iter()
                        .map(|value| value.get::<Choice>().unwrap().0)
                        .collect::<Vec<_>>();
                    assert_eq!(values, if multiple { vec![1, 2] } else { vec![2] });
                    if multiple {
                        assert_eq!(combo.get_query(), "");
                    } else {
                        assert_eq!(combo.get_query(), "Two");
                        assert_eq!(
                            combo.input_controller().editor().unwrap().read(cx).value(),
                            "Two"
                        );
                    }
                }
            });
        }
        assert_eq!(*reasons.borrow(), [ComboboxValueChangeReason::Restore]);
    }
}

#[gpui::test]
fn pending_combobox_history_yields_to_veto_owner_and_reset(cx: &mut TestAppContext) {
    for multiple in [false, true] {
        for write in ["veto", "same", "different", "reset"] {
            let (view, cx) = cx.add_window_view(|_, cx| FormView {
                combo: cx.new(|cx| {
                    Combobox::new(
                        choices(multiple).on_value_change(move |_, details| {
                            if write == "veto"
                                && details.reason == ComboboxValueChangeReason::Restore
                            {
                                details.cancel();
                            }
                        }),
                        cx,
                    )
                }),
                submitted: Rc::default(),
                form: FormController::new(),
            });
            let combo = view.read_with(cx, |view, _| view.combo.clone());
            combo.update(cx, |combo, cx| {
                let saved = if multiple { json!(["2"]) } else { json!("2") };
                assert_eq!(combo.restore(&saved, cx).is_err(), write == "veto");
                if matches!(write, "same" | "different") {
                    let next = if write == "same" {
                        Value::from("2")
                    } else {
                        Value::from(Choice(1))
                    };
                    let next = if multiple {
                        ComboboxSelection::Multiple(vec![next])
                    } else {
                        single(next)
                    };
                    combo.set_value(next, Default::default(), cx);
                }
            });
            if write == "reset" {
                view.update_in(cx, |view, window, cx| view.form.reset(window, cx));
            }
            combo.update_in(cx, |combo, window, cx| {
                combo.set_items(page(2), window, cx);
                let selected = combo.get_value().values();
                match write {
                    "same" => {
                        assert_eq!(selected, &[Value::from("2")]);
                    }
                    "different" => assert_eq!(selected[0].get::<Choice>().unwrap().0, 1),
                    _ => assert!(selected.is_empty()),
                }
            });
        }
    }
}

#[gpui::test]
fn combobox_restore_preserves_owner_input_and_rejects_invalid_keys(cx: &mut TestAppContext) {
    for multiple in [false, true] {
        let (view, cx) = cx.add_window_view(|_, cx| {
            let items = Rc::from([ListItem::new(Choice(2), "Two").disabled(true).into()]);
            Combobox::new(choices(multiple).items(items), cx)
        });
        view.update_in(cx, |combo, window, cx| {
            let saved = |id: &str| if multiple { json!([id]) } else { json!(id) };
            assert!(combo.restore(&saved("2"), cx).is_err());
            assert!(combo.restore(&json!(["1", "1"]), cx).is_err());
            assert!(combo.restore(&json!({"id":"1"}), cx).is_err());
            assert!(combo.get_value().values().is_empty());
            combo.set_disabled(true, cx);
            assert!(combo.restore(&saved("1"), cx).is_err());
            combo.set_disabled(false, cx);
            combo.restore(&saved("1"), cx).unwrap();
            let owned = if multiple {
                ComboboxSelection::Multiple(vec![Choice(3).into()])
            } else {
                single(Choice(3))
            };
            combo.sync(
                Some(owned.clone()),
                Some("owner text".into()),
                None,
                window,
                cx,
            );
            combo.set_items(page(1), window, cx);
            assert_eq!(combo.get_value(), &owned);
            assert_eq!(combo.get_query(), "owner text");
        });
    }
}

#[gpui::test]
fn restoring_an_empty_combobox_clears_its_displayed_label(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|_, cx| {
        let mut options = choices(false).items(page(1));
        options.default_value = Some(single(Choice(1)));
        Combobox::new(options, cx)
    });
    view.update(cx, |combo, cx| {
        assert_eq!(combo.get_query(), "One");
        combo.restore(&json!(null), cx).unwrap();
        assert!(combo.get_value().values().is_empty());
        assert_eq!(combo.get_query(), "");
    });
}
