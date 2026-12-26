use super::*;
use std::cell::Cell;

type Label = Rc<RefCell<SharedString>>;

#[gpui::test]
fn mounted_select_reformats_value_labels_when_the_locale_changes(cx: &mut TestAppContext) {
    let locale = Rc::new(Cell::new("en-US"));
    let active_locale = locale.clone();
    let label = Label::default();
    let current = label.clone();
    let default_label = Label::default();
    let default = default_label.clone();
    let fresh_label = Label::default();
    let fresh = fresh_label.clone();
    let (cx, _, _, changes) = mount_any(cx, move |changes| {
        let changes = changes.clone();
        let custom = |target: Label| {
            SelectValue::new()
                .max_labels(1)
                .get_more_label(|count| format!("{count} más").into())
                .with_state(move |element, state| {
                    target.replace(state.label.clone());
                    element
                })
        };
        let english = default.clone();
        div()
            .child(
                Select::new()
                    .id("live-locale")
                    .multiple()
                    .default_value(["Apple", "Banana", "Orange"])
                    .locale(active_locale.get())
                    .on_value_change(move |_, _, _, _| changes.borrow_mut().push("value".into()))
                    .child(
                        SelectTrigger::new()
                            .aria_label("Live locale")
                            .child(custom(current.clone())),
                    ),
            )
            .child(
                Select::new()
                    .id("fresh-locale")
                    .multiple()
                    .locale("es")
                    .default_value(["Apple", "Banana", "Orange"])
                    .child(
                        SelectTrigger::new()
                            .aria_label("Spanish")
                            .child(custom(fresh.clone())),
                    ),
            )
            .child(
                Select::new()
                    .id("default-count")
                    .multiple()
                    .default_value(["Apple", "Banana", "Orange", "Pear"])
                    .locale(active_locale.get())
                    .child(
                        SelectTrigger::new().aria_label("Default count").child(
                            SelectValue::new()
                                .max_labels(2)
                                .with_state(move |element, state| {
                                    english.replace(state.label.clone());
                                    element
                                }),
                        ),
                    ),
            )
    });
    assert_eq!(*label.borrow(), "Apple and 2 más");
    assert_eq!(*fresh_label.borrow(), "Apple y 2 más");
    assert_eq!(*default_label.borrow(), "Apple, Banana, and 2 more");
    locale.set("es");
    cx.update(|window, cx| {
        window.refresh();
        window.simulate_next_frame(cx);
    });
    cx.run_until_parked();
    assert_eq!(*label.borrow(), *fresh_label.borrow());
    assert_eq!(*default_label.borrow(), "Apple, Banana, and 2 more");
    assert!(changes.borrow().is_empty());
}
