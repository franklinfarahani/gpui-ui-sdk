use super::*;
use crate::lists::ListData;
use std::cell::Cell;

use super::indexed::PRODUCE;

fn accessible_options(page: &mut Mounted<'_>) -> Vec<(u64, String, bool)> {
    let tree = page.tree();
    let mut options: Vec<_> = tree["nodes"]
        .as_object()
        .unwrap()
        .values()
        .filter(|node| node["aria"]["role"] == "ListBoxOption")
        .map(|node| {
            let attrs = &node["aria"];
            assert_eq!(attrs["size_of_set"], 3);
            (
                attrs["position_in_set"].as_u64().unwrap(),
                attrs["label"].as_str().unwrap().to_owned(),
                attrs["selected"].as_bool().unwrap(),
            )
        })
        .collect();
    options.sort_by_key(|option| option.0);
    options
}

#[gpui::test]
fn data_select_projects_selection_without_relisting_scrolled_rows(cx: &mut TestAppContext) {
    let produce: ListData = Rc::from(
        PRODUCE
            .map(|(value, label, disabled)| ListItem::new(value, label).disabled(disabled).into()),
    );
    let first = Rc::new(Cell::new(0));
    let mut page = mount(cx, move |select| {
        let offset = first.clone();
        let first = first.get();
        select
            .set(|options| options.items = Some(produce.clone()))
            .child(trigger())
            .child(
                SelectContent::new().child(
                    div()
                        .id("listing-viewport")
                        .debug_selector(|| "listing-viewport".into())
                        .on_scroll(move |_, window, _| {
                            offset.set(1);
                            window.refresh();
                        })
                        .children((first..first + 2).map(|index| {
                            let (value, label, disabled) = PRODUCE[index];
                            SelectItem::new(value)
                                .index(index)
                                .disabled(disabled)
                                .h(px(24.))
                                .child(label)
                        })),
                ),
            )
    });

    page.focus_trigger();
    page.press("down");
    crate::testing::settle(page.cx);
    assert!(page.select.is_open());
    assert!(page.shows("select-item-apple"));
    assert!(page.shows("select-item-banana"));
    assert!(!page.shows("select-item-grape"));
    assert_eq!(
        accessible_options(&mut page),
        [
            (1, "Apple".to_owned(), false),
            (2, "Banana".to_owned(), false)
        ],
    );
    let runs = |page: &Mounted<'_>| page.select.0.instance().unwrap().api().listing_runs.get();
    let baseline = runs(&page);

    let position = page.at("listing-viewport");
    page.cx.simulate_event(gpui::ScrollEvent {
        position,
        delta: gpui::ScrollDelta::Pixels(point(px(0.), -px(24.))),
        ..Default::default()
    });
    crate::testing::settle(page.cx);
    assert!(!page.shows("select-item-apple"));
    assert!(page.shows("select-item-banana"));
    assert!(page.shows("select-item-grape"));
    assert_eq!(
        accessible_options(&mut page),
        [
            (2, "Banana".to_owned(), false),
            (3, "Grape".to_owned(), false)
        ],
    );
    assert_eq!(runs(&page), baseline);

    page.cx.update(|window, _| window.refresh());
    crate::testing::settle(page.cx);
    assert_eq!(runs(&page), baseline);

    let controller = page.select.clone();
    page.cx.update(|window, cx| {
        assert!(controller.set_value(Some("banana".into()), Default::default(), window, cx));
    });
    crate::testing::settle(page.cx);
    assert!(page.select.is_open());
    assert_eq!(page.value().as_deref(), Some("banana"));
    assert_eq!(
        accessible_options(&mut page),
        [
            (2, "Banana".to_owned(), true),
            (3, "Grape".to_owned(), false)
        ],
    );
    assert_eq!(runs(&page), baseline + 1);
}
