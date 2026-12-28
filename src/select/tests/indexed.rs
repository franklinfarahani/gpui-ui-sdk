use super::*;
use crate::kernel::{BaseSlotProps, subscribe};

pub(super) const PRODUCE: [(&str, &str, bool); 3] = [
    ("apple", "Apple", false),
    ("banana", "Banana", false),
    ("grape", "Grape", true),
];

fn assert_options(page: &mut Mounted<'_>, expected: &[&str]) {
    let tree = page.tree();
    let mut labels = Vec::new();
    for node in nodes(&tree, "ListBoxOption") {
        let aria = &node["aria"];
        labels.push(aria["label"].as_str().expect("option is named"));
        assert_eq!(aria["size_of_set"].as_u64(), Some(expected.len() as u64));
    }
    labels.sort_unstable();
    assert_eq!(labels, expected);
}

#[gpui::test]
fn indexed_select_items_hear_highlight_and_filtered_set_size_changes(cx: &mut TestAppContext) {
    let mut page = mount(cx, |select| {
        select
            .items(
                PRODUCE.map(|(key, label, disabled)| ListItem::new(key, label).disabled(disabled)),
            )
            .child(trigger())
            .child(
                SelectContent::new()
                    .child(SelectInput::new("Search"))
                    .children(PRODUCE.into_iter().enumerate().map(
                        |(index, (key, label, disabled))| {
                            item(key, label)
                                .label(label)
                                .index(index)
                                .disabled(disabled)
                        },
                    )),
            )
    });
    page.focus_trigger();
    page.press("down");
    assert_options(&mut page, &["Apple", "Banana", "Grape"]);
    let instance = page.select.0.instance().unwrap();
    // The pinned fixture starts search without a highlighted option. Native
    // opening predicts a highlight, so clear it before observing query changes.
    instance
        .context
        .store()
        .update(vec![SelectKey::Highlighted], false, |state| {
            state.highlighted = None;
        });
    assert_eq!(page.highlighted(), None);

    let (heard, _listeners) = listen(&mut page);

    for (query, expected, shown, highlighted) in [
        (
            "a",
            &["apple"][..],
            &["Apple", "Banana", "Grape"][..],
            "apple",
        ),
        (
            "an",
            &["apple", "banana", "grape"][..],
            &["Banana"][..],
            "banana",
        ),
        (
            "p",
            &["apple", "banana", "grape"][..],
            &["Apple", "Grape"][..],
            "apple",
        ),
        (
            "",
            &["apple", "banana", "grape"][..],
            &["Apple", "Banana", "Grape"][..],
            "apple",
        ),
    ] {
        page.cx.update(|window, cx| {
            assert!(page.select.set_query(query, Default::default(), window, cx));
        });
        page.cx.run_until_parked();
        assert_options(&mut page, shown);
        assert_eq!(
            page.highlighted().as_deref(),
            Some(highlighted),
            "{query:?}"
        );
        let mut affected = heard.take();
        affected.sort_unstable();
        // As in the pin, count distinct parts that heard the change.
        affected.dedup();
        assert_eq!(affected, expected, "{query:?}");
    }
}

type Heard = Rc<RefCell<Vec<&'static str>>>;
fn listen(page: &mut Mounted<'_>) -> (Heard, Vec<crate::kernel::Subscription>) {
    let instance = page.select.0.instance().unwrap();
    let heard = Rc::new(RefCell::new(Vec::new()));
    let listeners = page.cx.update(|_, cx| {
        PRODUCE
            .into_iter()
            .enumerate()
            .map(|(index, (key, label, disabled))| {
                let part = instance
                    .part::<SelectItemProps, SelectItemState>(
                        "item",
                        BaseSlotProps {
                            id: Some(key.into()),
                        },
                        Rc::new(SelectItemProps {
                            value: key.into(),
                            label: Some(label.into()),
                            disabled,
                            index: Some(index),
                            agent_confirm: None,
                            projected: false,
                        }),
                        cx,
                    )
                    .unwrap();
                let heard = heard.clone();
                subscribe(&part, move |_| heard.borrow_mut().push(key))
            })
            .collect::<Vec<_>>()
    });

    (heard, listeners)
}

#[gpui::test]
fn filtered_out_indexed_items_still_hear_custom_selection(cx: &mut TestAppContext) {
    let mut page = mount(cx, |select| {
        select
            .items([
                ListEntry::Group {
                    label: "Produce".into(),
                    items: PRODUCE
                        .map(|(key, label, disabled)| ListItem::new(key, label).disabled(disabled))
                        .to_vec(),
                },
                ListEntry::Separator,
            ])
            .is_item_equal_to_value(|item, value| item.eq_ignore_ascii_case(value))
            .child(trigger())
            .child(
                SelectContent::new()
                    .child(SelectInput::new("Search"))
                    .child(SelectList::new()),
            )
    });
    page.focus_trigger();
    page.press("down");
    page.press("a n");
    assert!(page.shows("select-item-banana"));
    assert!(!page.shows("select-item-apple"));
    let (heard, _listeners) = listen(&mut page);
    page.cx.update(|window, cx| {
        assert!(
            page.select
                .set_value(Some("APPLE".into()), Default::default(), window, cx)
        );
    });
    crate::testing::settle(page.cx);
    assert_eq!(&*heard.borrow(), &["apple"]);
}

#[gpui::test]
fn indexed_select_filters_on_source_keywords_and_not_rewritten_labels(cx: &mut TestAppContext) {
    let mut page = mount(cx, |select| {
        let mut apple = ListItem::new("apple", "Apple");
        apple.keywords.push("orchard".into());
        select
            .items([apple, ListItem::new("banana", "Banana")])
            .child(trigger())
            .child(
                SelectContent::new()
                    .child(SelectInput::new("Search"))
                    .child(item("apple", "Gala").label("Gala").index(0))
                    .child(item("banana", "Orchard").label("Orchard").index(1)),
            )
    });
    page.focus_trigger();
    page.press("down");
    assert_options(&mut page, &["Gala", "Orchard"]);
    page.press("o r c");
    assert_options(&mut page, &["Gala"]);
    assert_eq!(page.highlighted().as_deref(), Some("apple"));
}
