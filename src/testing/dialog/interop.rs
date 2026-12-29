use super::{focus::FocusFlow, mount};
use crate::{
    dialog::{Dialog, DialogOptions},
    popover::{
        Popover, PopoverContent, PopoverContentProps, PopoverOptions, PopoverTrigger,
        PopoverTriggerProps,
    },
    popups::popup_title,
};
use gpui::{
    AppContext, Context, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement,
    ParentElement, Render, Role, StatefulInteractiveElement, Styled, TestAppContext, Window, div,
    px,
};

struct MenuOpener {
    menu: Entity<crate::menu::Menu>,
    dialog: Entity<FocusFlow>,
    show_menu: bool,
    show_dialog_view: bool,
}

impl MenuOpener {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        use crate::menu::{Menu, MenuItem, MenuOptions, MenuParts};
        use std::rc::Rc;

        let dialog = cx.new(|cx| {
            let mut view = FocusFlow::new(window, cx);
            view.show_field = false;
            view
        });
        let opener = dialog.downgrade();
        let app = window.to_async(cx);
        let menu = cx.new(|cx| {
            Menu::from_options(
                "Row actions",
                MenuOptions {
                    items: vec![MenuItem::action("remove", "Remove").into()],
                    on_action: Some(Rc::new(move |_, _| {
                        let opener = opener.clone();
                        app.spawn(async move |cx| {
                            _ = cx.update(|window, cx| {
                                _ = opener
                                    .update(cx, |flow, cx| flow.new_dialog(0, true, window, cx));
                            });
                        })
                        .detach();
                        None
                    })),
                    ..Default::default()
                },
                window,
                cx,
            )
            .parts(MenuParts {
                trigger: Rc::new(|state| div().w(px(140.)).h(px(32.)).child(state.label)),
                content: Rc::new(|_| div().w(px(140.))),
                item: Rc::new(|state| div().h(px(32.)).child(state.item.label)),
                ..Default::default()
            })
        });
        Self {
            menu,
            dialog,
            show_menu: true,
            show_dialog_view: true,
        }
    }
}

impl Render for MenuOpener {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .children(self.show_menu.then(|| self.menu.clone()))
            .children(self.show_dialog_view.then(|| self.dialog.clone()))
    }
}

#[gpui::test]
fn a_dialog_mounted_open_from_a_menu_returns_to_the_menus_trigger(cx: &mut TestAppContext) {
    let mut view = mount(cx, MenuOpener::new);
    let opener = view.read(|fixture, _, cx| fixture.menu.read(cx).focus_handle(cx));
    view.context().update(|window, cx| opener.focus(window, cx));
    view.keys("enter enter");
    assert!(view.read(|fixture, window, cx| fixture.dialog.read(cx).stops[0].is_focused(window)));
    view.keys("escape");
    assert!(view.read(|_, window, _| opener.is_focused(window)));
}

#[gpui::test]
fn removing_dialog_and_menu_focuses_only_a_remaining_row(cx: &mut TestAppContext) {
    for next_row_stays in [false, true] {
        let mut view = mount(cx, MenuOpener::new);
        let page = view.root().clone();
        let opener = view.read(|fixture, _, cx| fixture.menu.read(cx).focus_handle(cx));
        view.context().update(|window, cx| opener.focus(window, cx));
        view.keys("enter enter");
        assert!(
            view.read(|fixture, window, cx| fixture.dialog.read(cx).stops[0].is_focused(window))
        );
        page.update(view.context(), |page, cx| {
            page.show_menu = false;
            page.show_dialog_view = next_row_stays;
            page.dialog.update(cx, |flow, cx| {
                flow.dialogs[0] = None;
                cx.notify();
            });
            cx.notify();
        });
        view.settle();
        assert!(!view.read(|_, window, _| opener.is_rendered(window)));
        assert!(view.read(|fixture, window, cx| {
            if next_row_stays {
                fixture.dialog.read(cx).following.is_focused(window)
            } else {
                window.focused(cx).is_none()
            }
        }));
    }
}

struct CarouselBackground {
    dialog: Entity<FocusFlow>,
    slide: FocusHandle,
    activations: usize,
}

impl Render for CarouselBackground {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        use crate::carousel::{
            Carousel, CarouselContent, CarouselItem, CarouselOptions, CarouselViewport,
        };

        div()
            .size_full()
            .child(
                Carousel::new(CarouselOptions::default()).child(
                    CarouselViewport::new().w(px(110.)).h(px(64.)).child(
                        CarouselContent::new().flex().w(px(220.)).children([
                            CarouselItem::new("one").w(px(110.)).flex_none().child(
                                div()
                                    .id("slide-first")
                                    .debug_selector(|| "slide-first".to_string())
                                    .track_focus(&self.slide)
                                    .role(Role::Button)
                                    .aria_label("One")
                                    .size_full()
                                    .on_click(cx.listener(|view, _, _, _| view.activations += 1))
                                    .child("One"),
                            ),
                            CarouselItem::new("two")
                                .w(px(110.))
                                .flex_none()
                                .child("Two"),
                        ]),
                    ),
                ),
            )
            .child(
                div()
                    .id("notification")
                    .role(Role::Status)
                    .aria_label("Saved"),
            )
            .child(self.dialog.clone())
    }
}

