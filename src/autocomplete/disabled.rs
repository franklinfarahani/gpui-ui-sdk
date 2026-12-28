use super::*;
use crate::{
    agent::{Access, Agent},
    combobox::ComboboxPresentation,
    field::FieldSet,
    lists::ListItem,
    page::AgentStep,
};
use gpui::{IntoElement, Modifiers, TestAppContext, div, prelude::*, px};
use std::cell::Cell;

struct Fruit {
    combo: Entity<Combobox>,
    autocomplete: Option<Entity<Autocomplete>>,
    inherited: bool,
    after: gpui::FocusHandle,
}

impl Render for Fruit {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let control = match &self.autocomplete {
            Some(editor) => editor.clone().into_any_element(),
            None => Combobox::bind(&self.combo),
        };
        div()
            .child(FieldSet::new().disabled(self.inherited).child(control))
            .child(
                div()
                    .id("after")
                    .track_focus(&self.after)
                    .tab_stop(true)
                    .child("After"),
            )
    }
}

#[gpui::test]
async fn editable_suggestions_guard_inline_trigger_editor_and_agent_under_both_disable_sources(
    app: &mut TestAppContext,
) {
    for free_text in [false, true] {
        let input = Rc::new(Cell::new(None));
        let trigger = Rc::new(Cell::new(None));
        let parts = ComboboxParts {
            input: Rc::new({
                let input = input.clone();
                move |editor| {
                    let input = input.clone();
                    div()
                        .debug_selector(|| "fruit-input".into())
                        .w(px(160.))
                        .child(editor.with_state(move |editor, state| {
                            input.set(Some(state.disabled));
                            editor
                        }))
                }
            }),
            trigger: Some(Rc::new({
                let trigger = trigger.clone();
                move |state, button| {
                    trigger.set(Some(state.disabled));
                    div()
                        .debug_selector(|| "fruit-trigger".into())
                        .child(button.render(move |mut props, button, _, _| {
                            assert_eq!(button.disabled, state.disabled);
                            assert_eq!(props.attrs_mut().disabled, state.disabled);
                            assert_eq!(props.attrs_mut().expanded, Some(state.open));
                            props.apply(div().w(px(64.)).h(px(28.)).child("Open"))
                        }))
                }
            })),
            ..Default::default()
        };
        let items: ListData = Rc::from([ListItem::new("apple", "Apple").into()]);
        let (view, cx) = app.add_window_view(|_, cx| {
            let (combo, autocomplete) = if free_text {
                let editor = cx.new(|cx| {
                    Autocomplete::new(
                        AutocompleteOptions {
                            label: Some("Fruit".into()),
                            items,
                            presentation: Some(ComboboxPresentation::Popover),
                            ..Default::default()
                        },
                        cx,
                    )
                });
                (editor.read(cx).suggestions.clone(), Some(editor))
            } else {
                let mut options = ComboboxOptions::default().items(items);
                options.label = Some("Fruit".into());
                options.presentation = Some(ComboboxPresentation::Popover);
                (cx.new(|cx| Combobox::new(options, cx)), None)
            };
            combo.update(cx, |combo, cx| combo.set_parts(parts, cx));
            Fruit {
                combo,
                autocomplete,
                inherited: true,
                after: cx.focus_handle().tab_stop(true),
            }
        });
        cx.update(|window, _| window.activate_window());
        crate::testing::settle(cx);
        let combo = view.read_with(cx, |view, _| view.combo.clone());
        let autocomplete = view.read_with(cx, |view, _| view.autocomplete.clone());
        let agent = cx.new(|cx| {
            let mut agent = Agent::new(12);
            if let Some(editor) = &autocomplete {
                agent.track(editor, Access::Interactive, cx);
            } else {
                agent.track(&combo, Access::Interactive, cx);
            }
            agent
        });
        for (inherited, direct) in [(true, false), (false, false), (false, true), (false, false)] {
            view.update(cx, |view, cx| {
                view.inherited = inherited;
                if let Some(editor) = &view.autocomplete {
                    editor.update(cx, |editor, cx| editor.set_disabled(direct, cx));
                } else {
                    view.combo
                        .update(cx, |combo, cx| combo.set_disabled(direct, cx));
                }
                cx.notify();
            });
            crate::testing::settle(cx);
            let disabled = direct || inherited;
            assert_eq!(input.get(), Some(disabled));
            assert_eq!(trigger.get(), Some(disabled));
            let editor = combo.read_with(cx, |combo, _| combo.input_controller().editor().unwrap());
            assert_eq!(
                editor.read_with(cx, |editor, _| editor.disabled()),
                disabled
            );
            if disabled {
                let result = combo.update_in(cx, |combo, window, cx| {
                    assert!(!combo.set_open(true, Default::default(), window, cx));
                    combo.open(
                        crate::lists::ListOpenOptions {
                            reason: Some(crate::combobox::ComboboxOpenChangeReason::TriggerPress),
                            ..Default::default()
                        },
                        window,
                        cx,
                    )
                });
                assert!(!combo.read_with(cx, |combo, _| combo.is_open()));
                assert_eq!(result.await.reason, ChangeReason::TriggerPress);
                let field = cx.debug_bounds("fruit-input").unwrap().center();
                cx.simulate_click(field, Modifiers::none());
                crate::testing::settle(cx);
                assert!(!combo.read_with(cx, |combo, _| combo.is_open()));
                cx.update(|window, cx| assert!(!editor.read(cx).focus().is_focused(window)));
            }
            let at = cx.debug_bounds("fruit-trigger").unwrap().origin + gpui::point(px(5.), px(5.));
            cx.simulate_click(at, Modifiers::none());
            crate::testing::settle(cx);
            assert_eq!(combo.read_with(cx, |combo, _| combo.is_open()), !disabled);
            if !disabled {
                cx.update(|window, cx| assert!(editor.read(cx).focus().is_focused(window)));
                cx.simulate_mouse_down(at, gpui::MouseButton::Left, Modifiers::none());
                assert!(
                    combo.read_with(cx, |combo, _| combo.is_open()),
                    "pressing the trigger is not an outside press"
                );
                cx.simulate_mouse_up(at, gpui::MouseButton::Left, Modifiers::none());
                crate::testing::settle(cx);
                assert!(!combo.read_with(cx, |combo, _| combo.is_open()));
                cx.update(|window, cx| assert!(editor.read(cx).focus().is_focused(window)));
                // Check GPUI's native tab map directly. The inline button has
                // tabindex -1, so neither direction should stop on it.
                cx.update(|window, cx| {
                    window.focus_next(cx);
                    assert!(view.read(cx).after.is_focused(window));
                    window.focus_prev(cx);
                    assert!(editor.read(cx).focus().is_focused(window));
                });
            }
            assert!(!combo.read_with(cx, |combo, _| combo.is_open()));
            agent.update(cx, |agent, cx| {
                let snapshot = agent.snapshot(cx);
                assert_eq!(snapshot.len(), 1);
                assert_eq!(
                    snapshot[0].state.properties["disabled"], disabled,
                    "free text={free_text}, field={inherited}, own={direct}"
                );
                assert_eq!(snapshot[0].state.actions.is_empty(), disabled);
                let step = |action: &str, args| AgentStep {
                    r#ref: "Fruit".into(),
                    action: action.into(),
                    args,
                };
                let result = agent.act(&[step("setValue", vec!["apple".into()])], cx);
                assert_eq!(result.is_err(), disabled, "{result:?}");
                if free_text {
                    assert_eq!(
                        combo.read(cx).get_query().as_str(),
                        if disabled { "" } else { "apple" }
                    );
                } else {
                    let crate::combobox::ComboboxSelection::Single(selected) =
                        combo.read(cx).get_value()
                    else {
                        panic!("Expected single selection")
                    };
                    assert_eq!(
                        selected
                            .as_ref()
                            .and_then(|v| v.get::<SharedString>())
                            .map(SharedString::as_str),
                        (!disabled).then_some("apple")
                    );
                }
                if !disabled {
                    agent.act(&[step("clear", vec![])], cx).unwrap();
                }
            });
        }
    }
}

