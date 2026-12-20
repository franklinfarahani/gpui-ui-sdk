use super::*;

type Values = Store<Keys, ()>;
type Model = SelectionModel<()>;

fn keys(names: &[&str]) -> Keys {
    names.iter().map(|s| s.to_string()).collect()
}

fn write(store: &Values, value: Keys) {
    store.update(vec![()], false, |old| *old = value);
}

fn setup(
    multiple: bool,
    set: impl Fn(&Values, Keys) -> bool + 'static,
) -> (Values, Model, Subscription) {
    let store = Values::new(vec![], []);
    let target = store.clone();
    let (model, guard) = selection(
        &store,
        SelectionOptions {
            key: |s: &Keys| s,
            set: Rc::new(move |v, _| set(&target, v)),
            order: Rc::new(|| keys(&["a", "b", "c", "d", "e", "f"])),
            multiple: Some(Rc::new(move || multiple)),
            selectable: Some(Rc::new(|k| k != "d")),
        },
    );
    (store, model, guard)
}

fn accept(store: &Values, v: Keys) -> bool {
    write(store, v);
    true
}

#[test]
fn selection_chooses_toggles_and_preserves_disabled_keys() {
    let (store, m, _guard) = setup(true, accept);
    m.choose("b", Default::default());
    assert!(m.is_selected("b"));
    m.toggle("c", Default::default());
    assert_eq!(store.get(), ["b", "c"]);
    m.toggle("b", Default::default());
    assert_eq!(store.get(), ["c"]);
    m.toggle_all(Default::default());
    assert_eq!(store.get(), ["c", "a", "b", "e", "f"]);
    m.toggle_all(Default::default());
    assert!(store.get().is_empty());
    write(&store, keys(&["d"]));
    m.toggle_all(Default::default());
    m.toggle_all(Default::default());
    assert_eq!(store.get(), ["d"]);
    assert_eq!(all_toggled(&["d"], &[]), ["d"]);
}

#[test]
fn key_ranges_include_both_ends_and_ignore_missing_endpoints() {
    let order = ["a", "b", "c", "d"];
    let between = |a, b| range_selection(&order, &a, &b, &[], |_| true);
    assert_eq!(between("b", "d"), ["b", "c", "d"]);
    assert_eq!(between("d", "b"), ["b", "c", "d"]);
    assert_eq!(between("c", "c"), ["c"]);
    assert!(between("x", "a").is_empty());
    assert!(between("a", "x").is_empty());
    assert_eq!(
        range_selection(&order, &"a", &"c", &[], |&k| k != "a"),
        ["b", "c"]
    );
}

#[test]
fn selection_range_can_shrink_or_replace_the_base() {
    let (store, m, _guard) = setup(true, accept);
    m.choose("a", Default::default());
    m.toggle("c", Default::default());
    m.extend("e", None, None, Default::default());
    assert_eq!(store.get(), ["a", "c", "e"]);
    m.extend("a", None, None, Default::default());
    assert_eq!(store.get(), ["a", "c", "b"]);
    m.extend("e", None, Some(false), Default::default());
    assert_eq!(store.get(), ["c", "e"]);
    m.set_anchor(Some("e"));
    m.extend("f", None, None, Default::default());
    assert_eq!(store.get(), ["c", "e", "f"]);
    m.set_anchor(None);
    assert_eq!(m.anchor(), None);
}

#[test]
fn controlled_selection_recognizes_reordered_requests() {
    let proposed = Rc::new(RefCell::new(vec![]));
    let pending = proposed.clone();
    let (store, m, _guard) = setup(true, move |_, v| {
        pending.replace(v);
        true
    });
    m.toggle("a", Default::default());
    write(&store, proposed.take());
    m.toggle("b", Default::default());
    write(&store, proposed.take().into_iter().rev().collect());
    assert_eq!(store.get(), ["b", "a"]);
    assert_eq!(m.anchor().as_deref(), Some("b"));
    write(&store, keys(&["a", "b"]));
    m.extend("e", None, None, Default::default());
    assert_eq!(*proposed.borrow(), ["a", "b", "c", "e"]);
}

#[test]
fn external_and_refused_selection_changes_respect_the_anchor() {
    let (store, m, _guard) = setup(true, |s, v| v != ["b"] && accept(s, v));
    m.choose("a", Default::default());
    write(&store, keys(&["e"]));
    m.choose("b", Default::default());
    assert_eq!(store.get(), ["e"]);
    assert_eq!(m.anchor(), None);
    m.extend("c", Some("b"), None, Default::default());
    assert_eq!(store.get(), ["e", "b", "c"]);
}

#[test]
fn single_selection_extends_by_choosing_and_toggles_off() {
    let (store, m, _guard) = setup(false, accept);
    m.extend("c", None, None, Default::default());
    m.toggle_all(Default::default());
    assert_eq!(store.get(), ["c"]);
    m.toggle("c", Default::default());
    assert!(store.get().is_empty());
}

#[test]
fn reordering_keys_changes_the_store_without_changing_membership() {
    let (store, model, _guard) = setup(true, accept);
    model.choose("a", Default::default());
    model.toggle("b", Default::default());
    assert!(!store.update(vec![()], false, |v| *v = keys(&["a", "b"])));
    assert!(store.update(vec![()], false, |v| v.reverse()));
    assert_eq!(store.get(), ["b", "a"]);
    assert_eq!(model.anchor().as_deref(), Some("b"));
}
