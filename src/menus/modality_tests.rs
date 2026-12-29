use super::{Menu, MenuEntry, MenuItem, MenuParts};
use crate::menu::{MenuContentProps, MenuOptions};
use crate::popups::Presentation;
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
    configured(
        cx,
        MenuOptions {
            items: entries,
            ..Default::default()
        },
        false,
    )
}

fn configured(
    cx: &mut TestAppContext,
    options: MenuOptions,
    keep: bool,
) -> (Mounted<Menu>, Rendered) {
    let observed = Rendered::default();
    let (trigger, items, content) = (observed.clone(), observed.clone(), observed.clone());
    let mut menu = mount(cx, |window, cx| {
        Menu::from_options("Edit", options, window, cx)
            .controller(observed.controller.clone(), cx)
            .parts(MenuParts {
                trigger: Rc::new(move |state| trigger.measure("trigger".into(), state.label)),
                item: Rc::new(move |state| items.measure(state.item.value, state.item.label)),
                ..Default::default()
            })
            .content(crate::menu::MenuContent::new(
                MenuContentProps {
                    keep_mounted: keep,
                    ..Default::default()
                },
                move |state| {
                    content
                        .modality
                        .borrow_mut()
                        .insert(state.depth, state.modality);
                    div().w(px(144.)).p_1()
                },
            ))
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

fn nested(
    cx: &mut TestAppContext,
    presentation: Presentation,
    veto: bool,
) -> (Mounted<Menu>, Rendered) {
    let (mut menu, observed) = configured(
        cx,
        MenuOptions {
            presentation,
            exit_duration: Duration::from_millis(500),
            items: vec![
                MenuItem::submenu(
                    "find",
                    "Find",
                    vec![MenuItem::action("next", "Next").into()],
                )
                .submenu_keep_mounted(true)
                .on_submenu_open_change(move |open, details| {
                    if !open && veto {
                        details.cancel();
                    }
                })
                .into(),
            ],
            ..Default::default()
        },
        true,
    );
    write_child(&mut menu, false);
    menu.click(observed.center("trigger"), Modifiers::none());
    menu.click(observed.center("find"), Modifiers::none());
    write_child(&mut menu, true);
    assert_eq!(modes(&observed), [POINTER, POINTER]);
    (menu, observed)
}

const POINTER: Option<&str> = Some("pointer");
const KEYBOARD: Option<&str> = Some("keyboard");

fn modes(observed: &Rendered) -> [Option<&'static str>; 2] {
    [observed.mode(0), observed.mode(1)]
}

fn write_child(menu: &mut Mounted<Menu>, open: bool) {
    menu.root().clone().update(menu.context(), |menu, cx| {
        assert!(menu.set_controlled_submenu_open(&["Edit", "find"], open, cx));
    });
    menu.settle();
}

#[gpui::test]
fn keys_track_the_focused_trigger_before_escape_restores_focus(cx: &mut TestAppContext) {
    for presentation in [Presentation::Popover, Presentation::Sheet] {
        for veto in [true, false] {
            let (mut menu, observed) = nested(cx, presentation, veto);
            menu.context()
                .update(|window, cx| observed.controller.focus_trigger(window, cx));
            key(&mut menu, "ctrl-f8");
            assert_eq!(modes(&observed), [POINTER, POINTER]);
            key(&mut menu, "escape");
            assert_eq!(modes(&observed), [KEYBOARD, POINTER]);
            assert_eq!(highlighted(&mut menu).as_deref(), Some("find"));
            key(&mut menu, if veto { "escape" } else { "f8" });
            assert_eq!(modes(&observed), [KEYBOARD, KEYBOARD]);
            write_child(&mut menu, false);
            assert_eq!(modes(&observed), [KEYBOARD, None]);
            write_child(&mut menu, true);
            assert_eq!(modes(&observed), [KEYBOARD, KEYBOARD]);
        }
    }
}

#[gpui::test]
fn child_content_tracks_pointer_and_keys_through_its_ancestors(cx: &mut TestAppContext) {
    for presentation in [Presentation::Popover, Presentation::Sheet] {
        let (mut menu, observed) = nested(cx, presentation, true);
        let child =
            menu.read(|_, _, cx| observed.controller.submenu(&["Edit", "find"], cx).unwrap());
        menu.context()
            .update(|window, cx| child.focus_trigger_item(window, cx));
        key(&mut menu, "right");
        assert_eq!(modes(&observed), [KEYBOARD, KEYBOARD]);
        let at = observed.center("next");
        move_on(&mut menu, at);
        assert_eq!(modes(&observed), [POINTER, POINTER]);
        key(&mut menu, "alt-f8");
        assert_eq!(modes(&observed), [KEYBOARD, KEYBOARD]);
        menu.context()
            .simulate_mouse_move(at + point(px(2.), px(0.)), None, Modifiers::none());
        menu.settle();
        assert_eq!(modes(&observed), [KEYBOARD, KEYBOARD]);
        menu.context()
            .simulate_mouse_down(at, gpui::MouseButton::Left, Modifiers::none());
        menu.settle();
        assert_eq!(modes(&observed), [POINTER, POINTER]);
    }
}

#[gpui::test]
fn held_input_survives_root_exit_and_restarts_from_the_child_opener(cx: &mut TestAppContext) {
    for presentation in [Presentation::Popover, Presentation::Sheet] {
        for finish in [true, false] {
            let (mut menu, observed) = nested(cx, presentation, true);
            let root = menu.root().clone();
            root.update(menu.context(), |menu, cx| {
                menu.set_controlled_open(false, cx)
            });
            menu.settle();
            assert_eq!(modes(&observed), [POINTER, POINTER]);
            menu.context()
                .update(|w, cx| observed.controller.focus_trigger(w, cx));
            key(&mut menu, "f8");
            assert_eq!(modes(&observed), [KEYBOARD, POINTER]);
            if finish {
                menu.context()
                    .executor()
                    .advance_clock(Duration::from_millis(600));
                menu.settle();
                assert_eq!(modes(&observed), [None, POINTER]);
            }
            root.update(menu.context(), |menu, cx| {
                menu.set_controlled_open(true, cx)
            });
            menu.settle();
            assert_eq!(modes(&observed), [KEYBOARD, POINTER]);
            key(&mut menu, "down");
            key(&mut menu, "right");
            assert_eq!(modes(&observed), [KEYBOARD, KEYBOARD]);
            root.update(menu.context(), |menu, cx| {
                menu.set_controlled_open(false, cx)
            });
            menu.settle();
            root.update(menu.context(), |menu, cx| {
                menu.set_controlled_open(true, cx)
            });
            menu.settle();
            assert_eq!(modes(&observed), [KEYBOARD, POINTER]);
        }
    }
}

#[gpui::test]
fn a_vetoed_trigger_press_still_seeds_a_later_owner_open(cx: &mut TestAppContext) {
    let (mut menu, observed) = configured(
        cx,
        MenuOptions {
            items: vec![MenuItem::action("copy", "Copy").into()],
            open: Some(false),
            on_open_change: Some(Rc::new(|_, details| details.cancel())),
            ..Default::default()
        },
        true,
    );
    menu.click(observed.center("trigger"), Modifiers::none());
    assert_eq!(observed.mode(0), None);
    let root = menu.root().clone();
    for (open, mode) in [(true, POINTER), (false, None), (true, KEYBOARD)] {
        root.update(menu.context(), |menu, cx| {
            menu.set_controlled_open(open, cx)
        });
        menu.settle();
        assert_eq!(observed.mode(0), mode);
    }
}

#[gpui::test]
fn controller_pointer_event_sets_the_child_opener_even_on_delayed_acceptance(
    cx: &mut TestAppContext,
) {
    let (mut menu, observed) = fixture(
        cx,
        vec![
            MenuItem::submenu(
                "find",
                "Find",
                vec![MenuItem::action("next", "Next").into()],
            )
            .into(),
        ],
    );
    write_child(&mut menu, false);
    menu.context().update(|w, cx| {
        drop(observed.controller.open(Default::default(), w, cx));
    });
    menu.settle();
    let child = menu.read(|_, _, cx| observed.controller.submenu(&["Edit", "find"], cx).unwrap());
    menu.context().update(|w, cx| {
        drop(child.open(
            crate::menu::MenuOpenOptions {
                event: Some(crate::kernel::InputEvent::MouseDown(Default::default())),
                ..Default::default()
            },
            w,
            cx,
        ));
    });
    write_child(&mut menu, true);
    assert_eq!(modes(&observed), [KEYBOARD, POINTER]);
}

#[gpui::test]
fn entering_from_the_popup_itself_does_not_send_the_key_to_a_highlighted_trigger(
    cx: &mut TestAppContext,
) {
    let (mut menu, observed) = nested(cx, Presentation::Popover, true);
    menu.context().update(|w, cx| {
        let child = observed.controller.submenu(&["Edit", "find"], cx).unwrap();
        child.focus_trigger_item(w, cx);
        drop(observed.controller.open(
            crate::menu::MenuOpenOptions {
                focus: crate::menu::MenuInitialFocus::Popup,
                ..Default::default()
            },
            w,
            cx,
        ));
    });
    menu.settle();
    key(&mut menu, "right");
    assert_eq!(highlighted(&mut menu).as_deref(), Some("next"));
    assert_eq!(modes(&observed), [KEYBOARD, POINTER]);
    key(&mut menu, "f8");
    assert_eq!(modes(&observed), [KEYBOARD, KEYBOARD]);
}
