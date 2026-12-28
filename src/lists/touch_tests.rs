use crate::{
    autocomplete::{Autocomplete, AutocompleteOptions},
    combobox::{Combobox, ComboboxOptions, ComboboxParts, ComboboxSelection},
    kernel::ChangeReason,
    lists::{ListData, ListItem},
    testing::{Mounted, mount},
};
use gpui::{
    App, Context, Entity, IntoElement, Modifiers, MouseButton, Pixels, Point, Render, SharedString,
    TestAppContext, TouchDragEvent, TouchEvent, TouchId, TouchPhase, Window, canvas, div,
    prelude::*, px,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

#[derive(Clone, Copy, Debug)]
enum Kind {
    Combobox,
    PopupEditor,
    Autocomplete,
}

#[derive(Clone)]
enum Field {
    Combobox(Entity<Combobox>),
    Autocomplete(Entity<Autocomplete>),
}

impl Field {
    fn focus(&self, window: &mut Window, cx: &mut App) {
        match self {
            Self::Combobox(field) => field.update(cx, |field, cx| field.focus(window, cx)),
            Self::Autocomplete(field) => field.update(cx, |field, cx| field.focus(window, cx)),
        }
    }

    fn open(&self, cx: &App) -> bool {
        match self {
            Self::Combobox(field) => field.read(cx).is_open(),
            Self::Autocomplete(field) => field.read(cx).is_open(cx),
        }
    }
}

impl Render for Field {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        match self {
            Self::Combobox(field) => field.clone().into_any_element(),
            Self::Autocomplete(field) => field.clone().into_any_element(),
        }
    }
}

type Hit = Rc<Cell<Option<Point<Pixels>>>>;

fn parts(apple: Hit) -> ComboboxParts {
    ComboboxParts {
        item: Rc::new(move |item| {
            let apple = apple.clone();
            div()
                .relative()
                .h(px(32.))
                .child(item.label.clone())
                .children((item.label == "Apple").then(|| {
                    canvas(
                        move |bounds, _, _| apple.set(Some(bounds.center())),
                        |_, (), _, _| {},
                    )
                    .absolute()
                    .inset_0()
                }))
        }),
        ..Default::default()
    }
}

#[derive(Clone, Default)]
struct Events {
    open: Rc<RefCell<Vec<(bool, ChangeReason)>>>,
    value: Rc<RefCell<Vec<(String, ChangeReason)>>>,
}

struct Case {
    view: Mounted<Field>,
    apple: Point<Pixels>,
    events: Events,
    kind: Kind,
}

fn shown(cx: &mut TestAppContext, kind: Kind) -> Case {
    let hit = Hit::default();
    let events = Events::default();
    let (apple, heard) = (hit.clone(), events.clone());
    let items: ListData = Rc::from([
        ListItem::new("apple", "Apple").into(),
        ListItem::new("banana", "Banana").into(),
    ]);
    let mut view = mount(cx, move |_, cx| match kind {
        Kind::Combobox | Kind::PopupEditor => Field::Combobox(cx.new(|cx| {
            let options = ComboboxOptions::default()
                .default_open(matches!(kind, Kind::PopupEditor))
                .items(items)
                .on_open_change(move |open, details| {
                    heard.open.borrow_mut().push((*open, details.reason.into()))
                })
                .on_value_change(move |value, details| {
                    let ComboboxSelection::Single(Some(value)) = value else {
                        panic!("expected one chosen fruit, got {value:?}");
                    };
                    let value = value.get::<SharedString>().unwrap().to_string();
                    heard
                        .value
                        .borrow_mut()
                        .push((value, details.reason.into()));
                });
            let mut field = Combobox::new(options, cx);
            let mut parts = parts(apple);
            if matches!(kind, Kind::PopupEditor) {
                parts.input_placement = crate::combobox::ComboboxInputPlacement::Popup;
                parts.trigger = Some(Rc::new(|_, button| div().child(button.child("Fruit"))));
            }
            field.set_parts(parts, cx);
            field
        })),
        Kind::Autocomplete => Field::Autocomplete(cx.new(|cx| {
            let options = AutocompleteOptions {
                items,
                label: Some("Fruit".into()),
                ..Default::default()
            }
            .on_open_change(move |open, details| {
                heard.open.borrow_mut().push((*open, details.reason.into()))
            })
            .on_value_change(move |text, details| {
                heard
                    .value
                    .borrow_mut()
                    .push((text.to_string(), details.reason.into()))
            });
            let mut field = Autocomplete::new(options, cx);
            field.set_parts(parts(apple), cx);
            field
        })),
    });
    let root = view.root().clone();
    view.context().update(|window, cx| {
        window.activate_window();
        root.read(cx).clone().focus(window, cx);
    });
    view.settle();
    view.context().simulate_keystrokes("down");
    view.settle();
    assert!(
        view.read(|field, _, cx| field.open(cx)),
        "{kind:?} starts open"
    );
    assert!(
        events.value.borrow().is_empty(),
        "{kind:?} opens without choosing"
    );
    events.open.borrow_mut().clear();
    Case {
        view,
        apple: hit.get().expect("mounted Apple bounds"),
        events,
        kind,
    }
}