#[gpui::test]
fn dialog_blocks_carousel_interaction_and_keeps_the_status_region_available(
    cx: &mut TestAppContext,
) {
    let mut view = mount(cx, |window, cx| {
        let dialog = cx.new(|cx| {
            let mut view = FocusFlow::new(window, cx);
            view.show_field = false;
            view
        });
        CarouselBackground {
            dialog,
            slide: cx.focus_handle().tab_stop(true),
            activations: 0,
        }
    });
    let (dialog, opener) = view.read(|view, _, _| (view.dialog.clone(), view.slide.clone()));
    let slide = view.part("slide-first").unwrap();
    view.context().update(|window, cx| {
        opener.focus(window, cx);
        dialog.update(cx, |view, cx| {
            view.dialogs[0] = Some(Dialog::new(
                DialogOptions {
                    default_open: true,
                    close_on_outside_press: Some(false),
                    ..Default::default()
                },
                window,
                cx,
            ));
            cx.notify();
        });
    });
    view.settle();
    view.click(slide, Default::default());
    view.keys("tab shift-tab");
    assert!(view.read(|fixture, window, cx| {
        let dialog = fixture.dialog.read(cx);
        fixture.activations == 0 && dialog.panels[0].contains_focused(window, cx)
    }));
    let tree = view.accessibility_tree().unwrap();
    assert!(
        tree["nodes"]
            .as_object()
            .unwrap()
            .values()
            .any(|node| { node["aria"]["role"] == "Status" && node["aria"]["label"] == "Saved" })
    );
    view.keys("escape");
    assert!(view.read(|_, window, _| opener.is_focused(window)));
    view.click(slide, Default::default());
    assert_eq!(view.read(|fixture, _, _| fixture.activations), 1);
}

struct PopoverOpener {
    root: Popover,
    dialog: Entity<FocusFlow>,
    trigger: [FocusHandle; 2],
    panel: FocusHandle,
    remove: FocusHandle,
    show_grace: bool,
}

impl Render for PopoverOpener {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let fallbacks = ["Ada", "Grace"];
        let mut page = div().size_full();
        for (index, label) in fallbacks.into_iter().enumerate() {
            if index == 1 && !self.show_grace {
                continue;
            }
            page = page.child(PopoverTrigger::bind(
                Some(&self.root),
                label.into(),
                self.trigger[index].clone(),
                None,
                PopoverTriggerProps {
                    label: Some(label.into()),
                    ..Default::default()
                },
                window,
                cx,
                move |_| div().w(px(80.)).h(px(32.)).child(label),
            ));
        }
        let remove = self.remove.clone();
        let title = self.root.api().popup.clone();
        page.children(PopoverContent::bind(
            &self.root,
            self.panel.clone(),
            PopoverContentProps::default(),
            window,
            cx,
            move |_| {
                div()
                    .w(px(120.))
                    .h(px(48.))
                    .child(popup_title(&title, "Actions", div().child("Actions")))
                    .child(
                        div()
                            .id("delete")
                            .track_focus(&remove)
                            .role(Role::Button)
                            .aria_label("Delete"),
                    )
            },
        ))
        .child(self.dialog.clone())
    }
}

#[gpui::test]
fn dialog_from_a_popover_returns_focus_after_its_removed_trigger(cx: &mut TestAppContext) {
    use crate::popups::PopupChangeOptions;

    let mut view = mount(cx, |window, cx| {
        let dialog = cx.new(|cx| {
            let mut view = FocusFlow::new(window, cx);
            view.show_field = false;
            view
        });
        PopoverOpener {
            root: Popover::new(PopoverOptions::default(), window, cx),
            dialog,
            trigger: std::array::from_fn(|_| cx.focus_handle().tab_stop(true)),
            panel: cx.focus_handle(),
            remove: cx.focus_handle().tab_stop(true),
            show_grace: true,
        }
    });
    let page = view.root().clone();
    let (grace, remove, dialog) = view.read(|page, _, _| {
        (
            page.trigger[1].clone(),
            page.remove.clone(),
            page.dialog.clone(),
        )
    });
    view.context().update(|window, cx| grace.focus(window, cx));
    view.keys("enter");
    view.context().update(|window, cx| remove.focus(window, cx));
    assert!(
        view.read(|page, window, _| {
            page.root.api().is_open() && page.remove.is_focused(window)
        })
    );
    view.context().update(|window, cx| {
        dialog.update(cx, |view, cx| view.new_dialog(0, true, window, cx));
    });
    view.settle();
    assert!(view.read(|page, window, cx| page.dialog.read(cx).stops[0].is_focused(window)));
    view.context().update(|window, cx| {
        page.update(cx, |page, cx| {
            page.root
                .api()
                .set_open(false, PopupChangeOptions::default(), window, cx);
            page.show_grace = false;
            cx.notify();
        });
    });
    view.settle();
    view.keys("escape");
    assert!(view.read(|page, window, cx| {
        let dialog = page.dialog.read(cx);
        !dialog.dialogs[0].as_ref().unwrap().api().is_open() && dialog.following.is_focused(window)
    }));
}
