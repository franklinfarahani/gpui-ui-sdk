use crate::menu::{
    Menu, MenuController, MenuInitialFocus, MenuItem, MenuOpenOptions, MenuOptions,
    OnMenuOpenChange, create_menu_controller,
};
use crate::testing::{Mounted, mount};
use gpui::{
    Context, Entity, FocusHandle, Focusable, Render, TestAppContext, Window, div, prelude::*,
};
use std::{cell::RefCell, rc::Rc};

struct Host {
    menu: Entity<Menu>,
    before: FocusHandle,
}

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .child(div().track_focus(&self.before).child("Before"))
            .child(self.menu.clone())
    }
}

fn fixture(cx: &mut TestAppContext, mut options: MenuOptions) -> (Mounted<Host>, MenuController) {
    let controller = create_menu_controller();
    options.controller = Some(controller.clone());
    options.items = vec![
        MenuItem::action("save", "Save").into(),
        MenuItem::action("copy", "Copy").into(),
    ];
    let mut view = mount(cx, |window, cx| Host {
        menu: cx.new(|cx| Menu::from_options("Actions", options, window, cx)),
        before: cx.focus_handle().tab_stop(true),
    });
    let before = view.read(|host, _, _| host.before.clone());
    view.context().update(|window, cx| {
        window.activate_window();
        before.focus(window, cx);
    });
    view.settle();
    (view, controller)
}

fn assert_open_with_highlight(view: &mut Mounted<Host>, value: &str) {
    view.settle();
    view.read(|host, window, cx| {
        let menu = host.menu.read(cx);
        assert!(menu.value().is_some());
        assert_eq!(
            menu.highlighted().map(|item| item.value.as_ref()),
            Some(value)
        );
        assert!(menu.focus_handle(cx).is_focused(window));
    });
}

fn assert_closed_with_prior_focus(view: &mut Mounted<Host>) {
    view.settle();
    view.read(|host, window, cx| {
        let menu = host.menu.read(cx);
        assert!(menu.value().is_none());
        assert!(menu.highlighted().is_none());
        assert!(host.before.is_focused(window));
    });
}

#[gpui::test]
fn menu_controller_writes_report_changes_and_use_authored_focus_order(cx: &mut TestAppContext) {
    let (mut view, controller) = fixture(cx, MenuOptions::default());

    view.context().update(|window, cx| {
        assert!(controller.set_open(true, Default::default(), window, cx));
    });
    assert_open_with_highlight(&mut view, "save");
    view.context().update(|window, cx| {
        assert!(!controller.set_open(true, Default::default(), window, cx));
        assert!(controller.close(Default::default(), cx));
        assert!(!controller.close(Default::default(), cx));
    });
    view.settle();
    view.context().update(|window, cx| {
        assert!(controller.toggle(Default::default(), window, cx));
    });
    assert_open_with_highlight(&mut view, "save");
    view.context().update(|window, cx| {
        assert!(controller.toggle(Default::default(), window, cx));
    });
    assert!(!controller.is_open());
    view.settle();

    view.context().update(|window, cx| {
        drop(controller.open(
            MenuOpenOptions {
                focus: MenuInitialFocus::Last,
                ..Default::default()
            },
            window,
            cx,
        ));
    });
    assert_open_with_highlight(&mut view, "copy");
    view.context().update(|window, cx| {
        assert!(!controller.set_open(true, Default::default(), window, cx));
    });
    assert_open_with_highlight(&mut view, "copy");
}

#[gpui::test]
fn canceled_menu_controller_writes_leave_focus_and_highlight_unchanged(cx: &mut TestAppContext) {
    let veto: Rc<OnMenuOpenChange> = Rc::new(|_, details| details.cancel());
    let (mut view, controller) = fixture(
        cx,
        MenuOptions {
            on_open_change: Some(veto),
            ..Default::default()
        },
    );
    assert_closed_with_prior_focus(&mut view);
    view.context().update(|window, cx| {
        assert!(!controller.set_open(true, Default::default(), window, cx));
    });
    assert_closed_with_prior_focus(&mut view);
    view.context().update(|window, cx| {
        assert!(!controller.toggle(Default::default(), window, cx));
    });
    assert_closed_with_prior_focus(&mut view);
}

#[gpui::test]
fn controlled_menu_controller_write_moves_focus_only_on_owner_open(cx: &mut TestAppContext) {
    let proposals = Rc::new(RefCell::new(Vec::new()));
    let (mut view, controller) = fixture(
        cx,
        MenuOptions {
            open: Some(false),
            on_open_change: Some(Rc::new({
                let proposals = proposals.clone();
                move |open, _| proposals.borrow_mut().push(open)
            })),
            ..Default::default()
        },
    );
    assert_closed_with_prior_focus(&mut view);
    view.context().update(|window, cx| {
        assert!(controller.set_open(true, Default::default(), window, cx));
    });
    assert_closed_with_prior_focus(&mut view);
    assert_eq!(*proposals.borrow(), [true]);

    let menu = view.read(|host, _, _| host.menu.clone());
    view.context()
        .update(|_, cx| menu.update(cx, |menu, cx| menu.set_controlled_open(true, cx)));
    assert_open_with_highlight(&mut view, "save");
    assert_eq!(*proposals.borrow(), [true]);
}