impl Case {
    fn touch(&mut self, phase: TouchPhase) {
        self.view.context().simulate_event(TouchEvent {
            id: TouchId(1),
            phase,
            position: self.apple,
            ..Default::default()
        });
        self.view.context().run_until_parked();
    }

    fn cancel(&mut self) {
        // GPUI forwards cancellation for a claimed drag. An unclaimed
        // tap can cancel without emitting a mouse-path drag event.
        self.view.context().simulate_event(TouchDragEvent {
            phase: TouchPhase::Cancelled,
            start_position: self.apple,
            position: self.apple,
        });
        self.touch(TouchPhase::Cancelled);
        self.view.settle();
    }

    fn blur(&mut self) {
        self.view.context().update(|window, cx| window.blur(cx));
        self.view.settle();
    }

    fn refocus(&mut self) {
        let root = self.view.root().clone();
        self.view
            .context()
            .update(|window, cx| root.read(cx).clone().focus(window, cx));
        self.view.settle();
    }

    fn advance(&mut self, ms: u64) {
        self.view
            .context()
            .executor()
            .advance_clock(Duration::from_millis(ms));
        self.view.settle();
    }

    fn assert_open(&mut self) {
        assert!(
            self.view.read(|field, _, cx| field.open(cx)),
            "{:?}",
            self.kind
        );
        assert!(self.events.open.borrow().is_empty(), "{:?}", self.kind);
    }

    fn assert_blurred_without_choice(&mut self) {
        assert!(
            !self.view.read(|field, _, cx| field.open(cx)),
            "{:?}",
            self.kind
        );
        assert_eq!(
            *self.events.open.borrow(),
            [(false, ChangeReason::FocusOut)],
            "{:?}",
            self.kind
        );
        assert!(self.events.value.borrow().is_empty(), "{:?}", self.kind);
    }
}

fn each_editor(cx: &mut TestAppContext, test: impl Fn(&mut Case)) {
    for kind in [Kind::Combobox, Kind::Autocomplete, Kind::PopupEditor] {
        test(&mut shown(cx, kind));
    }
}

#[gpui::test]
fn list_touch_tap_chooses_the_item_after_editor_blur(cx: &mut TestAppContext) {
    each_editor(cx, |case| {
        case.touch(TouchPhase::Started);
        case.blur();
        case.assert_open();
        case.touch(TouchPhase::Ended);
        case.view.settle();
        let chosen = match case.kind {
            Kind::Combobox | Kind::PopupEditor => "apple",
            Kind::Autocomplete => "Apple",
        };
        assert_eq!(
            *case.events.value.borrow(),
            [(chosen.to_owned(), ChangeReason::ItemPress)]
        );
    });
}

#[gpui::test]
fn list_touch_cancel_closes_after_editor_blur_without_choosing(cx: &mut TestAppContext) {
    each_editor(cx, |case| {
        case.touch(TouchPhase::Started);
        case.blur();
        case.assert_open();
        case.cancel();
        case.assert_blurred_without_choice();
    });
}

