use super::*;
use crate::kernel::{
    BaseSlotProps, Part, PrimitiveInstance, Subscription, part_attrs, part_state, present,
    subscribe,
};
use std::cell::Cell;

// As in selects.ts, check both directions. Only count each listener once in
// a step, and fail if a part's projection changed without a delivery.
struct Watch {
    name: &'static str,
    heard: Rc<Cell<bool>>,
    changed: Box<dyn FnMut() -> bool>,
    _lease: Subscription,
}

fn watch<P: 'static, S: PartialEq + 'static>(
    name: &'static str,
    part: Part<SelectApi, P, S>,
) -> Watch {
    let heard = Rc::new(Cell::new(false));
    let flag = heard.clone();
    let lease = subscribe(&part, move |_| flag.set(true));
    // part_attrs includes the slot's live attributes.
    let read = move || (part_state(&part), part_attrs(&part), present(&part));
    let mut before = read();
    Watch {
        name,
        heard,
        changed: Box::new(move || {
            let after = read();
            let changed = after != before;
            before = after;
            changed
        }),
        _lease: lease,
    }
}

type Instance = Rc<PrimitiveInstance<SelectApi>>;

fn options(instance: &Instance, data: bool, cx: &mut App) -> Vec<Watch> {
    let mut items = vec![("apple", "Apple"), ("banana", "Banana")];
    if data {
        items.push(("cherry", "Cherry"));
    } else {
        items.extend([("grape", "Grape"), ("mango", "Mango")]);
    }
    items
        .into_iter()
        .map(|(key, label)| {
            let part = instance
                .part::<SelectItemProps, SelectItemState>(
                    "item",
                    BaseSlotProps {
                        id: Some(key.into()),
                    },
                    Rc::new(SelectItemProps {
                        value: key.into(),
                        label: Some(label.into()),
                        disabled: matches!(key, "cherry" | "grape"),
                        index: None,
                        agent_confirm: None,
                        projected: false,
                    }),
                    cx,
                )
                .unwrap();
            watch(key, part)
        })
        .collect()
}

fn step(parts: &mut [Watch], name: &str) -> Vec<&'static str> {
    let mut heard = Vec::new();
    for part in parts {
        let delivered = part.heard.take();
        assert!(
            !(part.changed)() || delivered,
            "{name} missed {}",
            part.name
        );
        if delivered {
            heard.push(part.name);
        }
    }
    heard
}

// The pin drives logical highlight directly, without moving keyboard focus.
// A keyboard step cannot reach a disabled item or an unknown key.
fn highlight(instance: &Instance, key: Option<&'static str>) {
    instance
        .context
        .store()
        .update(vec![SelectKey::Highlighted], false, |state| {
            state.highlighted = key.map(Into::into);
        });
}

fn highlight_steps(instance: &Instance, parts: &mut [Watch], expected: &[&str]) {
    highlight(instance, None);
    step(parts, "reset");
    for key in [
        Some("apple"),
        Some("banana"),
        Some("cherry"),
        Some("gone"),
        None,
        Some("apple"),
    ] {
        highlight(instance, key);
        let heard = step(parts, key.unwrap_or("none"));
        if key == Some("banana") {
            assert_eq!(heard, expected);
        }
    }
}

#[gpui::test]
fn data_select_notifies_trigger_and_changed_parts_through_close(cx: &mut TestAppContext) {
    let mut page = mount(cx, |select| {
        select
            .items([
                ListItem::new("apple", "Apple"),
                ListItem::new("banana", "Banana"),
                ListItem::new("cherry", "Cherry").disabled(true),
            ])
            .child(trigger())
            .child(
                SelectContent::new()
                    .keep_mounted(true)
                    .child(item("apple", "Apple"))
                    .child(item("banana", "Banana"))
                    .child(item("cherry", "Cherry").disabled(true)),
            )
    });
    page.focus_trigger();
    let instance = page.select.0.instance().unwrap();
    let mut parts = page.cx.update(|_, cx| {
        let mut parts = options(&instance, true, cx);
        let trigger = instance
            .part::<SelectTriggerProps, SelectTriggerState>(
                "trigger",
                BaseSlotProps::default(),
                Rc::default(),
                cx,
            )
            .unwrap();
        parts.push(watch("trigger", trigger));
        parts
    });
    page.press("down");
    assert!(page.select.is_open());
    step(&mut parts, "open");
    highlight_steps(&instance, &mut parts, &["apple", "banana", "trigger"]);
    page.cx.update(|window, cx| {
        assert!(
            page.select
                .set_value(Some("banana".into()), Default::default(), window, cx)
        );
    });
    crate::testing::settle(page.cx);
    assert_eq!(step(&mut parts, "choose"), ["banana", "trigger"]);
    page.press("escape");
    assert!(!page.select.is_open());
    step(&mut parts, "close");
}

fn produce(content: SelectContent) -> SelectContent {
    content
        .child(item("apple", "Apple"))
        .child(item("banana", "Banana"))
        .child(item("grape", "Grape").disabled(true))
}

