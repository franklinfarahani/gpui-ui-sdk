use super::mount;
use crate::{
    dialog::{
        Dialog, DialogContent, DialogContentProps, DialogOptions, DialogTrigger, DialogTriggerProps,
    },
    popups::Modal,
    text::TextInput,
};
use gpui::{
    AppContext, Context, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement,
    MouseButton, ParentElement, Render, Role, StatefulInteractiveElement, Styled, TestAppContext,
    Window, div, px,
};

pub(super) struct FocusFlow {
    pub(super) dialogs: [Option<Dialog>; 3],
    show_panels: [bool; 3],
    pub(super) panels: [FocusHandle; 3],
    pub(super) stops: [FocusHandle; 3],
    second_stops: [FocusHandle; 3],
    field: Entity<TextInput>,
    trigger: FocusHandle,
    pub(super) following: FocusHandle,
    shortcuts: Entity<crate::shortcuts::Shortcuts>,
    pub(super) show_field: bool,
    show_following: bool,
    show_trigger: bool,
    prevent_pointer_focus: bool,
}

impl FocusFlow {
    pub(super) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self {
            dialogs: [None, None, None],
            show_panels: [true; 3],
            panels: std::array::from_fn(|_| cx.focus_handle()),
            stops: std::array::from_fn(|_| cx.focus_handle().tab_stop(true)),
            second_stops: std::array::from_fn(|_| cx.focus_handle().tab_stop(true)),
            field: cx.new(|cx| TextInput::new("Name", window, cx)),
            trigger: cx.focus_handle().tab_stop(true),
            following: cx.focus_handle().tab_stop(true),
            shortcuts: crate::shortcuts::SHORTCUTS(window, cx),
            show_field: true,
            show_following: true,
            show_trigger: false,
            prevent_pointer_focus: false,
        }
    }

    pub(super) fn new_dialog(
        &mut self,
        index: usize,
        open: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.dialogs[index] = Some(Dialog::new(
            DialogOptions {
                default_open: open,
                ..Default::default()
            },
            window,
            cx,
        ));
        cx.notify();
    }
}

impl Render for FocusFlow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        use crate::shortcuts::{ShortcutContext, bind_shortcuts};

        let trigger = self
            .show_trigger
            .then(|| self.dialogs[0].as_ref())
            .flatten()
            .map(|dialog| {
                DialogTrigger::bind(
                    dialog,
                    "focus-flow-trigger".into(),
                    self.trigger.clone(),
                    DialogTriggerProps {
                        label: Some("Open profile".into()),
                        shortcut: Some("ctrl+j".into()),
                        ..Default::default()
                    },
                    window,
                    cx,
                    |_| {
                        let mut trigger = div()
                            .w(px(144.))
                            .h(px(34.))
                            .debug_selector(|| "focus-flow-trigger".into())
                            .child("Open profile");
                        if self.prevent_pointer_focus {
                            trigger = trigger.on_mouse_down(MouseButton::Left, |_, window, _| {
                                window.prevent_default();
                            });
                        }
                        trigger
                    },
                )
            });
        let mut content = div()
            .size_full()
            .children(self.show_field.then(|| self.field.clone()))
            .children(trigger)
            .children(self.show_following.then(|| {
                div()
                    .id("following")
                    .role(Role::Button)
                    .aria_label("Following")
                    .track_focus(&self.following)
            }));
        for (index, dialog) in self.dialogs.iter().enumerate() {
            if !self.show_panels[index] {
                continue;
            }
            let Some(dialog) = dialog else { continue };
            let stop = self.stops[index].clone();
            let second = self.second_stops[index].clone();
            content = content.children(DialogContent::bind(
                dialog,
                self.panels[index].clone(),
                DialogContentProps {
                    label: Some(format!("Dialog {}", index + 1).into()),
                    ..Default::default()
                },
                window,
                cx,
                move |_, _, _| {
                    div()
                        .w(px(200.))
                        .h(px(120.))
                        .child(
                            div()
                                .id("dialog-stop")
                                .role(Role::Button)
                                .aria_label("Done")
                                .track_focus(&stop),
                        )
                        .child(
                            div()
                                .id("dialog-second-stop")
                                .role(Role::Button)
                                .aria_label("Cancel")
                                .track_focus(&second),
                        )
                },
            ));
        }
        let field = self.field.read(cx).focus_handle(cx);
        bind_shortcuts(content, self.shortcuts.clone(), move |window, _| {
            ShortcutContext {
                typing: field.is_focused(window),
                ..Default::default()
            }
        })
    }
}

