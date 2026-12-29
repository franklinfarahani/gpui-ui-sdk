use super::*;
use crate::menu::{
    MenuContextTrigger, MenuController, MenuTrigger, MenuTriggerProps, create_menu_controller,
};
use crate::menubar::{Menubar, MenubarController, MenubarOptions, create_menubar_controller};
use crate::testing::{Mounted, mount};
use gpui::{Modifiers, TestAppContext};

struct Bar {
    options: MenubarOptions,
    file: Entity<Menu>,
    edit: Entity<Menu>,
    controller: MenuController,
    after: FocusHandle,
    button: Option<&'static str>,
    first: bool,
    owner_outside: bool,
    show_bar: bool,
    show_edit: bool,
    button_outside: bool,
    hidden: bool,
    area: bool,
    disabled: bool,
    alias: bool,
}

impl Render for Bar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut row = div().flex();
        let mut bar = Menubar::from_options(self.options.clone()).flex();
        // Deliberately keep the owner first even when its button moves.
        if self.owner_outside {
            row = row.child(self.file.clone());
        } else {
            bar = bar.child(self.file.clone());
        }
        if self.area {
            bar = bar.child(
                MenuContextTrigger::new(Default::default(), |_| div().size(px(36.)).child("Area"))
                    .bind("area", &self.controller, window, cx),
            );
        }
        if !self.first && self.show_edit {
            bar = bar.child(self.edit.clone());
        }
        if self.alias {
            bar = bar.child(
                MenuTrigger::new(
                    MenuTriggerProps {
                        payload: Some("alternate".into()),
                        ..Default::default()
                    },
                    |state| div().size(px(60.)).child(state.label),
                )
                .bind("alt", "Alternate", &self.controller, window, cx),
            );
        }
        if let Some(label) = self.button {
            let button = MenuTrigger::new(
                MenuTriggerProps {
                    payload: Some(label.into()),
                    disabled: self.disabled,
                    ..Default::default()
                },
                |state| div().size(px(60.)).child(state.label),
            )
            .bind(label, label, &self.controller, window, cx)
            .when(self.hidden, |button| button.hidden())
            .debug_selector(move || label.into());
            if self.button_outside {
                row = row.child(button);
            } else {
                bar = bar.child(button);
            }
        }
        if self.first && self.show_edit {
            bar = bar.child(self.edit.clone());
        }
        row.when(self.show_bar, |row| row.child(bar))
            .child(div().track_focus(&self.after).child("After"))
    }
}

fn fixture(
    cx: &mut TestAppContext,
    first: bool,
) -> (Mounted<Bar>, MenubarController, MenuController) {
    let bar = create_menubar_controller();
    let file = create_menu_controller();
    let view = mount(cx, |window, cx| Bar {
        options: MenubarOptions {
            controller: Some(bar.clone()),
            ..Default::default()
        },
        file: cx.new(|cx| {
            Menu::new(
                "Document",
                vec![
                    MenuItem::action("new", "New").into(),
                    MenuItem::action("save", "Save").into(),
                ],
                window,
                cx,
            )
            .controller(file.clone(), cx)
            .external_triggers()
        }),
        edit: cx.new(|cx| {
            Menu::new(
                "Edit",
                vec![MenuItem::action("copy", "Copy").into()],
                window,
                cx,
            )
        }),
        controller: file.clone(),
        after: cx.focus_handle().tab_stop(true),
        button: Some("File"),
        first,
        owner_outside: false,
        show_bar: true,
        show_edit: true,
        button_outside: false,
        hidden: false,
        area: false,
        disabled: false,
        alias: false,
    });
    (view, bar, file)
}

fn change(view: &mut Mounted<Bar>, edit: impl FnOnce(&mut Bar)) {
    view.root().clone().update(view.context(), |bar, cx| {
        edit(bar);
        cx.notify();
    });
    view.settle();
}

fn focused(view: &mut Mounted<Bar>, label: &str, role: &str) {
    let tree = view.accessibility_tree().unwrap();
    let node = &tree["nodes"][tree["gpui_focus"].as_str().expect("mounted focus")]["aria"];
    assert_eq!(node["label"], label);
    assert_eq!(node["role"], role);
}

