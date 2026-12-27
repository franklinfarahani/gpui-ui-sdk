use super::*;
use crate::testing::{Mounted, mount};

fn options(label: &'static str) -> ListData {
    Rc::from([
        ListEntry::Group {
            label: label.into(),
            items: vec![ListItem::new("a", "Apple"), ListItem::new("b", "Banana")],
        },
        ListEntry::Separator,
        ListEntry::Group {
            label: "".into(),
            items: vec![ListItem::new("c", "Chives")],
        },
        ListItem::new("d", "Dates").into(),
    ])
}

fn open(items: ListData, cx: &mut TestAppContext) -> Mounted<Combobox> {
    let mut view = mount(cx, |_, cx| {
        let mut combo = Combobox::new(ComboboxOptions::default().items(items), cx);
        combo.set_parts(
            ComboboxParts {
                content: Rc::new(|| div().h(px(100.))),
                item: Rc::new(|state| {
                    let label = state.label;
                    div()
                        .h(px(25.))
                        .debug_selector({
                            let label = label.clone();
                            move || label.to_string()
                        })
                        .child(label)
                }),
                ..Default::default()
            },
            cx,
        );
        combo
    });
    view.root()
        .clone()
        .update_in(view.context(), |combo, window, cx| {
            combo.focus(window, cx);
            combo.set_open(true, Default::default(), window, cx);
        });
    view.settle();
    view
}

fn check_groups(view: &mut Mounted<Combobox>, expected: &[(Option<&str>, &[&str])]) {
    let tree = view.accessibility_tree().unwrap();
    let nodes = tree["nodes"].as_object().unwrap();
    let mut found = Vec::new();
    for node in nodes
        .values()
        .filter(|node| node["aria"]["role"] == "Group")
    {
        let label = node["aria"]["label"].as_str();
        let mut options = Vec::new();
        let mut headings = Vec::new();
        for id in node["children"].as_array().unwrap() {
            let child = &nodes[id.as_str().unwrap()]["aria"];
            match child["role"].as_str() {
                Some("ListBoxOption") => options.push(child["label"].as_str().unwrap()),
                Some("Heading") => headings.push(child["label"].as_str().unwrap()),
                _ => {}
            }
        }
        if !options.is_empty() {
            assert_eq!(headings, label.into_iter().collect::<Vec<_>>());
            found.push((label, options));
        }
    }
    found.sort_by_key(|(_, options)| options[0]);
    assert_eq!(
        found,
        expected
            .iter()
            .map(|(name, items)| (*name, items.to_vec()))
            .collect::<Vec<_>>()
    );
}

#[gpui::test]
fn open_combobox_groups_follow_replaced_removed_and_filtered_headings(cx: &mut TestAppContext) {
    let mut view = open(options(""), cx);
    let root = view.root().clone();
    check_groups(
        &mut view,
        &[(None, &["Apple", "Banana"]), (None, &["Chives"])],
    );
    for label in ["Fruit", "Fresh fruit", ""] {
        root.update_in(view.context(), |combo, window, cx| {
            combo.set_items(options(label), window, cx)
        });
        let name = (!label.is_empty()).then_some(label);
        check_groups(
            &mut view,
            &[(name, &["Apple", "Banana"]), (None, &["Chives"])],
        );
    }
    root.update_in(view.context(), |combo, window, cx| {
        combo.set_items(options("Fruit"), window, cx);
        combo.set_query("ban", Default::default(), window, cx);
    });
    check_groups(&mut view, &[(Some("Fruit"), &["Banana"])]);
    view.keys("down enter");
    assert_eq!(
        view.read(|combo, _, _| combo.get_value().clone()),
        single("b")
    );
}

#[gpui::test]
fn keyboard_navigation_reveals_options_inside_a_tall_combobox_group(cx: &mut TestAppContext) {
    let mut view = open(
        Rc::from([ListEntry::Group {
            label: "Numbers".into(),
            items: (0..12)
                .map(|i| ListItem::new(i.to_string(), format!("Row {i}")))
                .collect(),
        }]),
        cx,
    );
    for (key, label) in [("up", "Row 11"), ("down", "Row 0")] {
        view.keys(key);
        view.settle();
        let bounds = view.read(|combo, _, _| combo.scroll.bounds());
        let item = view.context().debug_bounds(label).unwrap();
        assert!(
            item.top() >= bounds.top() && item.bottom() <= bounds.bottom(),
            "{item:?} outside {bounds:?}"
        );
    }

    // A hover over a partially clipped row must not shift the content under the pointer.
    let scroll = view.read(|combo, _, _| combo.scroll.clone());
    let second = view.context().debug_bounds("Row 1").unwrap();
    let offset = scroll.offset().y + scroll.bounds().top() - second.top() - px(6.);
    scroll.set_offset(gpui::point(px(0.), offset));
    view.settle();
    let second = view.context().debug_bounds("Row 1").unwrap();
    assert!(second.top() < scroll.bounds().top() && scroll.bounds().contains(&second.center()));
    view.context()
        .simulate_mouse_move(second.center(), None, gpui::Modifiers::default());
    view.settle();
    assert_eq!(
        view.read(|combo, _, cx| combo.get_highlighted(cx)),
        Some("1".into())
    );
    assert_eq!(scroll.offset().y, offset);
}