#[gpui::test]
fn list_touch_cancel_keeps_the_list_open_if_editor_focus_returns(cx: &mut TestAppContext) {
    each_editor(cx, |case| {
        case.touch(TouchPhase::Started);
        case.blur();
        case.refocus();
        case.cancel();
        case.assert_open();
        assert!(case.events.value.borrow().is_empty());
    });
}

#[gpui::test]
fn list_touch_without_an_end_times_out_after_editor_blur(cx: &mut TestAppContext) {
    each_editor(cx, |case| {
        case.touch(TouchPhase::Started);
        case.blur();
        case.advance(500);
        case.assert_open();
        case.advance(1000);
        case.assert_blurred_without_choice();
        case.touch(TouchPhase::Cancelled);
    });
}

#[gpui::test]
fn list_mouse_press_does_not_defer_editor_blur(cx: &mut TestAppContext) {
    each_editor(cx, |case| {
        case.view
            .context()
            .simulate_mouse_down(case.apple, MouseButton::Left, Modifiers::none());
        case.blur();
        case.assert_blurred_without_choice();
        case.view
            .context()
            .simulate_mouse_up(case.apple, MouseButton::Left, Modifiers::none());
        case.view.settle();
        assert!(case.events.value.borrow().is_empty());
    });
}

#[gpui::test]
fn list_editor_blur_without_a_press_closes_immediately(cx: &mut TestAppContext) {
    each_editor(cx, |case| {
        case.blur();
        case.assert_blurred_without_choice();
    });
}

#[gpui::test]
fn list_touch_scroll_resolves_the_held_blur_without_a_tap(cx: &mut TestAppContext) {
    each_editor(cx, |case| {
        case.touch(TouchPhase::Started);
        case.blur();
        case.assert_open();
        case.view.context().simulate_event(TouchEvent {
            id: TouchId(1),
            phase: TouchPhase::Moved,
            position: case.apple + gpui::point(px(0.), px(60.)),
            ..Default::default()
        });
        case.view.settle();
        case.assert_blurred_without_choice();
        case.touch(TouchPhase::Cancelled);
    });
}

#[gpui::test]
fn an_old_touch_timeout_cannot_close_a_reopened_list(cx: &mut TestAppContext) {
    let mut case = shown(cx, Kind::Combobox);
    case.touch(TouchPhase::Started);
    case.blur();
    case.assert_open();
    let Field::Combobox(combo) = case.view.read(|field, _, _| field.clone()) else {
        unreachable!()
    };
    combo.update_in(case.view.context(), |combo, window, cx| {
        assert!(combo.close(Default::default(), window, cx));
        assert!(combo.set_open(true, Default::default(), window, cx));
    });
    case.events.open.borrow_mut().clear();
    case.advance(1500);
    case.assert_open();
    case.touch(TouchPhase::Cancelled);
}

#[gpui::test]
fn touching_an_item_does_not_delay_a_move_to_another_control(cx: &mut TestAppContext) {
    each_editor(cx, |case| {
        case.touch(TouchPhase::Started);
        let target = case.view.context().update(|window, cx| {
            let target = cx.focus_handle();
            target.focus(window, cx);
            target
        });
        case.view.settle();
        case.assert_blurred_without_choice();
        case.touch(TouchPhase::Cancelled);
        drop(target);
    });
}

#[gpui::test]
fn another_press_resolves_a_pending_editor_blur(cx: &mut TestAppContext) {
    each_editor(cx, |case| {
        case.touch(TouchPhase::Started);
        case.blur();
        case.assert_open();
        // A second press ends the wait for the first click, even if GPUI
        // discarded the first pending touch without emitting a drag cancel.
        case.touch(TouchPhase::Cancelled);
        case.touch(TouchPhase::Started);
        case.view.settle();
        case.assert_blurred_without_choice();
        case.touch(TouchPhase::Cancelled);
    });
}