#[gpui::test]
fn detached_member_owns_the_stop_and_switches_from_both_button_and_panel(cx: &mut TestAppContext) {
    for first in [true, false] {
        let (mut view, bar, file) = fixture(cx, first);
        view.context().update(|window, cx| bar.focus(window, cx));
        focused(&mut view, if first { "File" } else { "Edit" }, "MenuItem");
        if !first {
            view.keys("right");
        }
        focused(&mut view, "File", "MenuItem");
        view.keys("tab");
        assert!(view.read(|host, window, _| host.after.is_focused(window)));
        view.keys("shift-tab up");
        assert!(file.is_open());
        assert_eq!(file.get_payload(), Some("File".into()));
        assert_eq!(
            view.read(|host, _, cx| host.file.read(cx).highlighted().unwrap().value.clone()),
            "save"
        );
        view.keys("right");
        assert!(!file.is_open());
        assert!(view.read(|host, _, cx| host.edit.read(cx).is_open()));
        view.keys("left");
        assert!(file.is_open());
        assert_eq!(file.get_payload(), Some("File".into()));
        view.context().update(|window, cx| file.focus(window, cx));
        view.keys("e");
        assert!(!file.is_open());
        assert!(view.read(|host, _, cx| host.edit.read(cx).is_open()));
        view.keys("escape");
        focused(&mut view, "Edit", "MenuItem");
    }
}

#[gpui::test]
fn detached_membership_follows_the_owner_scope_and_button_lifetime(cx: &mut TestAppContext) {
    let (mut view, bar, file) = fixture(cx, true);
    change(&mut view, |host| host.button_outside = true);
    view.context().update(|window, cx| file.focus(window, cx));
    focused(&mut view, "File", "MenuItem");
    view.keys("right");
    focused(&mut view, "Edit", "MenuItem");
    change(&mut view, |host| {
        host.button_outside = false;
        host.owner_outside = true;
    });
    view.context().update(|window, cx| file.focus(window, cx));
    focused(&mut view, "File", "Button");
    view.keys("right");
    focused(&mut view, "File", "Button");
    change(&mut view, |host| {
        host.owner_outside = false;
        host.area = true;
        host.button = None;
    });
    view.context().update(|window, cx| bar.focus(window, cx));
    view.keys("left");
    focused(&mut view, "Edit", "MenuItem");
    change(&mut view, |host| host.button = Some("Restore"));
    view.keys("home down");
    assert!(file.is_open());
    assert_eq!(file.get_payload(), Some("Restore".into()));
    change(&mut view, |host| host.button = Some("Replace"));
    assert!(!file.is_open());
    assert!(!bar.is_open());
    view.context().update(|window, cx| bar.focus(window, cx));
    focused(&mut view, "Replace", "MenuItem");
    view.keys("enter");
    assert_eq!(file.get_payload(), Some("Replace".into()));
    view.keys("escape");
    focused(&mut view, "Replace", "MenuItem");
}

#[gpui::test]
fn detached_hover_and_press_respect_the_open_members_veto(cx: &mut TestAppContext) {
    let (mut view, bar, file) = fixture(cx, false);
    let edit = view.read(|host, _, _| host.edit.clone());
    let veto = Rc::new(Cell::new(true));
    edit.update(view.context(), |menu, _| {
        let veto = veto.clone();
        menu.on_open_change = Some(Rc::new(move |open, details| {
            if !open {
                assert_eq!(details.reason, MenuOpenChangeReason::SubmenuSwitch);
                if veto.get() {
                    details.cancel();
                }
            }
        }));
    });
    view.context().update(|window, cx| bar.focus(window, cx));
    view.keys("down");
    assert!(edit.read_with(view.context(), |menu, _| menu.is_open()));
    let point = view.part("File").unwrap();
    view.click(point, Modifiers::default());
    assert!(!file.is_open());
    assert!(view.read(|_, window, cx| edit.read(cx).focus.is_focused(window)));
    veto.set(false);
    let other = view.part("menu-trigger-0").unwrap();
    view.hover(other);
    view.hover(point);
    view.settle();
    assert!(file.is_open());
    assert_eq!(file.get_payload(), Some("File".into()));
    assert!(file.anchor().unwrap().contains(&point));
    view.click(point, Modifiers::default());
    assert!(file.is_open());
    view.click(point, Modifiers::default());
    assert!(!bar.is_open());
}