fn mount_produce(
    cx: &mut VisualTestContext,
    instance: &Instance,
    mounted: &Cell<bool>,
    parts: &mut [Watch],
) {
    assert!(instance.listing.rows().is_empty());
    mounted.set(true);
    cx.update(|window, _| window.refresh());
    crate::testing::settle(cx);
    assert_eq!(instance.listing.rows().len(), 3);
    step(parts, "mount options");
}

#[gpui::test]
fn composed_select_notifies_options_through_search_mount_and_close(cx: &mut TestAppContext) {
    let mounted = Rc::new(Cell::new(false));
    let search = Rc::new(Cell::new(false));
    let mango = Rc::new(Cell::new(false));
    let mut page = mount(cx, {
        let mounted = mounted.clone();
        let search = search.clone();
        let mango = mango.clone();
        move |select| {
            select.child(trigger()).child(
                SelectContent::new()
                    .keep_mounted(true)
                    .when(search.get(), |content| {
                        content.child(SelectInput::new("Search"))
                    })
                    .when(mounted.get(), produce)
                    .when(mango.get(), |content| content.child(item("mango", "Mango"))),
            )
        }
    });
    page.focus_trigger();
    let instance = page.select.0.instance().unwrap();
    let mut parts = page.cx.update(|_, cx| options(&instance, false, cx));
    mount_produce(page.cx, &instance, &mounted, &mut parts);
    // GPUI predicts the first highlight during open. Hold it constant here
    // so the open-key delivery can be measured independently.
    highlight(&instance, Some("apple"));
    step(&mut parts, "initial highlight");
    page.press("down");
    assert!(page.select.is_open());
    assert_eq!(step(&mut parts, "open"), Vec::<&str>::new());
    search.set(true);
    page.cx.update(|window, _| window.refresh());
    crate::testing::settle(page.cx);
    assert!(instance.is_searchable());
    assert_eq!(step(&mut parts, "search binds"), ["apple"]);
    highlight_steps(&instance, &mut parts, &["apple", "banana"]);
    for (query, expected) in [
        ("a", &[][..]),
        ("an", &["apple", "banana", "grape"][..]),
        ("p", &["apple", "banana", "grape", "mango"][..]),
        ("", &["banana", "mango"][..]),
    ] {
        page.cx.update(|window, cx| {
            assert!(page.select.set_query(query, Default::default(), window, cx))
        });
        crate::testing::settle(page.cx);
        assert_eq!(step(&mut parts, query), expected, "{query}");
    }
    for (value, expected) in [
        ("banana", &["banana"][..]),
        ("apple", &["apple", "banana"][..]),
    ] {
        page.cx.update(|window, cx| {
            assert!(
                page.select
                    .set_value(Some(value.into()), Default::default(), window, cx)
            )
        });
        crate::testing::settle(page.cx);
        assert_eq!(step(&mut parts, value), expected);
    }
    mango.set(true);
    page.cx
        .update(|window, cx| assert!(page.select.set_query("e", Default::default(), window, cx)));
    crate::testing::settle(page.cx);
    assert!(!page.shows("select-item-mango"));
    assert!(instance.context.parts().get("item", "mango").is_some());
    step(&mut parts, "mount Mango while typing");
    page.cx
        .update(|window, cx| assert!(page.select.set_open(false, Default::default(), window, cx)));
    crate::testing::settle(page.cx);
    step(&mut parts, "close");
}

#[gpui::test]
fn multiple_select_notifies_options_through_toggle_and_clear(cx: &mut TestAppContext) {
    let controller = SelectController::<SharedString, Multiple>::new();
    let root = controller.clone();
    let mounted = Rc::new(Cell::new(false));
    let visible = mounted.clone();
    let (cx, ..) = mount_any(cx, move |_| {
        Select::new()
            .multiple()
            .controller(&root)
            .child(trigger())
            .child(
                SelectContent::new()
                    .keep_mounted(true)
                    .when(visible.get(), produce),
            )
    });
    let instance = controller.0.instance().unwrap();
    let mut parts = cx.update(|_, cx| options(&instance, false, cx));
    mount_produce(cx, &instance, &mounted, &mut parts);
    cx.update(|window, cx| controller.focus(window, cx));
    cx.simulate_keystrokes("down");
    crate::testing::settle(cx);
    step(&mut parts, "open");
    for (key, expected) in [
        ("enter", &["apple"][..]),
        ("down", &["apple", "banana"][..]),
        ("enter", &["banana"][..]),
        ("up", &["apple", "banana"][..]),
        ("enter", &["apple"][..]),
    ] {
        cx.simulate_keystrokes(key);
        crate::testing::settle(cx);
        assert_eq!(step(&mut parts, key), expected);
    }
    assert_eq!(controller.get_value(), ["banana"]);
    cx.update(|window, cx| assert!(controller.clear(Default::default(), window, cx)));
    crate::testing::settle(cx);
    assert_eq!(step(&mut parts, "clear"), ["banana"]);
    assert!(controller.get_value().is_empty());
}
