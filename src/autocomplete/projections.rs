use super::*;
use crate::lists::ListItem;
use gpui::{ParentElement, Styled, TestAppContext, VisualTestContext, div, px};
use std::cell::{Cell, RefCell};

#[gpui::test]
fn mounted_autocomplete_projects_highlight_filter_and_late_suggestions(app: &mut TestAppContext) {
    let items = |include_mango| {
        let mut items = vec![
            ListItem::new("apple", "Apple").into(),
            ListItem::new("banana", "Banana").into(),
            ListItem::new("grape", "Grape").disabled(true).into(),
        ];
        if include_mango {
            items.push(ListItem::new("mango", "Mango").into());
        }
        items.into()
    };
    let rendered = Rc::new(RefCell::new(Vec::new()));
    let (view, cx) = app.add_window_view(|_, cx| {
        let mut autocomplete = Autocomplete::new(
            AutocompleteOptions {
                items: items(false),
                ..Default::default()
            },
            cx,
        );
        let rows = rendered.clone();
        autocomplete.set_parts(
            ComboboxParts {
                item: Rc::new(move |row| {
                    rows.borrow_mut()
                        .push((row.label.clone(), row.highlighted, row.disabled));
                    div().h(px(24.)).child(row.label)
                }),
                ..Default::default()
            },
            cx,
        );
        autocomplete
    });
    cx.update(|window, _| window.activate_window());
    crate::testing::settle(cx);
    let api = view.read_with(cx, |field, _| field.api());
    let observed_open = Rc::new(Cell::new(None));
    let _owner = cx.update(|_, cx| {
        let observed_open = observed_open.clone();
        cx.observe(&view, move |field, cx| {
            observed_open.set(Some(field.read(cx).is_open(cx)))
        })
    });
    let notified = Rc::new(Cell::new(false));
    let _watch = cx.update(|_, cx| {
        let notified = notified.clone();
        cx.observe(&view.read(cx).suggestions.clone(), move |_, _| {
            notified.set(true)
        })
    });
    let assert_display =
        |cx: &mut VisualTestContext, query, highlighted, items: &[(&str, bool, bool)]| {
            if !items.is_empty() {
                assert!(
                    notified.replace(false),
                    "missing suggestions notification for {query:?} {items:?}"
                );
            }
            rendered.borrow_mut().clear();
            cx.update(|window, cx| window.draw(cx).clear(cx));
            let rows = rendered.borrow();
            let rows: Vec<_> = rows
                .iter()
                .map(|(label, highlighted, disabled)| (label.as_ref(), *highlighted, *disabled))
                .collect();
            assert_eq!(rows, items, "rendered suggestions for {query:?}");
            view.read_with(cx, |field, cx| {
                let editor = field
                    .suggestions
                    .read(cx)
                    .input_controller()
                    .editor()
                    .unwrap();
                assert_eq!(editor.read(cx).value(), query);
                assert_eq!(api.get_highlighted(cx).as_deref(), highlighted);
            });
        };
    let highlight = |cx: &mut VisualTestContext, value: Option<&'static str>| {
        cx.update(|window, cx| api.highlight(value.map(SharedString::from), window, cx))
    };
    let set_query = |cx: &mut VisualTestContext, value| {
        cx.update(|window, cx| {
            assert!(api.set_value(value, Default::default(), window, cx));
        });
    };

    const APPLE: (&str, bool, bool) = ("Apple", false, false);
    const BANANA: (&str, bool, bool) = ("Banana", false, false);
    const GRAPE: (&str, bool, bool) = ("Grape", false, true);
    const MANGO: (&str, bool, bool) = ("Mango", false, false);
    const APPLE_HIGHLIGHTED: (&str, bool, bool) = ("Apple", true, false);

    assert_display(cx, "", None, &[]);
    view.update_in(cx, |field, window, cx| {
        field.focus(window, cx);
        assert!(api.set_open(true, Default::default(), window, cx));
    });
    assert_eq!(observed_open.take(), Some(true));
    assert_display(cx, "", None, &[APPLE, BANANA, GRAPE]);
    assert!(highlight(cx, Some("apple")));
    assert_display(cx, "", Some("apple"), &[APPLE_HIGHLIGHTED, BANANA, GRAPE]);
    assert!(highlight(cx, Some("banana")));
    // The upstream public controller rejects keys that cannot be highlighted.
    assert!(!highlight(cx, Some("grape")));
    assert!(!highlight(cx, Some("gone")));
    assert_display(
        cx,
        "",
        Some("banana"),
        &[APPLE, ("Banana", true, false), GRAPE],
    );
    assert!(highlight(cx, None));
    assert_display(cx, "", None, &[APPLE, BANANA, GRAPE]);
    assert!(highlight(cx, Some("apple")));
    set_query(cx, "a");
    assert_display(cx, "a", Some("apple"), &[APPLE_HIGHLIGHTED, BANANA, GRAPE]);
    set_query(cx, "an");
    assert_display(cx, "an", None, &[BANANA]);
    set_query(cx, "p");
    assert_display(cx, "p", None, &[APPLE, GRAPE]);
    set_query(cx, "");
    assert_display(cx, "", None, &[APPLE, BANANA, GRAPE]);

    view.update_in(cx, |field, window, cx| {
        field.set_options(
            AutocompleteOptions {
                items: items(true),
                ..Default::default()
            },
            window,
            cx,
        );
        assert!(api.set_value("e", Default::default(), window, cx));
    });
    assert_display(cx, "e", None, &[APPLE, GRAPE]);
    set_query(cx, "an");
    assert_display(cx, "an", None, &[BANANA, MANGO]);
    cx.update(|window, cx| {
        assert!(api.set_open(false, Default::default(), window, cx));
    });
    crate::testing::settle(cx);
    assert_eq!(observed_open.take(), Some(false));
    assert_display(cx, "an", None, &[]);
}

#[gpui::test]
fn controlled_proposals_reach_the_owner_once_without_committing_or_echoing_vetoes(
    app: &mut TestAppContext,
) {
    let (field, cx) = app.add_window_view(|_, cx| {
        Autocomplete::new(
            AutocompleteOptions {
                value: Some("initial".into()),
                ..Default::default()
            }
            .on_value_change(|value, details| {
                if value == "reject" {
                    details.cancel();
                }
            }),
            cx,
        )
    });
    crate::testing::settle(cx);
    let values = Rc::new(RefCell::new(Vec::new()));
    let _watch = cx.update(|_, cx| {
        let values = values.clone();
        cx.observe(&field, move |field, cx| {
            values.borrow_mut().push(field.read(cx).get_value(cx));
        })
    });
    for (text, proposed) in [("reject", false), ("next", true), ("initial", false)] {
        field.update_in(cx, |field, window, cx| {
            assert_eq!(
                field.set_value(text, Default::default(), window, cx),
                proposed
            );
        });
        crate::testing::settle(cx);
        let observed = values.take();
        if proposed {
            assert_eq!(observed, ["initial"]);
        } else {
            assert!(observed.is_empty(), "{text}: {observed:?}");
        }
    }
    field.update_in(cx, |field, window, cx| {
        field.sync(Some("next".into()), None, window, cx);
    });
    crate::testing::settle(cx);
    assert_eq!(values.take(), ["next"]);
}
