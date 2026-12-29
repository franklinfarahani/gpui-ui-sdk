use super::{Menu, MenuEntry, MenuItem, MenuParts};
use crate::testing::{Mounted, mount};
use gpui::{
    Bounds, Modifiers, Pixels, Point, SharedString, TestAppContext, canvas, div, point, prelude::*,
    px,
};
use std::{cell::RefCell, collections::HashMap, rc::Rc, time::Duration};

#[derive(Clone, Default)]
struct Rendered {
    controller: crate::menu::MenuController,
    bounds: Rc<RefCell<HashMap<SharedString, Bounds<Pixels>>>>,
    modality: Rc<RefCell<HashMap<usize, Option<&'static str>>>>,
}

impl Rendered {
    fn measure(&self, key: SharedString, label: SharedString) -> gpui::Div {
        let bounds = self.bounds.clone();
        div().relative().w(px(136.)).h(px(28.)).child(label).child(
            canvas(
                move |rect, _, _| {
                    bounds.borrow_mut().insert(key, rect);
                },
                |_, (), _, _| {},
            )
            .absolute()
            .inset_0(),
        )
    }

    fn center(&self, key: &str) -> Point<Pixels> {
        self.bounds
            .borrow()
            .get(key)
            .expect("rendered menu part")
            .center()
    }

    fn mode(&self, depth: usize) -> Option<&'static str> {
        self.modality.borrow().get(&depth).copied().flatten()
    }
}

fn fixture(cx: &mut TestAppContext, entries: Vec<MenuEntry>) -> (Mounted<Menu>, Rendered) {
    let observed = Rendered::default();
    let (trigger, items, content) = (observed.clone(), observed.clone(), observed.clone());
    let mut menu = mount(cx, |window, cx| {
        Menu::new("Edit", entries, window, cx)
            .controller(observed.controller.clone(), cx)
            .parts(MenuParts {
                trigger: Rc::new(move |state| trigger.measure("trigger".into(), state.label)),
                content: Rc::new(move |state| {
                    content
                        .modality
                        .borrow_mut()
                        .insert(state.depth, state.modality);
                    div().w(px(144.)).p_1()
                }),
                item: Rc::new(move |state| items.measure(state.item.value, state.item.label)),
                ..Default::default()
            })
    });
    menu.context().update(|window, _| window.activate_window());
    menu.settle();
    (menu, observed)
}

fn key(menu: &mut Mounted<Menu>, keystroke: &str) {
    menu.context().simulate_keystrokes(keystroke);
    menu.settle();
}

fn move_on(menu: &mut Mounted<Menu>, at: Point<Pixels>) {
    for position in [at - point(px(8.), px(0.)), at] {
        menu.context()
            .simulate_mouse_move(position, None, Modifiers::none());
    }
    menu.settle();
}

fn highlighted(menu: &mut Mounted<Menu>) -> Option<SharedString> {
    menu.read(|menu, _, _| menu.highlighted().map(|item| item.value.clone()))
}

#[gpui::test]
fn menu_renderer_follows_keyboard_pointer_and_keyboard_navigation(cx: &mut TestAppContext) {
    let (mut menu, observed) = fixture(
        cx,
        vec![
            MenuItem::action("copy", "Copy").into(),
            MenuItem::action("paste", "Paste").into(),
        ],
    );
    let root = menu.root().clone();
    menu.context().focus(&root);
    key(&mut menu, "down");
    assert_eq!(highlighted(&mut menu).as_deref(), Some("copy"));
    assert_eq!(observed.mode(0), Some("keyboard"));

    move_on(&mut menu, observed.center("paste"));
    assert_eq!(highlighted(&mut menu).as_deref(), Some("paste"));
    assert_eq!(observed.mode(0), Some("pointer"));

    key(&mut menu, "down");
    assert_eq!(highlighted(&mut menu).as_deref(), Some("copy"));
    assert_eq!(observed.mode(0), Some("keyboard"));
    move_on(&mut menu, point(px(360.), px(290.)));
    assert_eq!(observed.mode(0), Some("keyboard"));
    key(&mut menu, "escape");
    menu.click(observed.center("trigger"), Modifiers::none());
    assert_eq!(observed.mode(0), Some("pointer"));
}