#[gpui::test]
fn dialog_shortcut_returns_focus_to_the_field_or_trigger_that_had_it(cx: &mut TestAppContext) {
    for from_field in [true, false] {
        let mut view = mount(cx, |window, cx| {
            let mut fixture = FocusFlow::new(window, cx);
            fixture.new_dialog(0, false, window, cx);
            fixture.show_trigger = true;
            fixture
        });
        let opener = view.read(|fixture, _, cx| {
            if from_field {
                fixture.field.read(cx).focus_handle(cx)
            } else {
                fixture.trigger.clone()
            }
        });
        view.context().update(|window, cx| opener.focus(window, cx));
        view.keys("ctrl-j");
        assert!(view.read(|fixture, window, _| fixture.stops[0].is_focused(window)));
        view.keys("escape");
        assert!(view.read(|fixture, window, _| {
            !fixture.dialogs[0].as_ref().unwrap().api().is_open() && opener.is_focused(window)
        }));
    }
}

#[gpui::test]
fn dialogs_that_outlive_each_other_return_focus_through_the_original_opener(
    cx: &mut TestAppContext,
) {
    use crate::popups::PopupChangeOptions;

    for mounting_open in [true, false] {
        let mut view = mount(cx, FocusFlow::new);
        let page = view.root().clone();
        let opener = view.read(|fixture, _, cx| fixture.field.read(cx).focus_handle(cx));
        view.context().update(|window, cx| opener.focus(window, cx));

        for index in 0..3 {
            view.context().update(|window, cx| {
                page.update(cx, |fixture, cx| {
                    fixture.new_dialog(index, mounting_open && index == 0, window, cx);
                    fixture.dialogs[index].as_ref().unwrap().api().set_open(
                        true,
                        PopupChangeOptions::default(),
                        window,
                        cx,
                    );
                });
            });
            view.settle();
            assert!(view.read(|fixture, window, _| fixture.stops[index].is_focused(window)));
        }
        for index in 0..2 {
            view.context().update(|window, cx| {
                page.update(cx, |fixture, cx| {
                    assert!(fixture.dialogs[index].as_ref().unwrap().api().set_open(
                        false,
                        PopupChangeOptions::default(),
                        window,
                        cx,
                    ));
                });
            });
            view.settle();
        }
        assert!(view.read(|fixture, window, _| fixture.stops[2].is_focused(window)));
        view.keys("escape");
        assert!(view.read(|_, window, _| opener.is_focused(window)));
    }
}

#[gpui::test]
fn dialog_never_restores_focus_to_an_unmounted_editor(cx: &mut TestAppContext) {
    let mut view = mount(cx, FocusFlow::new);
    let page = view.root().clone();
    let opener = view.read(|fixture, _, cx| fixture.field.read(cx).focus_handle(cx));
    view.context().update(|window, cx| opener.focus(window, cx));
    view.context().update(|window, cx| {
        page.update(cx, |fixture, cx| fixture.new_dialog(0, true, window, cx))
    });
    view.settle();
    assert!(view.read(|fixture, window, _| fixture.stops[0].is_focused(window)));

    page.update(view.context(), |fixture, cx| {
        fixture.show_field = false;
        cx.notify();
    });
    view.settle();
    assert!(view.read(|_, window, _| !opener.is_rendered(window)));
    view.keys("escape");
    assert!(view.read(|fixture, window, _| {
        !fixture.dialogs[0].as_ref().unwrap().api().is_open() && !opener.is_focused(window)
    }));
}