#[gpui::test]
fn menubar_veto_keeps_focus_off_a_disabled_detached_button(cx: &mut TestAppContext) {
    let (mut view, bar, file) = fixture(cx, false);
    change(&mut view, |host| host.disabled = true);
    let edit = view.read(|host, _, _| host.edit.clone());
    let attempts = Rc::new(Cell::new(0));
    edit.update(view.context(), |menu, _| {
        let attempts = attempts.clone();
        menu.on_open_change = Some(Rc::new(move |open, details| {
            if !open {
                assert_eq!(details.reason, MenuOpenChangeReason::SubmenuSwitch);
                attempts.set(attempts.get() + 1);
                details.cancel();
            }
        }));
    });
    view.context().update(|window, cx| bar.focus(window, cx));
    view.keys("down right");
    assert_eq!(attempts.get(), 1);
    assert!(view.read(|_, window, cx| {
        edit.read(cx).is_open()
            && edit.read(cx).focus.is_focused(window)
            && !file.trigger_element(cx).unwrap().focus.is_focused(window)
    }));
    view.context().update(|window, cx| bar.focus(window, cx));
    focused(&mut view, "Edit", "MenuItem");
}

#[gpui::test]
fn last_bound_alias_represents_one_menu_until_it_leaves(cx: &mut TestAppContext) {
    let (mut view, bar, file) = fixture(cx, true);
    // The later binding is before the original in element order.
    change(&mut view, |host| host.alias = true);
    view.context().update(|window, cx| bar.focus(window, cx));
    focused(&mut view, "Alternate", "MenuItem");
    view.keys("tab");
    assert!(view.read(|host, window, _| host.after.is_focused(window)));
    view.keys("shift-tab right down left");
    assert!(file.is_open());
    assert_eq!(file.get_payload(), Some("alternate".into()));
    view.keys("escape");
    focused(&mut view, "Alternate", "MenuItem");
    change(&mut view, |host| host.alias = false);
    view.context().update(|window, cx| bar.focus(window, cx));
    focused(&mut view, "File", "MenuItem");
}

#[gpui::test]
fn context_only_owner_keeps_bar_state_without_claiming_a_stop(cx: &mut TestAppContext) {
    let (mut view, bar, file) = fixture(cx, true);
    change(&mut view, |host| {
        host.area = true;
        host.button = None;
    });
    view.context().update(|window, cx| file.focus(window, cx));
    view.keys("shift-f10");
    assert!(file.is_open());
    assert!(bar.is_open());
    assert!(
        !view
            .context()
            .update(|_, cx| bar.close(Default::default(), cx))
    );
    view.keys("escape");
    assert!(!bar.is_open());
    view.context().update(|window, cx| bar.focus(window, cx));
    focused(&mut view, "Edit", "MenuItem");
}

#[gpui::test]
fn vertical_detached_button_follows_live_direction(cx: &mut TestAppContext) {
    for rtl in [false, true] {
        let (mut view, bar, file) = fixture(cx, true);
        change(&mut view, |host| {
            host.options.orientation = MenubarOrientation::Vertical;
            host.options.rtl = rtl;
        });
        view.context().update(|window, cx| bar.focus(window, cx));
        view.keys("down");
        focused(&mut view, "Edit", "MenuItem");
        view.keys("up");
        focused(&mut view, "File", "MenuItem");
        view.keys(if rtl { "left" } else { "right" });
        assert!(file.is_open());
        assert_eq!(file.get_payload(), Some("File".into()));
        view.keys(if rtl { "right" } else { "left" });
        assert!(!file.is_open());
        focused(&mut view, "File", "MenuItem");
    }
}

