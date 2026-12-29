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
    assert_eq!(store.get(), ["d", "a", "b", "c", "e", "f"]);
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
fn selection_reads_multiple_and_selectable_options_on_each_operation() {
    use std::cell::Cell;

    let store = Values::new(keys(&["a"]), []);
    let owner = store.clone();
    let multiple = Rc::new(Cell::new(false));
    let selectable = Rc::new(Cell::new(false));
    let (model, _guard) = selection(
        &store,
        SelectionOptions {
            key: |keys| keys,
            set: Rc::new(move |value, _: ChangeOptions<()>| accept(&owner, value)),
            order: Rc::new(|| keys(&["a", "b", "c"])),
            multiple: Some(Rc::new({
                let multiple = multiple.clone();
                move || multiple.get()
            })),
            selectable: Some(Rc::new({
                let selectable = selectable.clone();
                move |key| key != "b" || selectable.get()
            })),
        },
    );
    model.toggle_all(Default::default());
    assert_eq!(store.get(), ["a"]);
    multiple.set(true);
    model.toggle_all(Default::default());
    assert_eq!(store.get(), ["a", "c"]);
    selectable.set(true);
    model.toggle_all(Default::default());
    assert_eq!(store.get(), ["a", "c", "b"]);
    multiple.set(false);
    model.extend("b", None, None, Default::default());
    assert_eq!(store.get(), ["b"]);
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

#[test]
fn public_selection_follows_owner_updates_and_reanchors_in_the_current_order() {
    struct List;
    impl Primitive for List {
        type Options = Keys;
        type State = Keys;
        type Key = ();
        const NAME: &'static str = "selection-test";

        fn state(options: &Keys) -> Keys {
            options.clone()
        }

        fn setup(_: &PrimitiveContext<Self>) -> Self {
            Self
        }

        fn project(options: &Keys, _: &Keys) -> crate::kernel::StatePatch<Keys, ()> {
            let mut patch = crate::kernel::StatePatch::default();
            patch.set((), |keys| keys, options.clone());
            patch
        }
    }

    let instance = crate::kernel::define_primitive::<List>().create("list", keys(&["a"]));
    let context = instance.context();
    let order = Rc::new(RefCell::new(keys(&["a", "b", "c", "d", "e"])));
    let proposals = Rc::new(RefCell::new(Vec::new()));
    let model = create_selection(
        context,
        SelectionOptions {
            key: |keys: &Keys| keys,
            set: Rc::new({
                let proposals = proposals.clone();
                move |next, why: ChangeOptions<&'static str>| {
                    let accepted = why.reason != Some("veto");
                    proposals.borrow_mut().push((next, why.reason));
                    accepted
                }
            }),
            order: Rc::new({
                let order = order.clone();
                move || order.borrow().clone()
            }),
            multiple: Some(Rc::new(|| true)),
            selectable: Some(Rc::new(|key| key != "d")),
        },
    );

    assert!(!model.is_selected("b"));
    model.toggle("b", Default::default());
    assert!(!model.is_selected("b"));
    instance.set_options(keys(&["b", "a"]));
    assert!(model.is_selected("b"));
    assert_eq!(model.anchor().as_deref(), Some("b"));

    // The owner delivers the same members in a different order and reorders rows.
    instance.set_options(keys(&["a", "b"]));
    order.replace(keys(&["b", "d", "e", "c", "a"]));
    model.extend(
        "c",
        None,
        Some(false),
        ChangeOptions {
            reason: Some("veto"),
            event: None,
        },
    );
    assert_eq!(
        proposals.borrow().last().unwrap(),
        &(keys(&["b", "e", "c"]), Some("veto"))
    );
    assert_eq!(model.anchor().as_deref(), Some("b"));
    assert!(!model.is_selected("e"));

    model.extend("e", None, Some(false), Default::default());
    assert_eq!(proposals.borrow().last().unwrap().0, keys(&["b", "e"]));

    // An external membership change clears the old range anchor.
    instance.set_options(keys(&["e"]));
    assert!(!model.is_selected("a"));
    assert!(!model.is_selected("b"));
    assert!(model.is_selected("e"));
    assert_eq!(model.anchor(), None);
    model.extend("c", Some("a"), None, Default::default());
    assert_eq!(model.anchor().as_deref(), Some("a"));
    assert_eq!(proposals.borrow().last().unwrap().0, keys(&["e", "c", "a"]));
}