#[gpui::test]
fn initially_open_dialog_restores_window_focus_when_it_closes(cx: &mut TestAppContext) {
    for with_opener in [true, false] {
        let mut view = mount(cx, FocusFlow::new);
        let page = view.root().clone();
        let opener = view.read(|fixture, _, cx| fixture.field.read(cx).focus_handle(cx));
        view.context().update(|window, cx| {
            if with_opener {
                opener.focus(window, cx);
            } else {
                window.blur(cx);
            }
            page.update(cx, |fixture, cx| fixture.new_dialog(0, true, window, cx));
        });
        view.settle();
        assert!(view.read(|fixture, window, _| fixture.stops[0].is_focused(window)));
        view.keys("escape");
        let focused = view.read(|fixture, window, cx| {
            assert!(!fixture.dialogs[0].as_ref().unwrap().api().is_open());
            window.focused(cx)
        });
        assert_eq!(focused, with_opener.then_some(opener));
    }
}

#[gpui::test]
fn unmounting_a_dialog_restores_focus_only_to_a_retained_opener(cx: &mut TestAppContext) {
    for (hide_panel_first, remove_opener) in [(false, false), (true, false), (false, true)] {
        let mut view = mount(cx, FocusFlow::new);
        let page = view.root().clone();
        let opener = view.read(|fixture, _, cx| fixture.field.read(cx).focus_handle(cx));
        view.context().update(|window, cx| {
            opener.focus(window, cx);
            page.update(cx, |fixture, cx| fixture.new_dialog(0, true, window, cx));
        });
        view.settle();
        assert!(view.read(|fixture, window, _| fixture.stops[0].is_focused(window)));

        if hide_panel_first {
            page.update(view.context(), |fixture, cx| {
                fixture.show_panels[0] = false;
                cx.notify();
            });
            view.settle();
        }
        page.update(view.context(), |fixture, cx| {
            fixture.show_field = !remove_opener;
            fixture.show_following = !remove_opener;
            fixture.dialogs[0] = None;
            cx.notify();
        });
        view.settle();
        assert_eq!(
            view.read(|_, window, cx| window.focused(cx)),
            (!remove_opener).then_some(opener),
            "hide_panel_first={hide_panel_first}, remove_opener={remove_opener}"
        );
    }
}

#[gpui::test]
fn an_open_dialog_rebinds_and_keeps_or_recovers_native_focus(cx: &mut TestAppContext) {
    for replace_panel in [false, true] {
        let mut view = mount(cx, FocusFlow::new);
        let page = view.root().clone();
        view.context().update(|window, cx| {
            page.update(cx, |fixture, cx| fixture.new_dialog(0, true, window, cx));
        });
        view.settle();

        // Restyling the open surface keeps its currently focused descendant.
        let second = view.read(|fixture, _, _| fixture.second_stops[0].clone());
        view.context().update(|window, cx| second.focus(window, cx));
        page.update(view.context(), |_, cx| cx.notify());
        view.settle();
        assert!(view.read(|_, window, _| second.is_focused(window)));

        // Rebinding after a blur or a programmatic focus outside recovers the focus trap.
        for focus_outside in [false, true] {
            view.context().update(|window, cx| {
                page.update(cx, |fixture, cx| {
                    if focus_outside {
                        fixture.field.read(cx).focus_handle(cx).focus(window, cx);
                    } else {
                        window.blur(cx);
                    }
                    if replace_panel {
                        fixture.panels[0] = cx.focus_handle();
                        fixture.stops[0] = cx.focus_handle().tab_stop(true);
                        fixture.second_stops[0] = cx.focus_handle().tab_stop(true);
                    }
                    cx.notify();
                });
            });
            view.settle();
            assert!(
                view.read(|fixture, window, cx| fixture.panels[0].contains_focused(window, cx)),
                "replace_panel={replace_panel}, focus_outside={focus_outside}"
            );
        }
    }
}