#[gpui::test]
fn detached_button_loses_its_scope_when_the_bar_unmounts(cx: &mut TestAppContext) {
    let (mut view, _, file) = fixture(cx, true);
    change(&mut view, |host| host.button_outside = true);
    let instance = view.read(|_, _, cx| file.menubar(cx).unwrap());
    change(&mut view, |host| host.show_bar = false);
    assert!(instance.is_destroyed());
    assert!(view.read(|_, _, cx| file.menubar(cx).is_none()));
    view.context().update(|window, cx| file.focus(window, cx));
    focused(&mut view, "File", "Button");
}

#[gpui::test]
fn switching_from_an_initially_open_detached_member_asks_it_to_close(cx: &mut TestAppContext) {
    let (mut view, bar, _) = fixture(cx, true);
    let file = create_menu_controller();
    let root = view.root().clone();
    root.update_in(view.context(), |host, window, cx| {
        host.controller = file.clone();
        host.file = cx.new(|cx| {
            Menu::from_options(
                "File",
                crate::menu::MenuOptions {
                    controller: Some(file.clone()),
                    default_open: true,
                    items: vec![MenuItem::action("new", "New").into()],
                    on_open_change: Some(Rc::new(|open, details| {
                        assert!(!open);
                        assert_eq!(details.reason, MenuOpenChangeReason::SubmenuSwitch);
                    })),
                    ..Default::default()
                },
                window,
                cx,
            )
            .external_triggers()
        });
        cx.notify();
    });
    view.settle();
    assert!(file.is_open());
    assert!(!bar.is_open());
    view.context().update(|window, cx| file.focus(window, cx));
    view.keys("end");
    assert!(!file.is_open());
    assert!(view.read(|host, _, cx| host.edit.read(cx).is_open()));
    assert!(bar.is_open());
}

#[gpui::test]
fn replacement_follows_the_focused_member_unless_focus_moved_elsewhere(cx: &mut TestAppContext) {
    let (mut view, bar, file) = fixture(cx, true);
    view.context().update(|window, cx| bar.focus(window, cx));
    focused(&mut view, "File", "MenuItem");
    change(&mut view, |host| host.button = Some("Recent"));
    focused(&mut view, "Recent", "MenuItem");
    view.keys("tab");
    change(&mut view, |host| host.button = Some("Other"));
    assert!(view.read(|host, window, _| host.after.is_focused(window)));
    view.keys("shift-tab down");
    assert!(file.is_open());
    assert_eq!(file.get_payload(), Some("Other".into()));
}

#[gpui::test]
fn disabled_detached_button_keeps_the_only_available_stop(cx: &mut TestAppContext) {
    let (mut view, bar, file) = fixture(cx, true);
    change(&mut view, |host| {
        host.disabled = true;
        host.show_edit = false;
        host.button = None;
    });
    change(&mut view, |host| host.button = Some("Disabled"));
    let after = view.read(|host, _, _| host.after.clone());
    view.context().update(|window, cx| after.focus(window, cx));
    view.keys("shift-tab");
    focused(&mut view, "Disabled", "MenuItem");
    view.keys("enter space down");
    assert!(!file.is_open());
    assert!(!bar.is_open());
    view.keys("tab");
    assert!(view.read(|_, window, _| after.is_focused(window)));
}

#[gpui::test]
fn hiding_a_bound_member_closes_its_menu_without_returning_focus(cx: &mut TestAppContext) {
    use futures_util::FutureExt;
    let (mut view, bar, file) = fixture(cx, true);
    view.context().update(|w, cx| bar.focus(w, cx));
    view.keys("down");
    assert!(file.is_open());
    let wait = view
        .context()
        .update(|w, cx| file.open(Default::default(), w, cx));
    change(&mut view, |bar| bar.hidden = true);
    assert!(!file.is_open());
    assert_eq!(
        wait.now_or_never().unwrap().reason,
        PopupResultReason::Closed(MenuOpenChangeReason::AnchorHidden)
    );
    assert!(!view.read(|_, w, cx| file.trigger_element(cx).unwrap().focus.is_focused(w)));
    change(&mut view, |bar| bar.hidden = false);
    view.context().update(|w, cx| file.focus_trigger(w, cx));
    view.keys("down");
    assert!(file.is_open());
}