#[gpui::test]
async fn read_only_autocomplete_rejects_controller_open_without_a_proposal(
    app: &mut TestAppContext,
) {
    let controller = create_autocomplete_controller();
    let (_, cx) = app.add_window_view(|_, cx| {
        Autocomplete::new(
            AutocompleteOptions {
                controller: Some(controller.clone()),
                read_only: true,
                on_open_change: Some(Rc::new(|_, _| {
                    panic!("read-only suggestions must stay closed")
                })),
                ..Default::default()
            },
            cx,
        )
    });
    let result = cx.update(|window, cx| {
        assert!(!controller.set_open(true, Default::default(), window, cx));
        controller.open(
            crate::lists::ListOpenOptions {
                reason: Some(AutocompleteOpenChangeReason::TriggerPress),
                event: Some(InputEvent::Key(gpui::KeyDownEvent {
                    keystroke: gpui::Keystroke::parse("down").unwrap(),
                    is_held: false,
                    prefer_character_input: false,
                })),
                signal: None,
            },
            window,
            cx,
        )
    });
    assert!(!cx.update(|_, cx| controller.is_open(cx)));
    let result = result.await;
    assert_eq!(result.reason, ChangeReason::TriggerPress);
    assert_eq!(result.source, crate::kernel::ChangeSource::Keyboard);
}

#[gpui::test]
fn clear_visibility_tracks_locked_and_empty_editors(cx: &mut TestAppContext) {
    for (disabled, read_only, text, visible) in [
        (false, false, "Apple", true),
        (false, false, "", false),
        (true, false, "Apple", false),
        (false, true, "Apple", false),
    ] {
        let (field, cx) = cx.add_window_view(|_, cx| {
            Autocomplete::new(
                AutocompleteOptions {
                    disabled,
                    read_only,
                    default_value: Some(text.into()),
                    ..Default::default()
                },
                cx,
            )
        });
        field.read_with(cx, |field, cx| {
            for keep_mounted in [false, true] {
                let clear = AutocompleteClear(AutocompleteClearProps { keep_mounted });
                assert_eq!(
                    clear
                        .bind(crate::button::Button::new(), field.api(), cx)
                        .is_some(),
                    visible || keep_mounted
                );
            }
        });
    }
}