#[gpui::test]
fn reopening_a_dialog_while_another_is_open_does_not_create_a_focus_return_cycle(
    cx: &mut TestAppContext,
) {
    use crate::popups::PopupChangeOptions;

    for (first_mounts_open, middle) in [(true, 0), (false, 0), (true, 1)] {
        let mut view = mount(cx, FocusFlow::new);
        let page = view.root().clone();
        let opener = view.read(|fixture, _, cx| fixture.field.read(cx).focus_handle(cx));
        view.context().update(|window, cx| opener.focus(window, cx));
        for index in 0..=middle + 1 {
            view.context().update(|window, cx| {
                page.update(cx, |fixture, cx| {
                    fixture.new_dialog(index, first_mounts_open && index == 0, window, cx);
                    fixture.dialogs[index].as_ref().unwrap().api().set_open(
                        true,
                        PopupChangeOptions::default(),
                        window,
                        cx,
                    );
                });
            });
            view.settle();
            assert!(view.read(|fixture, window, _| fixture.stops[index].is_focused(window)));
        }
        for open in [false, true, false] {
            view.context().update(|window, cx| {
                page.update(cx, |fixture, cx| {
                    assert!(fixture.dialogs[middle].as_ref().unwrap().api().set_open(
                        open,
                        PopupChangeOptions::default(),
                        window,
                        cx,
                    ));
                });
            });
            view.settle();
        }
        for _ in 0..=middle {
            view.keys("escape");
        }
        assert!(view.read(|fixture, window, _| {
            fixture
                .dialogs
                .iter()
                .flatten()
                .all(|dialog| !dialog.api().is_open())
                && opener.is_focused(window)
        }));
    }
}

#[gpui::test]
fn a_dialog_child_remains_usable_when_its_parent_becomes_modal(cx: &mut TestAppContext) {
    use crate::popups::PopupChangeOptions;

    for child_modal in [Modal::Full, Modal::None] {
        let mut view = mount(cx, |window, cx| {
            let mut flow = FocusFlow::new(window, cx);
            flow.dialogs[0] = Some(Dialog::new(
                DialogOptions {
                    default_open: true,
                    modal: Modal::None,
                    ..Default::default()
                },
                window,
                cx,
            ));
            flow.dialogs[1] = Some(Dialog::new(
                DialogOptions {
                    modal: child_modal,
                    ..Default::default()
                },
                window,
                cx,
            ));
            flow.dialogs[1]
                .as_ref()
                .unwrap()
                .set_parent(flow.dialogs[0].as_ref().unwrap().api());
            flow
        });
        let page = view.root().clone();
        view.context().update(|window, cx| {
            page.update(cx, |fixture, cx| {
                fixture.dialogs[1].as_ref().unwrap().api().set_open(
                    true,
                    PopupChangeOptions::default(),
                    window,
                    cx,
                );
            });
        });
        view.settle();
        assert!(view.read(|flow, window, _| flow.stops[1].is_focused(window)));
        view.context().update(|window, cx| {
            page.update(cx, |fixture, cx| {
                fixture.dialogs[0].as_ref().unwrap().configure(
                    DialogOptions {
                        modal: Modal::Full,
                        ..Default::default()
                    },
                    window,
                    cx,
                );
            });
        });
        view.settle();
        assert!(view.read(|flow, window, _| flow.stops[1].is_focused(window)));
        view.keys("escape");
        assert!(view.read(|flow, window, _| {
            flow.dialogs[0].as_ref().unwrap().api().is_open()
                && !flow.dialogs[1].as_ref().unwrap().api().is_open()
                && flow.stops[0].is_focused(window)
        }));
    }
}

#[gpui::test]
fn a_trigger_press_returns_to_its_trigger_after_an_earlier_mounted_open(cx: &mut TestAppContext) {
    for earlier_open in [false, true] {
        let mut view = mount(cx, |window, cx| {
            let mut flow = FocusFlow::new(window, cx);
            flow.show_trigger = true;
            flow.prevent_pointer_focus = true;
            if !earlier_open {
                flow.new_dialog(0, false, window, cx);
            }
            flow
        });
        let page = view.root().clone();
        let field = view.read(|flow, _, cx| flow.field.read(cx).focus_handle(cx));
        view.context().update(|window, cx| field.focus(window, cx));
        if earlier_open {
            view.context().update(|window, cx| {
                page.update(cx, |flow, cx| flow.new_dialog(0, true, window, cx));
            });
            view.settle();
            view.keys("escape");
            assert!(view.read(|_, window, _| field.is_focused(window)));
        }
        let trigger = view.part("focus-flow-trigger").unwrap();
        view.click(trigger, Default::default());
        assert!(view.read(|flow, _, _| flow.dialogs[0].as_ref().unwrap().api().is_open()));
        view.keys("escape");
        assert!(view.read(|flow, window, _| flow.trigger.is_focused(window)));
    }
}