#[gpui::test]
fn menu_arrow_right_enters_pointer_open_submenu_in_keyboard_modality(cx: &mut TestAppContext) {
    let changes = Rc::new(RefCell::new(Vec::new()));
    let heard = changes.clone();
    let (mut menu, observed) = fixture(
        cx,
        vec![
            MenuItem::action("undo", "Undo").into(),
            MenuItem::submenu(
                "find",
                "Find",
                vec![MenuItem::action("find-next", "Find next").into()],
            )
            .on_submenu_open_change(move |open, _| heard.borrow_mut().push(open))
            .into(),
        ],
    );
    menu.click(observed.center("trigger"), Modifiers::none());
    move_on(&mut menu, observed.center("find"));
    menu.context()
        .executor()
        .advance_clock(Duration::from_millis(150));
    menu.settle();
    assert!(observed.bounds.borrow().contains_key("find-next"));
    assert_eq!(highlighted(&mut menu), None);
    assert_eq!(observed.mode(1), Some("pointer"));

    let sub = menu.read(|_, _, cx| observed.controller.submenu(&["Edit", "find"], cx).unwrap());
    menu.context()
        .update(|window, cx| sub.focus_trigger_item(window, cx));
    menu.settle();
    assert!(menu.read(|_, _, cx| sub.popup_element(cx).is_some()));
    assert_eq!(highlighted(&mut menu).as_deref(), Some("find"));

    // Clear the measurement so only a still-mounted child can supply it.
    observed.bounds.borrow_mut().remove("find-next");
    key(&mut menu, "right");
    assert_eq!(highlighted(&mut menu).as_deref(), Some("find-next"));
    assert_eq!(observed.mode(1), Some("keyboard"));
    assert!(observed.bounds.borrow().contains_key("find-next"));
    assert_eq!(*changes.borrow(), [true]);
    key(&mut menu, "left");
    assert_eq!(highlighted(&mut menu).as_deref(), Some("find"));
    assert_eq!(observed.mode(0), Some("keyboard"));
    assert_eq!(*changes.borrow(), [true, false]);
}

#[gpui::test]
fn controlled_submenu_retains_hover_until_the_owner_opens_it(cx: &mut TestAppContext) {
    let (mut menu, observed) = fixture(
        cx,
        vec![
            MenuItem::submenu(
                "find",
                "Find",
                vec![MenuItem::action("find-next", "Find next").into()],
            )
            .into(),
        ],
    );
    let root = menu.root().clone();
    root.update(menu.context(), |menu, cx| {
        assert!(menu.set_controlled_submenu_open(&["Edit", "find"], false, cx));
    });
    menu.click(observed.center("trigger"), Modifiers::none());
    move_on(&mut menu, observed.center("find"));
    menu.context()
        .executor()
        .advance_clock(Duration::from_millis(150));
    menu.settle();
    assert!(!observed.bounds.borrow().contains_key("find-next"));
    root.update(menu.context(), |menu, cx| {
        assert!(menu.set_controlled_submenu_open(&["Edit", "find"], true, cx));
    });
    menu.settle();
    assert_eq!(observed.mode(1), Some("pointer"));
    key(&mut menu, "right");
    assert_eq!(observed.mode(1), Some("keyboard"));
    assert_eq!(highlighted(&mut menu).as_deref(), Some("find-next"));
}

#[gpui::test]
fn closing_a_hover_preview_resumes_from_the_parent_highlight(cx: &mut TestAppContext) {
    let (mut menu, observed) = fixture(
        cx,
        vec![
            MenuItem::submenu(
                "find",
                "Find",
                vec![MenuItem::action("find-next", "Find next").into()],
            )
            .into(),
            MenuItem::action("undo", "Undo").into(),
        ],
    );
    menu.click(observed.center("trigger"), Modifiers::none());
    move_on(&mut menu, observed.center("find"));
    menu.context()
        .executor()
        .advance_clock(Duration::from_millis(150));
    menu.settle();
    assert!(observed.bounds.borrow().contains_key("find-next"));
    assert_eq!(highlighted(&mut menu), None);
    menu.root().clone().update(menu.context(), |menu, cx| {
        assert!(menu.set_controlled_submenu_open(&["Edit", "find"], false, cx));
    });
    menu.settle();
    key(&mut menu, "down");
    assert_eq!(highlighted(&mut menu).as_deref(), Some("undo"));
}
