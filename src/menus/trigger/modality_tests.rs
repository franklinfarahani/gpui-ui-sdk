use crate::{
    testing::mount,
    token_input::TokenInput,
    trigger_menu::{
        TriggerDefinition, TriggerMenu, TriggerMenuContent, TriggerMenuDataItem,
        TriggerMenuOptions, TriggerMenuParts,
    },
};
use gpui::{
    Bounds, Context, Entity, Focusable, KeyDownEvent, Modifiers, Pixels, Render, TestAppContext,
    Window, canvas, div, point, prelude::*, px,
};
use std::{cell::Cell, rc::Rc};

struct Mentions {
    editor: Entity<TokenInput>,
    menu: Entity<TriggerMenu>,
}

impl Render for Mentions {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let editor = self.editor.clone();
        let menu = self.menu.clone();
        div()
            .id("modality-mentions")
            .capture_key_down(move |event: &KeyDownEvent, window, cx| {
                if editor.read(cx).focus_handle(cx).is_focused(window)
                    && menu.update(cx, |menu, cx| menu.handle_key(&event.keystroke, cx))
                {
                    window.prevent_default();
                    cx.stop_propagation();
                }
            })
            .child(self.editor.clone())
            .child(self.menu.clone())
    }
}

#[gpui::test]
fn trigger_menu_modality_follows_editor_and_pointer_on_the_active_suggestion(
    cx: &mut TestAppContext,
) {
    let modality = Rc::new(Cell::new(None));
    let highlight = Rc::new(Cell::new([false; 2]));
    let ada = Rc::new(Cell::new(None::<Bounds<Pixels>>));
    let (rendered, choices, measured) = (modality.clone(), highlight.clone(), ada.clone());
    let mut view = mount(cx, move |window, cx| {
        let editor = cx.new(|cx| TokenInput::new("Message", Vec::new(), window, cx));
        let focus = editor.read(cx).focus_handle(cx);
        let menu = cx.new(|cx| {
            let mut menu = TriggerMenu::from_options(
                "People",
                focus,
                TriggerMenuOptions {
                    triggers: vec![TriggerDefinition::new(
                        "@",
                        vec![
                            TriggerMenuDataItem::new("ada", "Ada"),
                            TriggerMenuDataItem::new("bea", "Bea"),
                        ],
                    )],
                    ..Default::default()
                },
                window,
                cx,
            )
            .content(TriggerMenuContent::new(Default::default(), move |state| {
                rendered.set(state.modality);
                div().w(px(144.))
            }))
            .parts(TriggerMenuParts {
                item: Rc::new(move |item, state| {
                    let is_ada = item.value == "ada";
                    let mut active = choices.get();
                    active[usize::from(!is_ada)] = state.highlighted;
                    choices.set(active);
                    let measured = measured.clone();
                    div()
                        .relative()
                        .w(px(144.))
                        .h(px(28.))
                        .child(item.label.clone())
                        .children(is_ada.then(|| {
                            canvas(
                                move |bounds, _, _| measured.set(Some(bounds)),
                                |_, (), _, _| {},
                            )
                            .absolute()
                            .inset_0()
                        }))
                }),
                ..Default::default()
            });
            menu.follow_token_editor(Some(&editor), cx);
            menu
        });
        Mentions { editor, menu }
    });
    let (editor, menu) = view.read(|view, _, _| (view.editor.clone(), view.menu.clone()));
    view.context().update(|window, cx| {
        window.activate_window();
        editor.read(cx).focus_handle(cx).focus(window, cx);
    });
    view.settle();
    view.type_text("@");
    view.settle();
    assert!(view.read(|_, _, cx| menu.read(cx).is_open()));
    assert_eq!(modality.get(), Some("keyboard"));
    assert_eq!(highlight.get(), [true, false]);

    let move_on_ada = |view: &mut crate::testing::Mounted<Mentions>| {
        let bounds = ada.get().expect("measured Ada row");
        for at in [bounds.center() - point(px(8.), px(0.)), bounds.center()] {
            view.context()
                .simulate_mouse_move(at, None, Modifiers::none());
        }
        view.settle();
    };
    move_on_ada(&mut view);
    assert_eq!(modality.get(), Some("pointer"));
    assert_eq!(highlight.get(), [true, false]);
    assert!(view.read(|_, window, cx| editor.read(cx).focus_handle(cx).is_focused(window)));

    view.keys("down");
    view.settle();
    assert_eq!(modality.get(), Some("keyboard"));
    assert_eq!(highlight.get(), [false, true]);

    move_on_ada(&mut view);
    assert_eq!(modality.get(), Some("pointer"));
    view.keys("escape");
    view.settle();
    assert!(!view.read(|_, _, cx| menu.read(cx).is_open()));
    view.keys("backspace");
    view.type_text("@");
    view.settle();
    assert!(view.read(|_, _, cx| menu.read(cx).is_open()));
    assert_eq!(modality.get(), Some("keyboard"));
    assert_eq!(highlight.get(), [true, false]);
}