#[gpui::test]
fn lasso_draws_and_selects_against_bounds_of_a_scrolled_parent(cx: &mut gpui::TestAppContext) {
    use crate::{
        direct_manipulation::{PartBounds, Pointer, Rect},
        layout::Point,
    };
    use gpui::{
        Context, InteractiveElement, ParentElement, Render, ScrollHandle,
        StatefulInteractiveElement, Styled, Window, div, point, px,
    };

    struct Scroller(ScrollHandle);

    impl Render for Scroller {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl gpui::IntoElement {
            div()
                .id("lasso-scroll")
                .w(px(200.))
                .h(px(140.))
                .overflow_y_scroll()
                .track_scroll(&self.0)
                .child(
                    div()
                        .debug_selector(|| "lasso-surface".to_string())
                        .relative()
                        .h(px(340.))
                        .child(
                            div()
                                .debug_selector(|| "lasso-card".to_string())
                                .absolute()
                                .left(px(40.))
                                .top(px(130.))
                                .w(px(30.))
                                .h(px(30.)),
                        ),
                )
        }
    }

    let scroll = ScrollHandle::new();
    let (view, cx) = cx.add_window_view(|_, _| Scroller(scroll.clone()));
    crate::testing::settle(cx);
    let before = cx.debug_bounds("lasso-card").unwrap();
    view.update(cx, |_, cx| {
        scroll.set_offset(point(px(0.), px(-100.)));
        cx.notify();
    });
    crate::testing::settle(cx);
    let card = cx.debug_bounds("lasso-card").unwrap();
    let surface: Rect = cx.debug_bounds("lasso-surface").unwrap().into();
    assert_eq!(before.top() - card.top(), px(100.));

    let card: Rect = card.into();
    let pointer = |x, y| Pointer::mouse(Point { x, y }, Default::default());
    let mut lasso = create_lasso(Vec::new(), LassoOptions::default());
    assert!(lasso.pointer_down(
        pointer(card.left - 10., card.top - 10.),
        surface,
        &[PartBounds {
            key: "card".into(),
            rect: card
        }],
    ));
    let end = pointer(card.right + 10., card.bottom + 10.);
    lasso.pointer_move(end);
    assert_eq!(
        lasso.style(),
        Some(Rect {
            left: 30.,
            top: 120.,
            right: 80.,
            bottom: 170.
        }),
    );
    assert!(lasso.touches("card"));
    assert!(lasso.selection().is_empty());
    assert!(lasso.pointer_up(end));
    assert_eq!(lasso.selection(), ["card"]);
    assert!(lasso.style().is_none());
}

#[test]
fn dropping_a_dragging_lasso_clears_the_owner_draft_without_committing() {
    use crate::{
        direct_manipulation::{Pointer, Rect},
        layout::Point,
    };

    let field = Rc::new(RefCell::new(None));
    let mut lasso = create_lasso(
        Vec::new(),
        LassoOptions {
            draft: Some(LassoDraftKey {
                get: Rc::new({
                    let field = field.clone();
                    move || field.borrow().clone()
                }),
                set: Rc::new({
                    let field = field.clone();
                    move |draft| *field.borrow_mut() = draft
                }),
            }),
            set: Some(Box::new(|_, _| {
                panic!("teardown must not commit a selection")
            })),
            ..Default::default()
        },
    );
    let pointer = |x, y| Pointer::mouse(Point { x, y }, Default::default());
    let surface = Rect {
        left: 0.,
        top: 0.,
        right: 100.,
        bottom: 100.,
    };
    assert!(lasso.pointer_down(pointer(10., 10.), surface, &[]));
    lasso.pointer_move(pointer(50., 50.));
    assert!(field.borrow().is_some());
    drop(lasso);
    assert!(field.borrow().is_none());
}
