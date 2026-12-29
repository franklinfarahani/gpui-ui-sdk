//! The agent API driving mounted components.

use gpui::{AppContext, TestAppContext};
use gpui_ui_sdk::{
    agent::{Access, Agent, Query, Source, State},
    page::AgentStep,
    select::{
        Select, SelectBinding, SelectContent, SelectController, SelectItem, SelectTrigger,
        SelectValue,
    },
    slider::{SliderBinding, SliderOptions},
};
use serde_json::{Value, json};

#[path = "agent/composed.rs"]
mod composed;
#[path = "agent/disclosures.rs"]
mod disclosures;
use disclosures::{Disclosure, Sections};

#[derive(Clone)]
struct Choice {
    value: Value,
    label: String,
    disabled: bool,
}

impl gpui_ui_sdk::kernel::ItemKey for Choice {
    fn item_key(&self) -> gpui::SharedString {
        self.value
            .as_str()
            .or_else(|| self.value["id"].as_str())
            .map_or_else(|| self.value.to_string().into(), gpui::SharedString::new)
    }
}

struct Picker {
    choices: Vec<Choice>,
    controller: SelectController<Choice>,
    binding: gpui::Entity<SelectBinding>,
    selected: Option<usize>,
    controlled: bool,
}

impl gpui::Render for Picker {
    fn render(
        &mut self,
        _: &mut gpui::Window,
        _: &mut gpui::Context<Self>,
    ) -> impl gpui::IntoElement {
        use gpui::prelude::*;
        let initial = self.selected.map(|i| self.choices[i].clone());
        Select::of::<Choice>()
            .controller(&self.controller)
            .items(self.choices.iter().map(|c| {
                gpui_ui_sdk::lists::ListItem::new(c.clone(), c.label.clone()).disabled(c.disabled)
            }))
            .when_else(
                self.controlled,
                |s| s.value(initial.clone()),
                |s| s.default_value(initial.clone()),
            )
            .child(SelectTrigger::new().child(SelectValue::new()))
            .child(SelectContent::new().children(self.choices.iter().map(|c| {
                SelectItem::new(c.clone())
                    .disabled(c.disabled)
                    .label(c.label.clone())
                    .child(c.label.clone())
            })))
    }
}

fn numbered_choices(labels: impl IntoIterator<Item = impl Into<String>>) -> Vec<Choice> {
    labels
        .into_iter()
        .enumerate()
        .map(|(i, label)| Choice {
            value: json!(i),
            label: label.into(),
            disabled: false,
        })
        .collect()
}

fn picker<'a>(
    cx: &'a mut TestAppContext,
    label: &'static str,
    choices: Vec<Choice>,
    selected: Option<usize>,
    controlled: bool,
) -> (
    gpui::Entity<SelectBinding>,
    SelectController<Choice>,
    &'a mut gpui::VisualTestContext,
) {
    let controller = SelectController::new();
    let (view, cx) = cx.add_window_view(|window, cx| Picker {
        choices,
        selected,
        controlled,
        controller: controller.clone(),
        binding: cx.new(|cx| {
            SelectBinding::new(label, &controller, window, cx)
                .with_item_value(|c: &Choice| c.value.clone())
        }),
    });
    cx.run_until_parked();
    (
        view.read_with(cx, |view, _| view.binding.clone()),
        controller,
        cx,
    )
}

fn step(target: &str, action: &str, value: Value) -> AgentStep {
    AgentStep {
        r#ref: target.into(),
        action: action.into(),
        args: vec![value],
    }
}

#[gpui::test]
fn agent_chooses_keyed_select_values_and_rejects_disabled_options(cx: &mut TestAppContext) {
    let standard = json!({"id":"standard","name":"Standard"});
    let express = json!({"id":"express","name":"Express"});
    let (view, controller, cx) = picker(
        cx,
        "Shipping",
        vec![
            Choice {
                value: standard.clone(),
                label: "Standard delivery".into(),
                disabled: false,
            },
            Choice {
                value: express.clone(),
                label: "Express delivery".into(),
                disabled: false,
            },
            Choice {
                value: json!({"id":"unavailable"}),
                label: "Unavailable".into(),
                disabled: true,
            },
        ],
        None,
        false,
    );
    let agent = cx.new(|_| Agent::new(8));
    agent.update(cx, |agent, cx| {
        agent.track(&view, Access::Interactive, cx);
        let snapshot = agent.snapshot(cx);
        assert_eq!(
            snapshot[0].state.items,
            ["Standard delivery", "Express delivery", "Unavailable"]
        );
        assert_eq!(
            snapshot[0].state.choice_labels.as_ref().unwrap()[1],
            (json!("express"), "Express delivery".into())
        );
        assert_eq!(
            snapshot[0].state.properties["disabledItems"],
            json!(["unavailable"])
        );
    });
    let step = |action: &str, value| AgentStep {
        r#ref: "Shipping".into(),
        action: action.into(),
        args: vec![value],
    };
    for (input, expected, value) in [
        (json!("express"), json!("Express delivery"), express),
        (
            json!("Standard delivery"),
            json!("standard"),
            standard.clone(),
        ),
    ] {
        agent.update(cx, |agent, cx| {
            agent
                .act(&[step("setValue", input), step("expect", expected)], cx)
                .unwrap();
        });
        assert_eq!(controller.get_value().unwrap().value, value);
        assert!(!controller.is_open());
    }
    agent.update(cx, |agent, cx| {
        for value in [json!("unavailable"), json!("Unavailable")] {
            assert!(
                agent
                    .act(&[step("setValue", value)], cx)
                    .unwrap_err()
                    .message
                    .contains("disabled")
            );
        }
    });
    agent.update(cx, |agent, cx| {
        let error = agent
            .act(&[step("setValue", json!("Tokyo"))], cx)
            .unwrap_err();
        assert!(error.message.contains("Standard delivery"));
        assert!(error.message.contains("Express delivery"));
        agent
            .act(&[step("setValue", json!("standard"))], cx)
            .unwrap();
    });
}

#[gpui::test]
fn agent_preserves_numeric_value_types_and_resolves_labels(cx: &mut TestAppContext) {
    let choices = [
        (json!(1), "One seat"),
        (json!("02"), "Two seats"),
        (json!(2), "Two seats, sold out"),
        (json!(-1), "Negative"),
        (json!(0.25), "Quarter"),
    ]
    .into_iter()
    .map(|(value, label)| Choice {
        disabled: value == json!(2),
        value,
        label: label.into(),
    })
    .collect();
    let (view, controller, cx) = picker(cx, "Seats", choices, None, false);
    let agent = cx.new(|_| Agent::new(8));
    agent.update(cx, |agent, cx| {
        agent.track(&view, Access::Interactive, cx);
        for (input, expected) in [
            ("Negative", json!(-1)),
            ("Quarter", json!(0.25)),
            ("Two seats", json!("02")),
            ("One seat", json!(1)),
            ("1", json!(1)),
        ] {
            agent
                .act(
                    &[
                        step("Seats", "setValue", json!(input)),
                        step("Seats", "expect", expected.clone()),
                    ],
                    cx,
                )
                .unwrap();
            assert_eq!(controller.get_value().unwrap().value, expected);
        }
    });
}

#[gpui::test]
fn native_steps_validate_stop_and_restore(cx: &mut TestAppContext) {
    let mut items = numbered_choices(["Ada", "Edsger", "Émilie"]);
    items[1].disabled = true;
    let (select, controller, cx) = picker(cx, "Host", items, Some(0), false);
    let slider = cx.new(|cx| {
        SliderBinding::new(
            "Volume",
            SliderOptions {
                max: 10.,
                default_value: Some(2.0.into()),
                ..Default::default()
            },
            |s| s,
            cx,
        )
    });
    let registry = cx.new(|cx| {
        let mut agent = Agent::new(8);
        agent.track(&select, Access::Interactive, cx);
        agent.track(&slider, Access::Interactive, cx);
        agent
    });
    registry.update(cx, |agent, cx| {
        let error = agent
            .act(
                &[
                    step("Host", "setValue", json!("emilie")),
                    step("Host", "expect", json!(2)),
                    step("Host", "expect", json!("Émilie")),
                    step("Volume", "setValue", json!(6)),
                    step("Volume", "expect", json!(6)),
                    step("Host", "setValue", json!("Edsger")),
                    step("Volume", "setValue", json!(9)),
                ],
                cx,
            )
            .unwrap_err();
        assert_eq!(error.step, 5);
        assert_eq!(slider.read(cx).get_value().as_ref()[0], 6.);
        assert_eq!(
            controller.get_value().and_then(|c| c.value.as_u64()),
            Some(2)
        );
        assert_eq!(agent.history().1, 2);
        assert_eq!(agent.history().0[0].source, Source::Agent);
        agent.seek(0, cx).unwrap();
        assert_eq!(
            controller.get_value().and_then(|c| c.value.as_u64()),
            Some(0)
        );
        assert_eq!(slider.read(cx).get_value().as_ref()[0], 2.);
        agent.seek(1, cx).unwrap();
        assert_eq!(
            controller.get_value().and_then(|c| c.value.as_u64()),
            Some(2)
        );
    });
    slider.update(cx, |s, cx| s.set_value(4., cx));
    cx.run_until_parked();
    registry.read_with(cx, |a, _| {
        let (history, n) = a.history();
        assert_eq!(n, 2);
        assert_eq!(history.len(), 2);
        assert_eq!(history[1].source, Source::User);
        assert_eq!(history[1].value, json!(4.));
    });
}

#[gpui::test]
fn disabled_controls_explain_unavailable_actions(cx: &mut TestAppContext) {
    use gpui_ui_sdk::agent::{AgentCheckbox, ToggleOptions};
    let disabled = cx.new(|cx| {
        AgentCheckbox::new(
            "Terms",
            ToggleOptions {
                disabled: true,
                ..Default::default()
            },
            cx,
        )
    });
    let agent = cx.new(|_| Agent::default());
    agent.update(cx, |a, cx| {
        let id = a.track(&disabled, Access::Interactive, cx);
        let page = a.call("snapshot", &json!({}), cx);
        assert_eq!(page[0]["disabled"], true);
        assert_eq!(page[0]["actions"], json!([]));
        let failure = a
            .act(&[step(&id, "setChecked", json!(true))], cx)
            .unwrap_err();
        assert!(failure.message.contains("takes no setChecked now"));
    });
}

#[gpui::test]
fn privacy_confirmation_and_expiry(cx: &mut TestAppContext) {
    let private = cx.new(|_| ());
    let slider = cx.new(|cx| {
        SliderBinding::new(
            "Volume",
            SliderOptions {
                max: 10.,
                default_value: Some(2.0.into()),
                ..Default::default()
            },
            |s| s,
            cx,
        )
    });
    let registry = cx.new(|cx| {
        let mut agent = Agent::new(8);
        agent.bind(
            &private,
            ("input", "Private"),
            Access::Secret,
            |_| panic!("private read"),
            |_, _, _, _| panic!("private write"),
            cx,
        );
        agent.track(&slider, Access::Confirm("Set volume".into()), cx);
        agent
    });
    registry.update(cx, |agent, cx| {
        let page = agent.snapshot(cx);
        assert_eq!(page[0].state.value, "[redacted]");
        assert!(page[0].state.actions.is_empty());
        assert!(
            agent
                .act(&[step("Private", "expect", Value::Null)], cx)
                .is_err()
        );
        let steps = [step("Volume", "setValue", json!(7))];
        assert!(agent.act(&steps, cx).is_err());
        assert_eq!(slider.read(cx).get_value().as_ref()[0], 2.);
        agent
            .act_with(
                &steps,
                |c, _| c.confirm.as_deref() == Some("Set volume"),
                cx,
            )
            .unwrap();
        assert!(agent.seek(0, cx).is_err());
        assert_eq!(slider.read(cx).get_value().as_ref()[0], 7.);
    });
    drop(slider);
    cx.run_until_parked();
    registry.read_with(cx, |agent, cx| assert_eq!(agent.snapshot(cx).len(), 1));
}

#[gpui::test]
fn drafts_coalesce_and_query_pages_are_scoped(cx: &mut TestAppContext) {
    let editor = cx.new(|_| (0, false));
    let registry = cx.new(|cx| {
        let mut agent = Agent::new(2);
        let id = agent.bind(
            &editor,
            ("number-input", "Amount"),
            Access::Interactive,
            |&(v, editing)| State {
                editing,
                items: (0..72).map(|i| format!("Row {i}")).collect(),
                ..State::writable(v)
            },
            |_, _, _, _| Err("not implemented by this test".into()),
            cx,
        );
        agent.place(&id, "Billing", false, cx);
        agent
    });
    use gpui_ui_sdk::agent::{Live, Observation};
    use std::{cell::RefCell, rc::Rc};

    let steps = Rc::new(RefCell::new(Vec::new()));
    let (_live, _visible) = cx.update(|cx| {
        let seen = steps.clone();
        let live = cx.subscribe(&registry, move |_, event: &Live, _| {
            seen.borrow_mut()
                .push((event.0.previous.clone(), event.0.value.clone()));
        });
        let visible = Agent::subscribe(
            &registry,
            Observation::Live,
            |_, _| panic!("collapsed control reached a visible listener"),
            cx,
        );
        (live, visible)
    });
    for next in [(1, true), (3, true), (3, false)] {
        editor.update(cx, |v, cx| {
            *v = next;
            cx.notify()
        });
        cx.run_until_parked();
    }
    assert_eq!(
        *steps.borrow(),
        [(json!(0), json!(1)), (json!(1), json!(3))]
    );
    registry.read_with(cx, |agent, cx| {
        assert!(agent.snapshot(cx).is_empty());
        let mut q = Query {
            within: Some("Billing > Amount".into()),
            closed: true,
            ..Query::default()
        };
        assert_eq!(agent.query(&q, cx)[0].more, 22);
        q.from = Some(50);
        assert_eq!(agent.query(&q, cx)[0].state.items.len(), 22);
        let (history, n) = agent.history();
        assert_eq!(n, 1);
        assert_eq!(history[0].previous, 0);
        assert_eq!(history[0].value, 3);
    });
}

#[gpui::test]
fn selective_undo_keeps_later_user_edits_across_seeks(cx: &mut TestAppContext) {
    let slider = cx.new(|cx| {
        SliderBinding::new(
            "Volume",
            SliderOptions {
                max: 10.,
                default_value: Some(2.0.into()),
                ..Default::default()
            },
            |s| s,
            cx,
        )
    });
    let registry = cx.new(|cx| {
        let mut agent = Agent::new(3);
        agent.track(&slider, Access::Interactive, cx);
        agent
    });
    let apply = |v| step("Volume", "setValue", json!(v));
    registry.update(cx, |a, cx| a.act(&[apply(3)], cx).unwrap());
    slider.update(cx, |s, cx| s.set_value(6., cx));
    cx.run_until_parked();
    registry.update(cx, |a, cx| {
        a.act(&[apply(7)], cx).unwrap();
        assert!(a.undo_source(Source::Agent, cx).is_empty());
        assert_eq!(slider.read(cx).get_value().as_ref()[0], 6.);
        assert_eq!(a.history().1, 3);
        assert!(a.history().0[0].reverted && a.history().0[2].reverted);
        a.seek(0, cx).unwrap();
        assert_eq!(slider.read(cx).get_value().as_ref()[0], 2.);
        a.seek(3, cx).unwrap();
        assert_eq!(slider.read(cx).get_value().as_ref()[0], 6.);
        a.act(&[apply(9)], cx).unwrap();
        a.seek(0, cx).unwrap();
        assert_eq!(slider.read(cx).get_value().as_ref()[0], 2.);
        a.seek(3, cx).unwrap();
        assert!(a.undo_source(Source::Agent, cx).is_empty());
        assert_eq!(slider.read(cx).get_value().as_ref()[0], 6.);
        assert!(a.undo_source(Source::User, cx).is_empty());
        assert_eq!(slider.read(cx).get_value().as_ref()[0], 2.);
        a.clear_history(cx);
        assert!(a.history().0.is_empty());
        assert_eq!(a.history().1, 0);
    });
}

#[gpui::test]
fn rejected_restore_rolls_back_the_clamped_value(cx: &mut TestAppContext) {
    let input = cx.new(|_| (9, 10));
    let registry = cx.new(|cx| {
        let mut agent = Agent::new(4);
        agent.bind(
            &input,
            ("input", "Count"),
            Access::Interactive,
            |&(value, _)| State::writable(value),
            |(value, max), _, args, cx| {
                *value = args[0].as_i64().unwrap().min(*max);
                cx.notify();
                Ok(())
            },
            cx,
        );
        agent
    });
    registry.update(cx, |a, cx| {
        a.act(&[step("Count", "setValue", json!(3))], cx).unwrap();
        input.update(cx, |input, _| input.1 = 5);
        assert!(a.seek(0, cx).is_err());
        assert_eq!(input.read(cx).0, 3);
        assert_eq!(a.undo_source(Source::Agent, cx).len(), 1);
        assert_eq!(input.read(cx).0, 3);
        assert!(!a.history().0[0].reverted);
        assert_eq!(a.history().1, 1);
    });
}

#[gpui::test]
fn combo_expectations_match_keys_instead_of_indices(cx: &mut TestAppContext) {
    use gpui_ui_sdk::agent::Control;
    use gpui_ui_sdk::{
        combobox::{Combobox, ComboboxOptions, ComboboxSelection},
        lists::ListItem,
    };
    let (combo, cx) = cx.add_window_view(|_, cx| {
        let mut options = ComboboxOptions::default();
        options.label = Some("Pick".into());
        options.items = std::rc::Rc::from([
            ListItem::new("first", "One").into(),
            ListItem::new("second", "Two").into(),
        ]);
        options.default_value = Some(ComboboxSelection::Single(Some("first".into())));
        Combobox::new(options, cx)
    });
    let registry = cx.new(|cx| {
        let mut agent = Agent::new(8);
        agent.track(&combo, Access::Interactive, cx);
        agent
    });
    registry.update(cx, |agent, cx| {
        let error = agent
            .act(
                &[
                    step("combobox", "expect", json!("One")),
                    step("combobox", "expect", json!("Two")),
                    step("combobox", "setValue", json!("second")),
                ],
                cx,
            )
            .unwrap_err();
        assert_eq!(error.step, 1);
        assert_eq!(combo.read(cx).inspect().value, json!("first"));
        agent
            .act(
                &[
                    step("combobox", "setValue", json!("second")),
                    step("combobox", "expect", json!("Two")),
                ],
                cx,
            )
            .unwrap();
        assert_eq!(combo.read(cx).inspect().value, json!("second"));
    });
}

#[gpui::test]
fn combobox_history_seeks_across_missing_options_without_weakening_actions(
    cx: &mut TestAppContext,
) {
    use gpui_ui_sdk::{
        agent::Control,
        combobox::{Combobox, ComboboxOptions, ComboboxParts, ComboboxSelection},
        lists::ListItem,
    };
    use std::rc::Rc;

    let first = || ListItem::new("first", "One");
    let second = || ListItem::new("second", "Two");
    let (combo, cx) = cx.add_window_view(|_, cx| {
        let mut options = ComboboxOptions::default();
        options.items = Rc::from([first().into(), second().into()]);
        options.default_value = Some(ComboboxSelection::Single(Some("first".into())));
        Combobox::new(options, cx)
    });
    let registry = cx.new(|cx| {
        let mut agent = Agent::new(8);
        agent.track(&combo, Access::Interactive, cx);
        agent
    });
    registry.update(cx, |agent, cx| {
        agent
            .act(&[step("combobox", "setValue", json!("second"))], cx)
            .unwrap();
        assert_eq!(agent.history().1, 1);
    });
    combo.update_in(cx, |combo, window, cx| {
        combo.set_items(Rc::from([second().into()]), window, cx);
        combo.set_parts(
            ComboboxParts {
                agent_item_confirmation: Some(Rc::new(|_| None)),
                ..Default::default()
            },
            cx,
        );
    });
    registry.update(cx, |agent, cx| {
        assert!(agent.seek(0, cx).is_err());
        assert_eq!(agent.history().1, 1);
        assert_eq!(combo.read(cx).inspect().value, json!("second"));
    });
    combo.update(cx, |combo, cx| {
        combo.set_parts(ComboboxParts::default(), cx)
    });
    registry.update(cx, |agent, cx| {
        assert!(
            agent
                .act(&[step("combobox", "setValue", json!("first"))], cx)
                .is_err()
        );
        agent.seek(0, cx).unwrap();
        assert_eq!(agent.history().1, 0);
        assert_eq!(combo.read(cx).inspect().value, json!("first"));
    });
    combo.update_in(cx, |combo, window, cx| {
        combo.set_items(Rc::from([first().into(), second().into()]), window, cx);
        assert_eq!(combo.get_query(), "One");
    });
    registry.update(cx, |agent, cx| {
        assert_eq!(agent.history().0.len(), 1);
        agent.seek(1, cx).unwrap();
        assert_eq!(combo.read(cx).inspect().value, json!("second"));
    });
}

struct NumberForm {
    controller: gpui_ui_sdk::number_input::NumberInputController,
    label: &'static str,
    initial: f64,
    controlled: bool,
    generation: usize,
}

impl NumberForm {
    fn new(label: &'static str, initial: f64, controlled: bool) -> Self {
        Self {
            controller: gpui_ui_sdk::number_input::create_number_input_controller(),
            label,
            initial,
            controlled,
            generation: 0,
        }
    }

    fn binding(&self) -> gpui::Entity<gpui_ui_sdk::number_input::NumberInputBinding> {
        self.controller.binding().expect("number input is mounted")
    }

    fn element(&self, cx: &gpui::App) -> gpui_ui_sdk::number_input::NumberInput {
        use gpui::ParentElement as _;
        use gpui_ui_sdk::number_input::{NumberInput, NumberInputControl};
        let root = NumberInput::new()
            .id(("number", self.generation))
            .controller(self.controller.clone())
            .child(NumberInputControl::new().aria_label(self.label));
        if self.controlled {
            let value = self
                .controller
                .binding()
                .map_or(Some(self.initial), |binding| binding.read(cx).value());
            root.value(value)
        } else {
            root.default_value(self.initial)
        }
    }
}

impl gpui::Render for NumberForm {
    fn render(
        &mut self,
        _: &mut gpui::Window,
        cx: &mut gpui::Context<Self>,
    ) -> impl gpui::IntoElement {
        self.element(cx)
    }
}

#[gpui::test]
fn number_history_preserves_alt_steps(cx: &mut TestAppContext) {
    use gpui::{KeyUpEvent, Keystroke, VisualContext};
    let (view, cx) = cx.add_window_view(|_, _| NumberForm::new("Weight", 0., false));
    cx.run_until_parked();
    let number = view.read_with(cx, |form, _| form.binding());
    let registry = cx.new(|cx| {
        let mut agent = Agent::new(8);
        agent.track(&number, Access::Interactive, cx);
        agent
    });
    cx.focus(&number);
    for _ in 0..2 {
        cx.simulate_keystrokes("alt-up");
        cx.simulate_event(KeyUpEvent {
            keystroke: Keystroke::parse("alt-up").unwrap(),
        });
        cx.run_until_parked();
    }
    registry.update(cx, |a, cx| {
        assert_eq!(number.read(cx).value(), Some(0.2));
        assert_eq!(a.history().1, 2);
        a.seek(1, cx).unwrap();
        assert_eq!(number.read(cx).value(), Some(0.1));
        a.seek(2, cx).unwrap();
        assert_eq!(number.read(cx).value(), Some(0.2));
    });
}

#[gpui::test]
fn undo_stops_at_a_value_written_while_disabled(cx: &mut TestAppContext) {
    let field = cx.new(|_| (0, true));
    let registry = cx.new(|cx| {
        let mut a = Agent::new(10);
        a.bind(
            &field,
            ("input", "Count"),
            Access::Interactive,
            |&(v, enabled)| {
                let mut state = State::writable(v);
                if !enabled {
                    state.actions.clear();
                }
                state
            },
            |v, _, args, cx| {
                v.0 = args[0].as_i64().unwrap();
                cx.notify();
                Ok(())
            },
            cx,
        );
        a
    });
    registry.update(cx, |a, cx| {
        a.act(&[step("Count", "setValue", json!(1))], cx).unwrap()
    });
    for next in [(1, false), (2, false), (2, true)] {
        field.update(cx, |v, cx| {
            *v = next;
            cx.notify();
        });
        cx.run_until_parked();
    }
    registry.update(cx, |a, cx| {
        a.act(&[step("Count", "setValue", json!(3))], cx).unwrap();
        a.seek(1, cx).unwrap();
        assert_eq!(field.read(cx).0, 2);
        a.seek(2, cx).unwrap();
        assert!(a.undo_source(Source::Agent, cx).is_empty());
        assert_eq!(field.read(cx).0, 2);
    });
}
#[gpui::test]
fn checked_history_respects_veto_and_undo_source(cx: &mut TestAppContext) {
    use gpui_ui_sdk::{agent::AgentCheckbox, forms::CheckedState};
    use std::{cell::Cell, rc::Rc};
    let veto = Rc::new(Cell::new(false));
    let refusal = veto.clone();
    let checkbox = cx.new(|cx| {
        AgentCheckbox::new("Weekly digest", Default::default(), cx)
            .on_checked_change(move |_| !refusal.get())
    });
    let agent = cx.new(|cx| {
        let mut agent = Agent::new(3);
        agent.track(&checkbox, Access::Interactive, cx);
        agent
    });
    agent.update(cx, |a, cx| {
        a.act(&[step("Weekly digest", "setChecked", json!(true))], cx)
            .unwrap();
        veto.set(true);
        assert!(a.seek(0, cx).is_err());
        assert_eq!(a.history().1, 1);
        assert_eq!(a.undo_source(Source::Agent, cx).len(), 1);
        assert!(!a.history().0[0].reverted);
        assert_eq!(checkbox.read(cx).checked(), CheckedState::Checked);
        veto.set(false);
        assert!(a.undo_source(Source::Agent, cx).is_empty());
        assert_eq!(checkbox.read(cx).checked(), CheckedState::Unchecked);
        assert!(a.history().0[0].reverted);
    });
}

#[gpui::test]
fn malformed_batches_are_atomic_but_runtime_errors_keep_successes(cx: &mut TestAppContext) {
    use gpui_ui_sdk::agent::AgentSwitch;
    let switch = cx.new(|cx| AgentSwitch::new("Switch", Default::default(), cx));
    let agent = cx.new(|cx| {
        let mut agent = Agent::new(5);
        agent.track(&switch, Access::Interactive, cx);
        agent
    });
    agent.update(cx,|a,cx|{
        let first=json!({"ref":"Switch","action":"setChecked","args":[true]});
        for invalid in [json!({"ref":"Switch","action":"setChecked","value":true}),
            json!({"ref":"Switch","action":"setChecked","args":false}),
            json!({"ref":"Switch","action":"setChecked"}),json!({"ref":"Switch","action":"expect"}),
            json!({"ref":" ","action":"toggle"}),json!({"ref":"Switch","action":""}),json!(["Switch","toggle",[]]),Value::Null] {
            let result=a.call("act",&json!({"steps":[first,invalid]}),cx);
            assert_eq!(result["error"]["step"],1);
            assert_eq!(result["steps"],json!([]));
            assert!(!switch.read(cx).checked());
        }
        for input in [json!([]),json!({"steps":[]}),json!({"steps":[first],"dryRun":true})] {
            assert_eq!(a.call("act",&input,cx)["ok"],false);
        }
        assert_eq!(a.history().1,0);
        let result=a.call("act",&json!({"steps":[first,{"ref":"Switch","action":"expect","args":[false]},{"ref":"Switch","action":"toggle"}]}),cx);
        assert_eq!(result["error"]["step"],1);
        assert_eq!(result["steps"][0]["changes"][0]["key"],"checked");
        assert_eq!(result["values"]["@1 Switch"],true);
        assert_eq!(a.history().1,1);
        assert!(switch.read(cx).checked());
        a.seek(0,cx).unwrap();
        assert!(!switch.read(cx).checked());
    });
}

#[gpui::test]
fn query_pages_keep_original_keys_and_snapshot_hides_long_lists(cx: &mut TestAppContext) {
    let (select, _, cx) = picker(
        cx,
        "Country",
        numbered_choices((1..=70).map(|i| format!("Country {i}"))),
        None,
        false,
    );
    let agent = cx.new(|cx| {
        let mut a = Agent::new(0);
        a.track(&select, Access::Interactive, cx);
        a
    });
    agent.update(cx, |a, cx| {
        let snapshot = a.call("snapshot", &json!({}), cx);
        assert_eq!(snapshot[0]["more"], 70);
        assert!(snapshot[0].get("items").is_none());
        let page = |input: Value, a: &mut Agent, cx: &mut gpui::Context<Agent>| {
            a.call("query", &input, cx)
        };
        let first = page(json!({"within":"Country"}), a, cx);
        assert_eq!(first[0]["items"].as_array().unwrap().len(), 50);
        assert_eq!(first[0]["more"], 20);
        let next = page(json!({"within":"Country","from":10}), a, cx);
        assert_eq!(next[0]["items"][0]["label"], "Country 11");
        assert_eq!(next[0]["more"], 10);
        let last = page(json!({"within":"Country","from":50}), a, cx);
        assert_eq!(last[0]["items"].as_array().unwrap().len(), 20);
        assert!(last[0].get("more").is_none());
        let filtered = page(
            json!({"within":"Country","text":"Country 6","from":1}),
            a,
            cx,
        );
        assert_eq!(filtered[0]["items"].as_array().unwrap().len(), 10);
        assert_eq!(
            filtered[0]["items"][0],
            json!({"label":"Country 60","value":59})
        );
        for bad in [
            json!({"text":"Country","from":0}),
            json!({"text":"Country","from":50}),
            json!({"within":"Country","from":-1}),
            json!({"within":"Country","from":1.5}),
        ] {
            assert_eq!(page(bad,a,cx)["error"],r#"from goes with within and counts the items to skip, like { "within": "Country", "from": 50 }."#);
        }
    });
}
#[gpui::test]
fn actions_reveal_registered_sections_and_report_page_changes(cx: &mut TestAppContext) {
    use gpui_ui_sdk::{
        agent::AgentSwitch,
        kernel::define_primitive,
        pagination::{PaginationApi, PaginationOptions},
    };
    let pages = cx.new(|_| {
        define_primitive::<PaginationApi>().create(
            "Pagination",
            PaginationOptions {
                page_count: Some(3),
                ..Default::default()
            },
        )
    });
    let more = cx.new(|_| Disclosure::new("Extras", false));
    let order = cx.new(|cx| AgentSwitch::new("Order 3", Default::default(), cx));
    let gift = cx.new(|cx| AgentSwitch::new("Gift wrap", Default::default(), cx));
    let agent = cx.new(|cx| {
        let mut a = Agent::new(20);
        let page = a.track(&pages, Access::Interactive, cx);
        let extra = a.track(&more, Access::Interactive, cx);
        let order = a.track(&order, Access::Interactive, cx);
        let gift = a.track(&gift, Access::Interactive, cx);
        a.place_behind(&order, &page, json!(3), "Page 3", cx)
            .unwrap();
        a.place_behind(&extra, &page, json!(3), "Page 3", cx)
            .unwrap();
        a.place_behind(&gift, &extra, json!(true), "Extras", cx)
            .unwrap();
        assert!(
            a.place_behind(&page, &gift, json!(true), "Cycle", cx)
                .is_err()
        );
        a
    });
    agent.update(cx, |a, cx| {
        assert_eq!(a.snapshot(cx).len(), 1);
        assert_eq!(
            a.call("query", &json!({"closed":true}), cx)
                .as_array()
                .unwrap()
                .len(),
            4
        );
        assert_eq!(pages.read(cx).get_page(), 1);
        let input = json!({"steps":[{"ref":"Order 3","action":"setChecked","args":[true]}]});
        let result = a.call_with("act", &input, |info, _| info.component != "pagination", cx);
        assert_eq!(result["ok"], false);
        assert_eq!(pages.read(cx).get_page(), 1);
        assert!(!order.read(cx).checked());
        let result = a.call("act", &input, cx);
        assert_eq!(result["ok"], true);
        assert_eq!(result["steps"][0]["changes"][0]["key"], "page");
        assert_eq!(result["steps"][0]["changes"][0]["value"], 3);
        assert_eq!(result["steps"][0]["changes"][1]["key"], "checked");
        assert_eq!(result["appeared"].as_array().unwrap().len(), 2);
        assert!(order.read(cx).checked());
        assert_eq!(pages.read(cx).get_page(), 3);
        a.seek(0, cx).unwrap();
        assert_eq!(pages.read(cx).get_page(), 1);
        let changes = a
            .act(&[step("Gift wrap", "setChecked", json!(true))], cx)
            .unwrap();
        assert_eq!(changes.len(), 3);
        assert!(more.read(cx).is_open());
        assert!(gift.read(cx).checked());
        a.seek(0, cx).unwrap();
        assert!(!gift.read(cx).checked());
        assert!(!more.read(cx).is_open());
        assert_eq!(pages.read(cx).get_page(), 1);
        a.remove("@1", cx);
        assert!(a.snapshot(cx).is_empty());
        assert!(
            a.act(&[step("Gift wrap", "setChecked", json!(true))], cx)
                .is_err()
        );
    });
}
#[gpui::test]
async fn window_actions_wait_for_success_and_stop_on_error(cx: &mut TestAppContext) {
    use gpui_ui_sdk::{agent::AgentSwitch, button::AgentButton};
    use std::cell::Cell;
    use std::time::Duration;
    let clock = cx.executor();
    let (button, cx) = cx.add_window_view(|_, cx| {
        let attempts = Cell::new(0);
        AgentButton::new("Save", cx).with_async_action(move |_, _, cx| {
            let attempt = attempts.get();
            attempts.set(attempt + 1);
            let wait = cx.background_executor().timer(Duration::from_millis(100));
            async move {
                wait.await;
                if attempt == 0 {
                    Err("Could not save".into())
                } else {
                    Ok(())
                }
            }
        })
    });
    let follow = cx.new(|cx| AgentSwitch::new("Done", Default::default(), cx));
    let agent = cx.new(|cx| {
        let mut agent = Agent::new(5);
        agent.track(&button, Access::Interactive, cx);
        agent.track(&follow, Access::Interactive, cx);
        agent
    });
    let batch = json!({"steps":[{"ref":"Save","action":"press"},{"ref":"Done","action":"setChecked","args":[true]}]});
    for success in [false, true] {
        let task = cx.update(|window, cx| {
            agent.update(cx, |agent, cx| agent.call_in("act", &batch, window, cx))
        });
        cx.run_until_parked();
        assert!(button.read_with(cx, |b, _| b.is_pending()));
        assert!(!follow.read_with(cx, |s, _| s.checked()));
        clock.advance_clock(Duration::from_millis(100));
        let result = task.await;
        assert_eq!(result["ok"], success);
        if !success {
            assert_eq!(result["error"]["message"], "Could not save");
        }
        assert_eq!(follow.read_with(cx, |s, _| s.checked()), success);
        assert!(!button.read_with(cx, |b, _| b.is_pending()));
    }
}
use gpui_ui_sdk::tabs::{
    Tabs, TabsBinding, TabsList, TabsOptions, TabsTab, TabsTabProps, create_tabs_controller,
};

struct TabPage {
    labels: &'static [&'static str],
    disabled: Option<&'static str>,
    options: TabsOptions,
    binding: gpui::Entity<TabsBinding>,
}
impl gpui::Render for TabPage {
    fn render(
        &mut self,
        _: &mut gpui::Window,
        _: &mut gpui::Context<Self>,
    ) -> impl gpui::IntoElement {
        use gpui::ParentElement as _;
        Tabs::with_options(self.options.clone()).child(TabsList::with_props(()).children(
            self.labels.iter().map(|&name| {
                TabsTab::with_props(TabsTabProps {
                    value: name.into(),
                    disabled: self.disabled == Some(name),
                })
                .child(name)
            }),
        ))
    }
}
fn mount_tabs<'a>(
    cx: &'a mut TestAppContext,
    label: &'static str,
    labels: &'static [&'static str],
    controlled: bool,
) -> (
    gpui::Entity<TabPage>,
    gpui::Entity<TabsBinding>,
    &'a mut gpui::VisualTestContext,
) {
    let controller = create_tabs_controller();
    let (root, cx) = cx.add_window_view(|window, cx| TabPage {
        labels,
        disabled: None,
        options: TabsOptions {
            value: controlled.then(|| Some(labels[0].into())),
            controller: Some(controller.clone()),
            ..Default::default()
        },
        binding: cx.new(|cx| TabsBinding::new(label, &controller, window, cx)),
    });
    cx.run_until_parked();
    let binding = root.read_with(cx, |view, _| view.binding.clone());
    (root, binding, cx)
}
#[gpui::test]
async fn queued_actions_wait_for_delayed_tabs_and_cancel_cleanly(cx: &mut TestAppContext) {
    use gpui_ui_sdk::agent::AgentSwitch;
    let clock = cx.executor();
    let (page, tabs, cx) = mount_tabs(cx, "Tabs", &["Main", "Details"], true);
    let child = cx.new(|cx| AgentSwitch::new("Enabled", Default::default(), cx));
    let registry = cx.new(|cx| {
        let mut agent = Agent::new(10);
        let parent = agent.track(&tabs, Access::Interactive, cx);
        let id = agent.track(&child, Access::Interactive, cx);
        agent
            .place_behind(&id, &parent, json!("Details"), "Details", cx)
            .unwrap();
        agent
    });
    let send = |on: bool| json!({"steps":[{"ref":"Enabled","action":"setChecked","args":[on]}]});
    let (first, canceled, last) = cx.update(|window, app| {
        registry.update(app, |a, cx| {
            let first = a.call_in("act", &send(true), window, cx);
            let canceled = a.call_in("act", &send(false), window, cx);
            let last = a.call_in(
                "act",
                &json!({"steps":[{"ref":"Enabled","action":"expect","args":[true]}]}),
                window,
                cx,
            );
            assert_eq!(a.call("act", &send(false), cx)["ok"], false);
            (first, canceled, last)
        })
    });
    cx.run_until_parked();
    drop(canceled);
    clock.advance_clock(std::time::Duration::from_millis(100));
    assert!(!child.read_with(cx, |s, _| s.checked()));
    page.update(cx, |page, cx| {
        page.options.value = Some(Some("Details".into()));
        cx.notify();
    });
    cx.run_until_parked();
    clock.advance_clock(std::time::Duration::from_millis(20));
    cx.run_until_parked();
    let first = first.await;
    assert_eq!(first["ok"], true, "{first}");
    assert_eq!(last.await["ok"], true);
    registry.read_with(cx, |agent, _| {
        let (history, count) = agent.history();
        assert_eq!(count, 2);
        assert_eq!(history[0].source, Source::Agent);
        assert_eq!(history[0].reason, "setValue");
    });
    assert!(child.read_with(cx, |s, _| s.checked()));
}

#[gpui::test]
async fn ignored_owner_writes_and_rounded_steps_prevent_later_actions(cx: &mut TestAppContext) {
    use gpui_ui_sdk::{agent::AgentSwitch, text::TextInput};
    let clock = cx.executor();
    let (field, cx) = cx.add_window_view(|window, cx| {
        let mut field = TextInput::new("Name", window, cx);
        field.set_controlled_value(Some("Original"), cx);
        field
    });
    let slider = cx.new(|cx| {
        SliderBinding::new(
            "Volume",
            SliderOptions {
                max: 10.,
                default_value: Some(2.0.into()),
                ..Default::default()
            },
            |s| s,
            cx,
        )
    });
    let flag = cx.new(|cx| AgentSwitch::new("Save", Default::default(), cx));
    let registry = cx.new(|cx| {
        let mut agent = Agent::new(10);
        agent.track(&field, Access::Interactive, cx);
        agent.track(&flag, Access::Interactive, cx);
        agent.track(&slider, Access::Interactive, cx);
        agent
    });
    let request = json!({"steps":[{"ref":"Name","action":"setValue","args":["New"]},{"ref":"Save","action":"setChecked","args":[true]}]});
    let pending = cx.update(|window, app| {
        registry.update(app, |a, cx| {
            assert_eq!(a.call("act", &request, cx)["ok"], false);
            assert!(
                a.act(
                    &[
                        step("Volume", "setValue", json!(6.1)),
                        step("Save", "setChecked", json!(true))
                    ],
                    cx
                )
                .is_err()
            );
            assert!(a.act(&[step("Volume", "setValue", json!(11))], cx).is_err());
            assert_eq!(slider.read(cx).get_value().as_ref()[0], 6.);
            assert_eq!(a.history().1, 1);
            a.call_in("act", &request, window, cx)
        })
    });
    cx.run_until_parked();
    for _ in 0..101 {
        clock.advance_clock(std::time::Duration::from_millis(10));
        cx.run_until_parked();
    }
    assert_eq!(pending.await["ok"], false);
    assert!(!flag.read_with(cx, |s, _| s.checked()));
}
#[gpui::test]
async fn failed_menu_actions_stop_the_batch(cx: &mut TestAppContext) {
    use gpui_ui_sdk::{
        agent::AgentSwitch,
        menu::{Menu, MenuItem},
    };
    let (menu, cx) = cx.add_window_view(|window, cx| {
        Menu::new(
            "File",
            vec![MenuItem::action("save", "Save").into()],
            window,
            cx,
        )
        .with_async_action(|_| async { Err("Save failed".into()) })
    });
    let done = cx.new(|cx| AgentSwitch::new("Done", Default::default(), cx));
    let agent = cx.new(|cx| {
        let mut a = Agent::new(4);
        a.track(&menu, Access::Interactive, cx);
        a.track(&done, Access::Interactive, cx);
        a
    });
    let request = json!({"steps":[{"ref":"File","action":"setOpen","args":[true]},{"ref":"File","action":"select","args":["Save"]},{"ref":"Done","action":"setChecked","args":[true]}]});
    let task =
        cx.update(|window, app| agent.update(app, |a, cx| a.call_in("act", &request, window, cx)));
    cx.run_until_parked();
    let result = task.await;
    assert_eq!(result["error"]["message"], "Save failed");
    assert!(!done.read_with(cx, |s, _| s.checked()));
}
#[gpui::test]
async fn pending_menu_actions_release_the_queue_without_canceling_work(cx: &mut TestAppContext) {
    use gpui_ui_sdk::{
        agent::Control,
        menu::{Menu, MenuItem},
    };
    let clock = cx.executor();
    let (menu, cx) = cx.add_window_view(|window, cx| {
        Menu::new(
            "File",
            vec![
                MenuItem::action("save", "Save").into(),
                MenuItem::action("print", "Print").into(),
            ],
            window,
            cx,
        )
        .with_async_item_select(&["File", "save"], |_, _| std::future::pending())
    });
    menu.update(cx, |m, cx| {
        m.apply("setOpen", &[json!(true)], cx).unwrap();
        assert!(m.apply("select", &[json!("Save")], cx).is_err());
        m.apply("select", &[json!("Print")], cx).unwrap();
        assert!(!m.action_pending(&["File", "save"]));
    });
    let agent = cx.new(|cx| {
        let mut a = Agent::new(4);
        a.track(&menu, Access::Interactive, cx);
        a
    });
    let request = json!({"steps":[{"ref":"File","action":"setOpen","args":[true]},{"ref":"File","action":"select","args":["Save"]}]});
    let (task, next) = cx.update(|window, app| {
        agent.update(app, |a, cx| {
            (
                a.call_in("act", &request, window, cx),
                a.call_in(
                    "act",
                    &json!({"steps":[{"ref":"File","action":"setOpen","args":[false]}]}),
                    window,
                    cx,
                ),
            )
        })
    });
    cx.run_until_parked();
    assert!(menu.read_with(cx, |m, _| m.action_pending(&["File", "save"])));
    clock.advance_clock(std::time::Duration::from_secs(15));
    cx.run_until_parked();
    let result = task.await;
    assert_eq!(result["steps"][1]["result"], "select is still running.");
    assert_eq!(next.await["ok"], true);
    assert!(menu.read_with(cx, |m, _| m.action_pending(&["File", "save"])));
}

#[gpui::test]
fn clear_requires_acknowledgment_and_slider_goals_are_sorted(cx: &mut TestAppContext) {
    let (view, _, cx) = picker(cx, "Name", numbered_choices(["A"]), Some(0), true);
    let slider = cx.new(|cx| {
        SliderBinding::new(
            "Range",
            SliderOptions {
                max: 10.,
                default_value: Some([1., 4.].into()),
                ..Default::default()
            },
            |s| s,
            cx,
        )
    });
    let agent = cx.new(|cx| {
        let mut a = Agent::new(4);
        a.track(&view, Access::Interactive, cx);
        a.track(&slider, Access::Interactive, cx);
        a
    });
    agent.update(cx,|a,cx|{
        let request=json!({"steps":[{"ref":"Name","action":"clear"},{"ref":"Range","action":"setValue","args":[[8,2]]}]});
        assert_eq!(a.call("act",&request,cx)["ok"],false);
        assert_eq!(slider.read(cx).get_value().as_ref(), &[1.,4.]);
        for _ in 0..2 {
            a.act(&[step("Range","setValue",json!([8,2]))],cx).unwrap();
            assert_eq!(slider.read(cx).get_value().as_ref(), &[2.,8.]);
        }
    });
}

#[gpui::test]
async fn pending_response_preserves_the_custom_action_task(cx: &mut TestAppContext) {
    use std::time::Duration;
    struct Slow(bool);
    impl gpui_ui_sdk::agent::Control for Slow {
        fn name(&self) -> (&str, &str) {
            ("button", "Slow")
        }
        fn inspect(&self) -> State {
            State {
                value: self.0.into(),
                actions: vec!["press"],
                ..Default::default()
            }
        }
        fn apply(
            &mut self,
            _: &str,
            _: &[Value],
            _: &mut gpui::Context<Self>,
        ) -> Result<(), String> {
            Err("Needs a window".into())
        }
        fn apply_in(
            &mut self,
            _: &str,
            _: &[Value],
            _: &mut gpui::Window,
            cx: &mut gpui::Context<Self>,
        ) -> Result<Option<gpui::Task<Result<(), String>>>, String> {
            let timer = cx.background_executor().timer(Duration::from_secs(16));
            Ok(Some(cx.spawn(async move |this, cx| {
                timer.await;
                this.update(cx, |this, cx| {
                    this.0 = true;
                    cx.notify();
                })
                .map_err(|e| e.to_string())
            })))
        }
    }
    let clock = cx.executor();
    let (_view, cx) = cx.add_window_view(|_, cx| gpui_ui_sdk::button::AgentButton::new("Root", cx));
    let slow = cx.new(|_| Slow(false));
    let agent = cx.new(|cx| {
        let mut agent = Agent::new(4);
        agent.track(&slow, Access::Interactive, cx);
        agent
    });
    let task = cx.update(|window, cx| {
        agent.update(cx, |a, cx| {
            a.call_in(
                "act",
                &json!({"steps":[{"ref":"Slow","action":"press"}]}),
                window,
                cx,
            )
        })
    });
    cx.run_until_parked();
    clock.advance_clock(Duration::from_secs(15));
    cx.run_until_parked();
    assert_eq!(task.await["steps"][0]["result"], "press is still running.");
    assert!(!slow.read_with(cx, |s, _| s.0));
    clock.advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    assert!(slow.read_with(cx, |s, _| s.0));
}

#[gpui::test]
async fn delayed_toggle_and_disclosure_acknowledgments_keep_the_action_source(
    cx: &mut TestAppContext,
) {
    use gpui_ui_sdk::{
        agent::{AgentCheckbox, ToggleOptions},
        forms::CheckedState,
    };
    use std::{cell::Cell, rc::Rc, time::Duration};
    let clock = cx.executor();
    let options = |checked| ToggleOptions {
        checked: Some(checked),
        ..Default::default()
    };
    let (checkbox, cx) = cx.add_window_view(|_, cx| {
        AgentCheckbox::new("Ready", options(CheckedState::Indeterminate), cx)
    });
    let requested = Rc::new(Cell::new(None));
    let panel = cx.new(|_| {
        let requested = requested.clone();
        Disclosure::new("Details", false).controlled(move |open| requested.set(Some(open)))
    });
    let agent = cx.new(|cx| {
        let mut agent = Agent::new(8);
        agent.track(&checkbox, Access::Interactive, cx);
        agent.track(&panel, Access::Interactive, cx);
        agent
    });
    let steps = json!({"steps":[{"ref":"Ready","action":"expect","args":["mixed"]},{"ref":"Ready","action":"toggle"},{"ref":"Details","action":"open"},{"ref":"Details","action":"close"}]});
    let task =
        cx.update(|window, cx| agent.update(cx, |a, cx| a.call_in("act", &steps, window, cx)));
    cx.run_until_parked();
    assert_eq!(requested.get(), None);
    checkbox.update(cx, |v, cx| {
        v.set_options(options(CheckedState::Checked), cx)
    });
    for open in [true, false] {
        clock.advance_clock(Duration::from_millis(20));
        cx.run_until_parked();
        assert_eq!(requested.get(), Some(open));
        panel.update(cx, |v, cx| v.set_open(open, cx));
    }
    clock.advance_clock(Duration::from_millis(20));
    cx.run_until_parked();
    assert_eq!(task.await["ok"], true);
    agent.read_with(cx, |a, _| {
        let (history, count) = a.history();
        assert_eq!(count, 3);
        for (change, reason) in history.iter().zip(["toggle", "open", "close"]) {
            assert_eq!(change.source, Source::Agent);
            assert_eq!(change.reason, reason);
        }
    });
}

#[gpui::test]
async fn native_toggle_waits_for_owner_acknowledgment(cx: &mut TestAppContext) {
    use gpui::{Context, IntoElement, ParentElement as _, Render, Window};
    use gpui_ui_sdk::{
        kernel::ChangeSource,
        toggle::{
            Toggle, ToggleAgentBinding, ToggleOptions, TogglePressedState, ToggleState,
            create_toggle_controller,
        },
    };
    use std::{cell::Cell, rc::Rc, time::Duration};

    struct ToggleView(ToggleOptions, Rc<Cell<ToggleState>>);
    impl Render for ToggleView {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let observed = self.1.clone();
            Toggle::with_options(self.0.clone()).render(move |props, state, _, _| {
                observed.set(*state);
                props.apply(gpui::div().child("Enabled"))
            })
        }
    }
    let clock = cx.executor();
    let controller = create_toggle_controller();
    let observed = Rc::new(Cell::new(ToggleState::default()));
    let requested = Rc::new(Cell::new(None));
    let changes = requested.clone();
    let (view, cx) = cx.add_window_view(|_, _| {
        ToggleView(
            ToggleOptions {
                controller: Some(controller.clone()),
                pressed: Some(TogglePressedState::Mixed),
                on_pressed_change: Some(Rc::new(move |pressed, details, _, _| {
                    assert_eq!(details.source, ChangeSource::Agent);
                    changes.set(Some(pressed));
                })),
                ..Default::default()
            },
            observed.clone(),
        )
    });
    let binding = cx.new(|_| ToggleAgentBinding::new("Enabled", controller.clone()));
    let agent = cx.new(|cx| {
        let mut agent = Agent::new(4);
        agent.track(&binding, Access::Interactive, cx);
        agent
    });
    let steps = json!({"steps":[
        {"ref":"Enabled","action":"expect","args":["mixed"]},
        {"ref":"Enabled","action":"toggle"},
        {"ref":"Enabled","action":"expect","args":[true]}
    ]});
    let task =
        cx.update(|window, cx| agent.update(cx, |a, cx| a.call_in("act", &steps, window, cx)));
    cx.run_until_parked();
    assert_eq!(requested.get(), Some(true));
    assert!(observed.get().mixed);
    view.update(cx, |view, cx| {
        view.0.pressed = Some(TogglePressedState::True);
        cx.notify();
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    clock.advance_clock(Duration::from_millis(20));
    cx.run_until_parked();
    let result = task.await;
    assert_eq!(result["ok"], true, "{result}");
    agent.read_with(cx, |agent, _| {
        let (history, count) = agent.history();
        assert_eq!(count, 1);
        assert_eq!(history[0].source, Source::Agent);
    });
}

#[gpui::test]
async fn keyed_group_actions_wait_for_the_requested_item(cx: &mut TestAppContext) {
    use gpui::{Context, IntoElement, ParentElement as _, Render, Window};
    use gpui_ui_sdk::{
        focus::Item,
        toggle::{
            Toggle, ToggleGroup, ToggleGroupAgentBinding, ToggleGroupOptions, ToggleOptions,
            create_toggle_group_controller,
        },
    };
    struct GroupView(gpui::Entity<Sections<3>>, ToggleGroupOptions);
    impl Render for GroupView {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            gpui::div().child(
                ToggleGroup::with_options(self.1.clone()).child(
                    Toggle::with_options(ToggleOptions {
                        value: Some("p".into()),
                        ..Default::default()
                    })
                    .child("Pinned"),
                ),
            )
        }
    }
    let clock = cx.executor();
    let controller = create_toggle_group_controller();
    let (group, cx) = cx.add_window_view(|_, cx| {
        let accordion = cx.new(|_| {
            Sections::new(
                "Status",
                [
                    ("a", "Active", false),
                    ("b", "Active", true),
                    ("c", "Other", false),
                ],
            )
            .controlled_multiple()
        });
        GroupView(
            accordion,
            ToggleGroupOptions {
                value: Some(vec![]),
                multiple: true,
                controller: Some(controller.clone()),
                ..Default::default()
            },
        )
    });
    cx.run_until_parked();
    let accordion = group.read_with(cx, |view, _| view.0.clone());
    let binding = cx.new(|_| {
        ToggleGroupAgentBinding::new(
            "Filter",
            controller,
            [(
                "p".into(),
                Item {
                    label: "Pinned".into(),
                    disabled: false,
                },
            )],
        )
    });
    let agent = cx.new(|cx| {
        let mut agent = Agent::new(4);
        agent.track(&accordion, Access::Interactive, cx);
        agent.track(&binding, Access::Interactive, cx);
        agent
    });
    let steps = json!({"steps":[
        {"ref":"Status","action":"open","args":["Active"]},
        {"ref":"Status","action":"expect","args":[["a"]]},
        {"ref":"Status","action":"openAll"},
        {"ref":"Status","action":"expect","args":[["a","c"]]},
        {"ref":"Status","action":"closeAll"},
        {"ref":"Status","action":"expect","args":[[]]},
        {"ref":"Filter","action":"toggle","args":[0]},
        {"ref":"Filter","action":"expect","args":[["Pinned"]]}
    ]});
    let task =
        cx.update(|window, cx| agent.update(cx, |a, cx| a.call_in("act", &steps, window, cx)));
    cx.run_until_parked();
    accordion.update(cx, |v, cx| v.set_open_items(["a"], cx));
    clock.advance_clock(std::time::Duration::from_millis(20));
    cx.run_until_parked();
    for keys in [vec!["a", "c"], vec![]] {
        accordion.update(cx, |v, cx| v.set_open_items(keys, cx));
        clock.advance_clock(std::time::Duration::from_millis(20));
        cx.run_until_parked();
    }
    group.update(cx, |view, cx| {
        view.1.value = Some(vec!["p".into()]);
        cx.notify();
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
    clock.advance_clock(std::time::Duration::from_millis(20));
    cx.run_until_parked();
    let result = task.await;
    assert_eq!(result["ok"], true, "{result}");
    agent.read_with(cx, |a, _| {
        let (history, count) = a.history();
        assert_eq!(count, 4);
        assert!(history.iter().all(|c| c.source == Source::Agent));
    });
}
#[gpui::test]
fn marked_choices_cover_selection_removal_and_bulk_actions(cx: &mut TestAppContext) {
    use gpui::{IntoElement, ParentElement as _, Render, Window};
    use gpui_ui_sdk::listbox::{
        Listbox, ListboxAgentBinding, ListboxController, ListboxItem, ListboxOptions, ListboxValue,
        create_listbox_controller,
    };
    struct Recipients(ListboxController);
    impl Render for Recipients {
        fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
            let mut options = ListboxOptions::default();
            options.multiple = true;
            Listbox::with_options(options)
                .aria_label("Mail recipients")
                .controller(self.0.clone())
                .children(
                    [("ada", "Ada"), ("grace", "Grace"), ("barbara", "Barbara")]
                        .map(|(key, label)| ListboxItem::new(key).child(label)),
                )
        }
    }
    let controller = create_listbox_controller();
    let (_, cx) = cx.add_window_view(|_, _| Recipients(controller.clone()));
    cx.run_until_parked();
    let list = cx.update(|_, cx| {
        cx.new(|_| ListboxAgentBinding::new("Mail recipients", controller.clone()))
    });
    let registry = cx.update(|_, cx| {
        cx.new(|cx| {
            let mut a = Agent::new(8);
            let id = a.track(&list, Access::Interactive, cx);
            a.confirm_item(&id, json!("grace"), Some("External".into()), cx)
                .unwrap();
            a.confirm_item(&id, json!("barbara"), Some("Private".into()), cx)
                .unwrap();
            a
        })
    });
    cx.update(|_, cx| {
        registry.update(cx, |a, cx| {
            let assign = |value| step("recipients", "setValue", value);
            let all = AgentStep {
                r#ref: "Mail".into(),
                action: "selectAll".into(),
                args: vec![],
            };
            assert!(a.act(&[all], cx).is_err());
            assert!(a.act(&[assign(json!(["Ada", "Grace"]))], cx).is_err());
            assert_eq!(controller.get_value(), Some(ListboxValue::Multiple(vec![])));
            a.act_with(
                &[assign(json!("Grace"))],
                |info, _| info.confirm.as_deref() == Some("External"),
                cx,
            )
            .unwrap();
            assert_eq!(
                controller.get_value(),
                Some(ListboxValue::Multiple(vec!["grace".into()]))
            );
            assert!(a.act(&[assign(json!(["Ada"]))], cx).is_err());
            assert!(
                a.act(
                    &[AgentStep {
                        r#ref: "Mail".into(),
                        action: "clear".into(),
                        args: vec![]
                    }],
                    cx
                )
                .is_err()
            );
            a.act_with(
                &[assign(json!("Barbara"))],
                |info, _| info.confirm.as_deref() == Some("External\nPrivate"),
                cx,
            )
            .unwrap();
            assert_eq!(
                controller.get_value(),
                Some(ListboxValue::Multiple(vec!["barbara".into()]))
            );
            assert!(a.seek(0, cx).is_err());
            let rows = a.query(
                &Query {
                    text: "bar".into(),
                    ..Default::default()
                },
                cx,
            );
            assert_eq!(
                rows[0].state.choice_labels,
                Some(vec![(json!("barbara"), "Barbara".to_string())])
            );
        })
    });
}

#[gpui::test]
async fn unanswered_or_canceled_approval_releases_the_next_call(cx: &mut TestAppContext) {
    use gpui_ui_sdk::agent::AgentSwitch;
    use std::{cell::RefCell, time::Duration};
    let clock = cx.executor();
    let (switch, cx) =
        cx.add_window_view(|_, cx| AgentSwitch::new("Publish report", Default::default(), cx));
    let registry = cx.new(|cx| {
        let mut a = Agent::new(8);
        a.track(&switch, Access::Confirm("Send report".into()), cx);
        a
    });
    let input = json!({"steps":[{"ref":"Publish","action":"setChecked","args":[true]}]});
    let target = cx.update(|_, cx| registry.read(cx).snapshot(cx)[0].id.clone());
    for mode in ["abort", "expire", "approve"] {
        let (sender, receiver) = futures_channel::oneshot::channel();
        let answer = RefCell::new(Some(receiver));
        let (first, next, snapshot) = cx.update(|window,app| registry.update(app,|a,cx|{
            assert_eq!(a.call("snapshot",&json!({}),cx)[0]["confirm"],"Send report");
            assert_eq!(a.call("act",&input,cx)["ok"],false);
            let first=a.call_in_with_approval("act",&input,Duration::from_secs(2),move |info,step|{
                assert_eq!(info.confirm.as_deref(),Some("Send report"));
                assert_eq!(step.action,"setChecked");
                let receiver = answer.take().unwrap();
                async move { receiver.await.unwrap() }
            },window,cx);
            let next=a.call_in("act",&json!({"steps":[{"ref":"Publish","action":"expect","args":[mode=="approve"]}]}),window,cx);
            (first,next,a.call_in("snapshot",&json!({}),window,cx))
        }));
        cx.run_until_parked();
        assert!(!switch.read_with(cx, |s, _| s.checked()));
        match mode {
            "abort" => drop(first),
            "expire" => {
                clock.advance_clock(Duration::from_secs(3));
                cx.run_until_parked();
                assert_eq!(
                    first.await["error"]["message"],
                    format!(
                        "No answer to setChecked on {target} in 2 seconds, so it didn't run. The page asks before an agent's step and nobody answered: tell the person what you could and couldn't do before trying again."
                    )
                );
                assert!(sender.is_canceled());
            }
            _ => {
                sender.send(true).unwrap();
                assert_eq!(first.await["ok"], true);
            }
        }
        cx.run_until_parked();
        assert_eq!(next.await["ok"], true);
        assert_eq!(snapshot.await[0]["checked"], mode == "approve");
        assert_eq!(switch.read_with(cx, |s, _| s.checked()), mode == "approve");
    }
}

#[gpui::test]
fn tool_coercion_and_word_targets_respect_native_types(cx: &mut TestAppContext) {
    let input = cx.new(|_| String::new());
    let volume = cx.new(|cx| {
        SliderBinding::new(
            "Audio volume",
            SliderOptions {
                max: 10.,
                default_value: Some(2.0.into()),
                ..Default::default()
            },
            |s| s,
            cx,
        )
    });
    let registry = cx.new(|cx| {
        let mut a = Agent::new(8);
        a.bind(
            &input,
            ("input", "Reservation number"),
            Access::Interactive,
            |v| State::writable(v.clone()),
            |v, _, args, cx| {
                *v = args[0].as_str().ok_or("Expected text")?.to_owned();
                cx.notify();
                Ok(())
            },
            cx,
        );
        a.track(&volume, Access::Interactive, cx);
        a
    });
    registry.update(cx, |a, cx| {
        a.act(
            &[
                step("Reservation", "setValue", json!(760)),
                step("volume", "setValue", json!("7")),
            ],
            cx,
        )
        .unwrap();
        assert_eq!(input.read(cx), "760");
        assert_eq!(volume.read(cx).get_value().as_ref()[0], 7.);
        for bad in ["", "NaN", "Infinity", "ten"] {
            assert!(
                a.act(&[step("volume", "setValue", json!(bad))], cx)
                    .is_err()
            );
        }
        assert!(a.act(&[step("vol", "setValue", json!(1))], cx).is_err());
        assert_eq!(volume.read(cx).get_value().as_ref()[0], 7.);
    });
}

#[gpui::test]
fn group_approval_uses_effective_selection_and_canonical_keys(cx: &mut TestAppContext) {
    use gpui_ui_sdk::radio::{
        Radio, RadioGroup, RadioGroupBinding, RadioGroupController, create_radio_group_controller,
    };
    let group = cx.new(|_| {
        Sections::new(
            "Folders",
            [
                ("private", "Confidential", false),
                ("public", "Shared", false),
            ],
        )
    });
    struct Visibility(RadioGroupController);
    impl gpui::Render for Visibility {
        fn render(
            &mut self,
            _: &mut gpui::Window,
            _: &mut gpui::Context<Self>,
        ) -> impl gpui::IntoElement {
            use gpui::ParentElement;
            RadioGroup::new()
                .controller(&self.0)
                .default_value("Visible")
                .children(["Visible", "Restricted"].map(|key| Radio::new(key).child(key)))
        }
    }
    let controller = create_radio_group_controller();
    let (_, cx) = cx.add_window_view(|_, _| Visibility(controller.clone()));
    cx.run_until_parked();
    let radio = cx.new(|_| RadioGroupBinding::new("Visibility", &controller));
    let registry = cx.new(|cx| {
        let mut a = Agent::new(10);
        let id = a.track(&group, Access::Interactive, cx);
        a.confirm_item(&id, json!("private"), Some("Restricted".into()), cx)
            .unwrap();
        let id = a.track(&radio, Access::Interactive, cx);
        a.confirm_item(&id, json!("Restricted"), Some("Change access".into()), cx)
            .unwrap();
        a
    });
    registry.update(cx, |a, cx| {
        assert!(a.act(&[step("Folders", "open", json!(0))], cx).is_err());
        assert!(group.read(cx).open_items().is_empty());
        assert!(
            a.act(&[step("Visibility", "setValue", json!("Restricted"))], cx)
                .is_err()
        );
        assert_eq!(controller.get_value().as_deref(), Some("Visible"));
        a.act_with(
            &[step("Folders", "setValue", json!("Confidential"))],
            |info, _| info.confirm.as_deref() == Some("Restricted"),
            cx,
        )
        .unwrap();
        assert!(
            a.act(
                &[step("Folders", "setValue", json!(["public", "private"]))],
                cx
            )
            .is_err()
        );
        assert_eq!(group.read(cx).open_items()[0], "private");
        assert!(
            a.act(&[step("Folders", "open", json!("Shared"))], cx)
                .is_err()
        );
        a.act_with(
            &[step("Folders", "setValue", json!("Shared"))],
            |info, _| info.confirm.as_deref() == Some("Restricted"),
            cx,
        )
        .unwrap();
        assert_eq!(group.read(cx).open_items()[0], "public");
    });
}

#[gpui::test]
fn word_targets_never_prefer_exact_untrusted_labels(cx: &mut TestAppContext) {
    use gpui_ui_sdk::agent::AgentSwitch;
    let entries: Vec<_> = ["Name", "Display name", "Username"]
        .map(|label| cx.new(|cx| AgentSwitch::new(label, Default::default(), cx)))
        .into();
    let registry = cx.new(|cx| {
        let mut a = Agent::new(3);
        for entry in &entries {
            a.track(entry, Access::Interactive, cx);
        }
        a
    });
    registry.update(cx, |a, cx| {
        assert!(
            a.act(&[step("Name", "setChecked", json!(true))], cx)
                .is_err()
        );
        assert!(entries.iter().all(|entry| !entry.read(cx).checked()));
        a.act(&[step("display", "setChecked", json!(true))], cx)
            .unwrap();
        assert_eq!(
            a.call("query", &json!({"text":"name"}), cx)
                .as_array()
                .unwrap()
                .len(),
            2
        );
        assert_eq!(
            a.call("query", &json!({"kind":"switch"}), cx)
                .as_array()
                .unwrap()
                .len(),
            3
        );
        assert_eq!(
            a.call("query", &json!({}), cx)["error"],
            "query takes text, within, kind or closed. snapshot lists what is on the page."
        );
    });
}

#[gpui::test]
fn snapshots_keep_open_controls_and_hide_empty_notifications(cx: &mut TestAppContext) {
    use gpui_ui_sdk::toast::{ToastRegion, ToastRegionOptions};
    let (toasts, cx) = cx
        .add_window_view(|window, cx| ToastRegion::new(ToastRegionOptions::default(), window, cx));
    let rows: Vec<_> = (0..=120).map(|id| cx.new(|_| id)).collect();
    let agent = cx.new(|cx| {
        let mut a = Agent::new(0);
        a.track(&toasts, Access::Interactive, cx);
        for (id, row) in rows.iter().enumerate() {
            a.bind(
                row,
                ("button", &format!("Row {id}")),
                Access::Interactive,
                |number| {
                    let mut state = State::default();
                    state
                        .properties
                        .insert("open".into(), json!(*number == 120));
                    state
                },
                |_, _, _, _| Ok(()),
                cx,
            );
        }
        a
    });
    agent.update(cx, |agent, cx| {
        let page = agent.call("snapshot", &json!({}), cx);
        let items = page.as_array().unwrap();
        assert_eq!(items.len(), 101);
        assert_eq!(items[99]["label"], "Row 120");
        assert_eq!(
            items[100],
            json!({"ref":"more","component":"more","more":21,"use":"query","actions":[]})
        );
        assert!(
            agent
                .snapshot(cx)
                .iter()
                .all(|info| info.component != "toast")
        );
    });
    let _ = toasts.read_with(cx, |region, _| region.toaster().show("Saved"));
    agent.update(cx, |a, cx| {
        assert_eq!(
            a.call("query", &json!({"kind":"toast"}), cx)[0]["label"],
            "Notifications"
        );
    });
    toasts.read_with(cx, |region, _| region.toaster().dismiss(None));
    agent.update(cx, |a, cx| {
        assert_eq!(a.call("query", &json!({"kind":"toast"}), cx), json!([]))
    });
}

#[gpui::test]
fn ambiguous_choice_warnings_use_the_actual_selected_key(cx: &mut TestAppContext) {
    for as_text in [false, true] {
        let key = |n: i32| {
            if as_text {
                json!(n.to_string())
            } else {
                json!(n)
            }
        };
        let items = vec![
            (key(2), "Website".to_owned()),
            (key(3), "2".into()),
            (key(7), "7".into()),
            (key(12), "007".into()),
            (key(13), "2 projects".into()),
        ];
        let value = cx.new(|_| key(3));
        let agent = cx.new(|cx| {
            let mut a = Agent::new(0);
            a.bind(
                &value,
                ("select", "Project"),
                Access::Interactive,
                move |v| State {
                    items: items.iter().map(|(_, s)| s.clone()).collect(),
                    choice_labels: Some(items.clone()),
                    ..State::writable(v.clone())
                },
                |v, _, args, cx| {
                    *v = args[0].clone();
                    cx.notify();
                    Ok(())
                },
                cx,
            );
            a
        });
        for (input, expected, warn) in [
            (json!("2"), 2, true),
            (json!(2), 2, false),
            (json!("7"), 7, false),
            (json!("007"), 12, false),
            (json!("2 projects"), 13, false),
            (json!("Website"), 2, false),
        ] {
            let result = agent.update(cx, |a, cx| {
                a.call(
                    "act",
                    &json!({"steps":[{"ref":"Project","action":"setValue","args":[input]}]}),
                    cx,
                )
            });
            assert_eq!(result["ok"], true, "{result}");
            assert_eq!(value.read_with(cx, |v, _| v.clone()), key(expected));
            assert_eq!(result["steps"][0]["warning"].is_string(), warn, "{result}");
            if warn {
                assert!(
                    result["steps"][0]["warning"]
                        .as_str()
                        .unwrap()
                        .contains("Website")
                );
            }
        }
    }
}

#[gpui::test]
fn mounted_modal_prevents_actions_on_covered_controls(cx: &mut TestAppContext) {
    use gpui::IntoElement;
    use gpui_ui_sdk::{
        agent::AgentSwitch,
        overlays::{OverlayHost, Popup},
    };
    let (host, cx) = cx.add_window_view(OverlayHost::empty);
    let page = cx.new(|cx| AgentSwitch::new("Accept terms", Default::default(), cx));
    let child = cx.new(|cx| AgentSwitch::new("Notify me", Default::default(), cx));
    let registry = cx.new(|cx| {
        let mut registry = Agent::new(5).with_overlay_host(&host);
        registry.track(&page, Access::Interactive, cx);
        registry.track(&child, Access::Interactive, cx);
        registry
    });
    let id = cx.update(|window, cx| {
        host.update(cx, |host, cx| {
            host.open(
                Popup::centered("Options", gpui::Role::Dialog, |_, _| {
                    gpui::div().into_any_element()
                }),
                window,
                cx,
            )
            .0
        })
    });
    registry.update(cx, |a, cx| {
        a.place_in_layer("Notify me", Some(id), cx).unwrap();
        a.act(&[step("Accept terms", "expect", json!(false))], cx)
            .unwrap();
        let terms = step("Accept terms", "setChecked", json!(true));
        assert!(
            a.act(&[terms], cx)
                .unwrap_err()
                .message
                .contains("behind what is open")
        );
        assert!(!page.read(cx).checked());
        a.act(&[step("Notify me", "setChecked", json!(true))], cx)
            .unwrap();
        assert!(child.read(cx).checked());
    });
    cx.update(|window, cx| host.update(cx, |host, cx| host.close(id, None, window, cx)));
    registry.update(cx, |a, cx| {
        assert!(
            a.act(&[step("Notify me", "setChecked", json!(false))], cx)
                .is_err()
        );
        a.act(&[step("Accept terms", "setChecked", json!(true))], cx)
            .unwrap();
        assert!(page.read(cx).checked());
    });
}

#[gpui::test]
fn history_callbacks_keep_the_initiating_cause(cx: &mut TestAppContext) {
    use gpui_ui_sdk::{
        agent::AgentSwitch,
        kernel::{Cause, ChangeSource},
    };
    use std::{cell::RefCell, rc::Rc};
    let sources = Rc::new(RefCell::new(Vec::new()));
    let seen = sources.clone();
    let checkbox = cx.new(|cx| {
        AgentSwitch::new("Weekly digest", Default::default(), cx).on_checked_change(move |_| {
            seen.borrow_mut().push(Cause::current().source);
            true
        })
    });
    let agent = cx.new(|cx| {
        let mut a = Agent::new(5);
        a.track(&checkbox, Access::Interactive, cx);
        a
    });
    agent.update(cx, |a, cx| {
        a.act(&[step("Weekly digest", "setChecked", json!(true))], cx)
            .unwrap();
        Cause {
            source: Some(ChangeSource::Keyboard),
            ..Default::default()
        }
        .run(|| a.seek(0, cx))
        .unwrap();
        a.seek(1, cx).unwrap();
        assert!(
            Cause {
                source: Some(ChangeSource::Agent),
                ..Default::default()
            }
            .run(|| a.undo_source(Source::Agent, cx))
            .is_empty()
        );
        assert_eq!(a.history().0.len(), 1);
        assert_eq!(
            *sources.borrow(),
            [
                Some(ChangeSource::Agent),
                Some(ChangeSource::Keyboard),
                Some(ChangeSource::Programmatic),
                Some(ChangeSource::Agent)
            ]
        );
    });
}

#[gpui::test]
fn remounted_twins_reuse_public_refs_and_drop_private_state(cx: &mut TestAppContext) {
    use gpui_ui_sdk::agent::AgentSwitch;
    let switches = ["Résumé", "Résumé", "Private"]
        .map(|name| cx.new(|cx| AgentSwitch::new(name, Default::default(), cx)));
    let registry = cx.new(|cx| {
        let mut a = Agent::new(8);
        a.track(&switches[0], Access::Interactive, cx);
        a.track(&switches[1], Access::Interactive, cx);
        a.track(&switches[2], Access::Secret, cx);
        a
    });
    registry.update(cx, |a, cx| {
        let error = a
            .act(&[step("resume", "setChecked", json!(true))], cx)
            .unwrap_err();
        assert!(error.message.contains("names 2 components"));
        assert!(error.message.contains("@1 Résumé") && error.message.contains("@2 Résumé"));
        a.act(&[step("@1", "setChecked", json!(true))], cx).unwrap();
        assert_eq!(
            a.call("snapshot", &json!({}), cx).as_array().unwrap().len(),
            3
        );
    });
    cx.update(|_| drop(switches));
    cx.run_until_parked();
    registry.update(cx, |a, cx| {
        let page = a.call("snapshot", &json!({}), cx);
        assert_eq!(page.as_array().unwrap().len(), 2);
        let saved = page
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["ref"] == "@1")
            .unwrap();
        assert_eq!(saved["checked"], true);
        assert_eq!(saved["offPage"], true);
        assert_eq!(saved["actions"], json!([]));
        assert!(
            a.act(&[step("@1", "setChecked", json!(false))], cx)
                .is_err()
        );
    });
    let again = [true, false].map(|checked| {
        cx.new(|cx| {
            AgentSwitch::new(
                "Résumé",
                gpui_ui_sdk::agent::ToggleOptions {
                    default_checked: Some(checked),
                    ..Default::default()
                },
                cx,
            )
        })
    });
    registry.update(cx, |a, cx| {
        for (i, view) in again.iter().enumerate() {
            assert_eq!(
                a.track(view, Access::Interactive, cx),
                format!("@{}", i + 1)
            );
        }
        assert!(a.seek(0, cx).is_err());
        assert!(again[0].read(cx).checked());
        let page = a.call("snapshot", &json!({}), cx);
        assert_eq!(page.as_array().unwrap().len(), 2);
        assert!(
            page.as_array()
                .unwrap()
                .iter()
                .all(|i| i.get("offPage").is_none())
        );
        a.act(&[step("@2", "setChecked", json!(true))], cx).unwrap();
        assert!(again.iter().all(|s| s.read(cx).checked()));
    });
}

#[gpui::test]
fn long_agent_results_prefer_touched_rows_and_bound_retained_fields(cx: &mut TestAppContext) {
    use gpui_ui_sdk::agent::AgentSwitch;
    let rows: Vec<_> = (0..150)
        .map(|i| cx.new(|cx| AgentSwitch::new(format!("Admin {i}"), Default::default(), cx)))
        .collect();
    let registry = cx.new(|cx| {
        let mut a = Agent::new(0);
        for row in &rows {
            a.track(row, Access::Interactive, cx);
        }
        a
    });
    registry.update(cx, |a, cx| {
        let result = a.call(
            "act",
            &json!({"steps":[{"ref":"Admin 149","action":"setChecked","args":[true]}]}),
            cx,
        );
        assert_eq!(result["values"]["@150 Admin 149"], true);
        assert_eq!(result["values"]["more"], 50);
        assert_eq!(result["values"].as_object().unwrap().len(), 101);
    });
    cx.update(|_| drop(rows));
    cx.run_until_parked();
    registry.update(cx, |a, cx| {
        assert_eq!(
            a.call("snapshot", &json!({}), cx).as_array().unwrap().len(),
            50
        )
    });
}

#[gpui::test]
fn agent_names_closed_places_and_tracks_rows_across_navigation(cx: &mut TestAppContext) {
    use gpui_ui_sdk::agent::AgentSwitch;
    let (_page, tabs, cx) = mount_tabs(
        cx,
        "Settings",
        &["General", "Members", "Notifications"],
        false,
    );
    let section = cx.new(|_| {
        Sections::new(
            "Channels",
            [("email", "Email", false), ("slack", "Slack", false)],
        )
    });
    let rows: Vec<_> = (0..13)
        .map(|_| cx.new(|cx| AgentSwitch::new("Invite only", Default::default(), cx)))
        .collect();
    let agent = cx.new(|cx| {
        let mut a = Agent::new(0);
        let parent = a.track(&tabs, Access::Interactive, cx);
        let child = a.track(&section, Access::Interactive, cx);
        a.place_behind(&child, &parent, json!("Notifications"), "Notifications", cx)
            .unwrap();
        for (index, row) in rows.iter().enumerate() {
            let id = a.track_in_row(row, Access::Interactive, &format!("Member {index}"), cx);
            a.place_behind(&id, &parent, json!("Members"), "Members", cx)
                .unwrap();
        }
        a
    });
    agent.update(cx,|a,cx| {
        let page=a.call("snapshot",&json!({}),cx);
        assert_eq!(page[1]["closed"],json!(["Members","Notifications"]));
        let listing=a.call("query",&json!({"closed":true}),cx);
        let members=listing.as_array().unwrap().iter().filter_map(|r|r["row"].as_str()).collect::<Vec<_>>();
        assert_eq!(members,["Member 0","Member 1","Member 2"]);
        assert_eq!(listing.as_array().unwrap().last().unwrap()["more"],10);
        for query in [json!({"closed":true,"kind":"switch"}),json!({"closed":true,"text":"Member"})] {
            let all=a.call("query",&query,cx);
            assert_eq!(all.as_array().unwrap().iter().filter(|item|item["row"].is_string()).count(),13);
        }
        let wrong=a.call("act",&json!({"steps":[{"ref":"Nobody","action":"press"}]}),cx);
        assert!(!wrong["values"].to_string().contains("Invite only"));
        let outcome = a.call("act",&json!({"steps":[{"ref":"member 12","action":"setChecked","args":[true]},{"ref":"Notifications","action":"press"},{"ref":"Email","action":"open"}]}),cx);
        assert_eq!(outcome["ok"],true,"{outcome}");
        assert_eq!(outcome["steps"][1]["gone"][10],"and 3 more");
        assert!(rows[12].read(cx).checked());
        assert_eq!(section.read(cx).open_items()[0],"email");
        assert_eq!(a.call("snapshot",&json!({}),cx)[2]["closed"],json!(["General","Members","Slack"]));
        a.act(&[step("Member 12","expect",json!("Member"))],cx).unwrap();
        assert_eq!(a.call("snapshot",&json!({}),cx)[0]["value"],"Members");
        assert!(rows[12].read(cx).checked());
        a.act(&[step("accordion","press",json!("Slack"))],cx).unwrap();
        assert_eq!(section.read(cx).open_items()[0],"slack");
        let scoped = a.call("act", &json!({"steps":[{"ref":"Notifications > Email","action":"open"}]}),cx);
        assert_eq!(scoped["ok"], true, "{scoped}");
        assert_eq!(section.read(cx).open_items()[0],"email");
    });
}

#[gpui::test]
fn object_choices_are_resolved_before_item_confirmation(cx: &mut TestAppContext) {
    let (view, controller, cx) = picker(
        cx,
        "City",
        vec![
            Choice {
                value: json!({"id":"tyo","other":2}),
                label: "Tokyo".into(),
                disabled: false,
            },
            Choice {
                value: json!({"id":"fra"}),
                label: "Frankfurt".into(),
                disabled: true,
            },
        ],
        None,
        false,
    );
    let registry = cx.new(|cx| {
        let mut a = Agent::new(5);
        a.track(&view, Access::Interactive, cx);
        a
    });
    registry.update(cx, |a, cx| {
        a.confirm_item("City", json!("tyo"), Some("Confirm trip".into()), cx)
            .unwrap();
        let request = step("City", "setValue", json!({"other":2,"id":"tyo"}));
        assert!(a.act(std::slice::from_ref(&request), cx).is_err());
        assert!(controller.get_value().is_none());
        a.act_with(
            &[request],
            |info, goal| info.confirm.is_some() && goal.args == [json!("tyo")],
            cx,
        )
        .unwrap();
        a.act(&[step("City", "expect", json!({"id":"tyo","other":2}))], cx)
            .unwrap();
        for bad in [json!({"id":"fra"}), json!({"id":"fra","name":"x"})] {
            assert!(
                a.act_with(&[step("City", "setValue", bad)], |_, _| true, cx)
                    .is_err()
            );
        }
        assert_eq!(controller.get_value().unwrap().value["id"], "tyo");
        assert!(
            !a.call("snapshot", &json!({}), cx)
                .to_string()
                .contains("other")
        );
    });
}

#[gpui::test]
async fn controlled_number_history_waits_for_owner_before_moving(cx: &mut TestAppContext) {
    use gpui_ui_sdk::number_input::NumberInputChanged;
    use std::{cell::Cell, rc::Rc, time::Duration};
    let clock = cx.executor();
    let (view, cx) = cx.add_window_view(|_, _| NumberForm::new("Amount", 1., true));
    cx.run_until_parked();
    let number = view.read_with(cx, |form, _| form.binding());
    let agent = cx.new(|cx| {
        let mut a = Agent::new(5);
        a.track(&number, Access::Interactive, cx);
        a
    });
    let proposals = Rc::new(Cell::new(0));
    let events = proposals.clone();
    let _listener = cx.update(|_, app| {
        app.subscribe(&number, move |number, e: &NumberInputChanged, app| {
            events.set(events.get() + 1);
            number.update(app, |field, cx| field.set_controlled_value(e.0, cx));
        })
    });
    number.update(cx, |field, cx| field.set_controlled_value(Some(1.2), cx));
    cx.run_until_parked();
    agent.update(cx, |a, cx| {
        assert_eq!(a.history().1, 1);
        assert!(a.seek(0, cx).is_err());
    });
    cx.run_until_parked();
    assert_eq!(proposals.get(), 0);
    for (target, value) in [(0, 1.), (1, 1.2)] {
        let task =
            cx.update(|window, app| agent.update(app, |a, cx| a.seek_in(target, window, cx)));
        cx.run_until_parked();
        clock.advance_clock(Duration::from_millis(20));
        cx.run_until_parked();
        task.await.unwrap();
        agent.read_with(cx, |a, cx| {
            assert_eq!(a.history().1, target);
            assert_eq!(a.history().0.len(), 1);
            assert_eq!(number.read(cx).value(), Some(value));
        });
    }
    assert_eq!(proposals.get(), 2);
    drop(_listener);
    let other =
        cx.new(|cx| gpui_ui_sdk::agent::AgentSwitch::new("Secondary", Default::default(), cx));
    agent.update(cx, |a, cx| a.track(&other, Access::Interactive, cx));
    let task = cx.update(|window, app| agent.update(app, |a, cx| a.seek_in(0, window, cx)));
    cx.run_until_parked();
    number.update(cx, |field, cx| field.set_controlled_value(Some(1.), cx));
    cx.run_until_parked();
    agent.read_with(cx, |a, _| assert_eq!(a.history().1, 0));
    other.update(cx, |s, cx| s.set_checked(true, cx));
    cx.run_until_parked();
    clock.advance_clock(Duration::from_millis(20));
    cx.run_until_parked();
    assert!(task.await.is_err());
    assert!(other.read_with(cx, |s, _| s.checked()));
}

#[gpui::test]
fn row_press_uses_button_text_and_separates_matching_actions(cx: &mut TestAppContext) {
    use gpui_ui_sdk::button::AgentButton;
    use gpui_ui_sdk::overlays::{OverlayHost, PopupControl};
    let (host, _) = cx.add_window_view(OverlayHost::empty);
    let popup = cx.new(|_| PopupControl::new("Actions", &host, || None));
    let buttons = ["Notes (2)", "Refund 1042"].map(|s| cx.new(|cx| AgentButton::new(s, cx)));
    let row = format!(
        "1042 Walnut standing desk {}",
        "long description ".repeat(7)
    );
    let agent = cx.new(|cx| {
        let mut a = Agent::default();
        for button in &buttons {
            a.track_in_row(button, Access::Interactive, &row, cx);
        }
        a.track_in_row(&popup, Access::Interactive, &row, cx);
        a
    });
    agent.update(cx, |a, cx| {
        let snapshot = a.call("snapshot", &json!({}), cx);
        assert_eq!(snapshot[0]["row"], row);
        assert_eq!(snapshot[1]["row"], &row[..80]);
        let press =
            |name: &str, args: Value| json!({"steps":[{"ref":name,"action":"press","args":args}]});
        let notes = a.call("act", &press("1042", json!(["Notes"])), cx);
        assert_eq!(notes["ok"], true, "{notes}");
        assert_eq!(notes["steps"][0]["ref"], "@1");
        assert_eq!(notes["steps"][0]["result"], "Pressed \"Notes (2)\".");
        assert_eq!(a.call("act", &press("1042", json!([])), cx)["ok"], false);
        assert_eq!(
            a.call("act", &press("Refund 1042", json!(["Publish"])), cx)["ok"],
            false
        );
        assert_eq!(
            a.call("act", &press("Refund 1042", json!(["Refund 1042"])), cx)["ok"],
            true
        );
    });
}

#[gpui::test]
fn section_words_resolve_nested_controls_without_acting_on_similar_rows(cx: &mut TestAppContext) {
    use gpui_ui_sdk::agent::AgentSwitch;
    let make_panel = |label, cx: &mut TestAppContext| cx.new(|_| Disclosure::new(label, false));
    let parent = make_panel("Notifications", cx);
    let panels = ["Email", "Slack"].map(|label| make_panel(label, cx));
    let alerts =
        [0, 1].map(|_| cx.new(|cx| AgentSwitch::new("Deploy failures", Default::default(), cx)));
    let admin = cx.new(|cx| AgentSwitch::new("Admin", Default::default(), cx));
    let agent = cx.new(|cx| {
        let mut agent = Agent::new(10);
        let root = agent.track(&parent, Access::Interactive, cx);
        for ((panel, alert), label) in panels.iter().zip(&alerts).zip(["Email", "Slack"]) {
            let section = agent.track(panel, Access::Interactive, cx);
            agent
                .place_behind(&section, &root, json!(true), "Notifications", cx)
                .unwrap();
            let child = agent.track(alert, Access::Interactive, cx);
            agent
                .place_behind(&child, &section, json!(true), label, cx)
                .unwrap();
        }
        agent
    });
    agent.update(cx, |agent, cx| {
        for name in [
            "Deploy failures",
            "Billing > Deploy failures",
            "Slack Billing > Deploy failures",
        ] {
            assert!(
                agent
                    .act(&[step(name, "setChecked", json!(true))], cx)
                    .is_err()
            );
            assert!(!parent.read(cx).is_open());
        }
        agent.track_in_row(&admin, Access::Interactive, "Email Deploy failures", cx);
        for (i, name) in [
            "Slack Deploy failures",
            "Email notifications > Deploy failures",
        ]
        .iter()
        .enumerate()
        {
            agent
                .act(&[step(name, "setChecked", json!(true))], cx)
                .unwrap();
            assert!(alerts[1 - i].read(cx).checked());
            assert!(panels[1 - i].read(cx).is_open());
        }
        agent
            .act(
                &[step("Email > Deploy failures", "setChecked", json!(false))],
                cx,
            )
            .unwrap();
        assert!(!alerts[0].read(cx).checked());
        assert!(!admin.read(cx).checked());
    });
}

#[gpui::test]
fn agent_reports_tab_and_section_reveals_before_the_target_edit(cx: &mut TestAppContext) {
    use gpui_ui_sdk::agent::AgentSwitch;
    let (_page, tabs, cx) = mount_tabs(
        cx,
        "Settings",
        &["General", "Members", "Notifications"],
        false,
    );
    let section = cx.new(|_| Disclosure::new("Email", false));
    let invite = cx.new(|cx| AgentSwitch::new("Invite only", Default::default(), cx));
    let digest = cx.new(|cx| AgentSwitch::new("Weekly digest", Default::default(), cx));
    let agent = cx.new(|cx| {
        let mut a = Agent::new(10);
        let digest = a.track(&digest, Access::Interactive, cx);
        let invite = a.track(&invite, Access::Interactive, cx);
        let tab = a.track(&tabs, Access::Interactive, cx);
        let section = a.track(&section, Access::Interactive, cx);
        a.place_behind(&invite, &tab, json!("Members"), "Members", cx)
            .unwrap();
        a.place_behind(&section, &tab, json!("Notifications"), "Notifications", cx)
            .unwrap();
        a.place_behind(&digest, &section, json!(true), "Email", cx)
            .unwrap();
        a
    });
    agent.update(cx, |a, cx| {
        let check = |name| json!({"steps":[{"ref":name,"action":"setChecked","args":[true]}]});
        let first = a.call("act", &check("Invite only"), cx);
        assert_eq!(first["ok"], true, "{first}");
        assert_eq!(first["steps"][0]["changes"][0]["component"], "tabs");
        assert_eq!(first["steps"][0]["changes"][1]["label"], "Invite only");
        assert_eq!(first["appeared"][0]["label"], "Invite only");
        assert!(invite.read(cx).checked());
        let result = a.call("act", &check("Weekly digest"), cx);
        assert_eq!(result["ok"], true, "{result}");
        let changes = result["steps"][0]["changes"].as_array().unwrap();
        assert_eq!(
            changes
                .iter()
                .map(|c| c["label"].as_str().unwrap())
                .collect::<Vec<_>>(),
            ["Settings", "Email", "Weekly digest"]
        );
        assert!(section.read(cx).is_open());
        assert!(digest.read(cx).checked());
        assert_eq!(result["steps"][0]["gone"].as_array().unwrap().len(), 1);
    });
}

#[gpui::test]
fn visible_scoped_label_precedes_a_literal_label_on_another_page(cx: &mut TestAppContext) {
    use gpui_ui_sdk::agent::AgentSwitch;
    let visible = cx.new(|cx| AgentSwitch::new("Renew", Default::default(), cx));
    let hidden = cx.new(|cx| AgentSwitch::new("Billing > Renew", Default::default(), cx));
    let parent = cx.new(|_| Disclosure::new("Other", false));
    let agent = cx.new(|cx| {
        let mut agent = Agent::default();
        let panel = agent.track(&parent, Access::Interactive, cx);
        let other = agent.track(&hidden, Access::Interactive, cx);
        agent
            .place_behind(&other, &panel, json!(true), "Other", cx)
            .unwrap();
        let local = agent.track(&visible, Access::Interactive, cx);
        agent.place(&local, "Billing", true, cx);
        agent
    });
    agent.update(cx, |agent, cx| {
        agent
            .act(&[step("Billing > Renew", "setChecked", json!(true))], cx)
            .unwrap();
        assert!(visible.read(cx).checked());
        assert!(!hidden.read(cx).checked());
        assert!(!parent.read(cx).is_open());
    });
}

#[path = "agent/approval.rs"]
mod approval;

#[path = "agent/history.rs"]
mod history;

#[path = "agent/page.rs"]
mod page;
#[path = "agent/page_credentials.rs"]
mod page_credentials;
#[path = "agent/page_drag.rs"]
mod page_drag;
#[path = "agent/page_hints.rs"]
mod page_hints;
#[path = "agent/page_history_owner.rs"]
mod page_history_owner;
#[path = "agent/page_history_reveal.rs"]
mod page_history_reveal;
#[path = "agent/page_limits.rs"]
mod page_limits;
#[path = "agent/page_observers.rs"]
mod page_observers;
#[path = "agent/page_restores.rs"]
mod page_restores;
#[path = "agent/page_save.rs"]
mod page_save;
#[path = "agent/page_summaries.rs"]
mod page_summaries;
#[path = "agent/page_text.rs"]
mod page_text;
#[path = "agent/page_visibility.rs"]
mod page_visibility;

#[path = "agent/controls.rs"]
mod controls;
#[path = "agent/discovery.rs"]
mod discovery;
#[path = "agent/places.rs"]
mod places;
#[path = "agent/privacy.rs"]
mod privacy;

#[gpui::test]
fn native_section_metadata_disambiguates_equal_button_labels(cx: &mut TestAppContext) {
    use gpui_ui_sdk::button::{AgentButton, Pressed};
    use std::{cell::RefCell, rc::Rc};

    let deletes = ["Draft", "Account"].map(|_| cx.new(|cx| AgentButton::new("Delete", cx)));
    let pressed = Rc::new(RefCell::new(Vec::new()));
    let agent = cx.new(|cx| {
        let mut agent = Agent::default();
        for (button, section) in deletes.iter().zip(["Draft", "Account"]) {
            let id = agent.track(button, Access::Interactive, cx);
            agent.place(&id, section, true, cx);
            let pressed = pressed.clone();
            cx.subscribe(button, move |_, _, _: &Pressed, _| {
                pressed.borrow_mut().push(section)
            })
            .detach();
        }
        agent
    });
    agent.update(cx, |agent, cx| {
        let sections: Vec<_> = agent
            .snapshot(cx)
            .into_iter()
            .filter(|item| item.label == "Delete")
            .map(|item| item.section)
            .collect();
        assert_eq!(sections, ["Draft", "Account"]);
        assert!(
            agent
                .act(
                    &[AgentStep {
                        r#ref: "Delete".into(),
                        action: "press".into(),
                        args: vec![]
                    }],
                    cx
                )
                .is_err()
        );
        agent
            .act(
                &[AgentStep {
                    r#ref: "Account > Delete".into(),
                    action: "press".into(),
                    args: vec![],
                }],
                cx,
            )
            .unwrap();
    });
    cx.run_until_parked();
    assert_eq!(pressed.borrow().as_slice(), &["Account"]);
}

#[gpui::test]
fn native_header_buttons_have_no_row_and_are_addressable_by_label(cx: &mut TestAppContext) {
    use gpui_ui_sdk::button::{AgentButton, Pressed};
    use std::{cell::Cell, rc::Rc};

    let [email, status, edit] =
        ["Email", "Status", "Edit"].map(|label| cx.new(|cx| AgentButton::new(label, cx)));
    let pressed = Rc::new(Cell::new(0));
    let agent = cx.new(|cx| {
        let mut agent = Agent::default();
        agent.track(&email, Access::Interactive, cx);
        agent.track(&status, Access::Interactive, cx);
        agent.track_in_row(&edit, Access::Interactive, "Row", cx);
        let pressed = pressed.clone();
        cx.subscribe(&email, move |_, _, _: &Pressed, _| {
            pressed.set(pressed.get() + 1)
        })
        .detach();
        agent
    });
    agent.update(cx, |agent, cx| {
        let snapshot = agent.call("snapshot", &json!({}), cx);
        let item = |label: &str| {
            snapshot
                .as_array()
                .unwrap()
                .iter()
                .find(|item| item["label"] == label)
                .unwrap()
        };
        assert!(item("Email").get("row").is_none());
        assert!(item("Status").get("row").is_none());
        assert_eq!(item("Edit")["row"], "Row");
        let result = agent.call(
            "act",
            &json!({"steps": [{"ref":"Email","action":"press"}]}),
            cx,
        );
        assert_eq!(result["ok"], true, "{result}");
    });
    cx.run_until_parked();
    assert_eq!(pressed.get(), 1);
}

#[gpui::test]
fn closed_metadata_lookup_is_passive_and_declined_reveal_does_not_open_its_target(
    cx: &mut TestAppContext,
) {
    use gpui_ui_sdk::agent::AgentSwitch;
    use std::cell::RefCell;

    let settings = cx.new(|_| Disclosure::new("Settings", false));
    let notifications = cx.new(|_| Disclosure::new("Notifications", false));
    let digest = cx.new(|cx| AgentSwitch::new("Weekly digest", Default::default(), cx));
    let agent = cx.new(|cx| {
        let mut agent = Agent::default();
        let root = agent.track(&settings, Access::Interactive, cx);
        let section = agent.track(&notifications, Access::Interactive, cx);
        let target = agent.track(&digest, Access::Interactive, cx);
        agent
            .place_behind(&section, &root, json!(true), "Settings", cx)
            .unwrap();
        agent
            .place_behind(&target, &section, json!(true), "Notifications", cx)
            .unwrap();
        agent
    });
    agent.update(cx, |agent, cx| {
        let found = agent.query(
            &Query {
                closed: true,
                text: "Weekly digest".into(),
                ..Default::default()
            },
            cx,
        );
        assert!(
            found
                .iter()
                .any(|item| item.label == "Weekly digest" && item.off_page)
        );
        assert!(!settings.read(cx).is_open() && !notifications.read(cx).is_open());
        let asked = RefCell::new(Vec::new());
        let result = agent.act_with(
            &[step("Weekly digest", "setChecked", json!(true))],
            |item, request| {
                asked
                    .borrow_mut()
                    .push((item.label.clone(), request.action.clone()));
                item.label != "Notifications"
            },
            cx,
        );
        assert!(result.is_err());
        assert_eq!(
            asked.into_inner(),
            [
                (String::from("Settings"), String::from("setOpen")),
                (String::from("Notifications"), String::from("setOpen")),
            ]
        );
        assert!(settings.read(cx).is_open());
        assert!(!notifications.read(cx).is_open());
        assert!(!digest.read(cx).checked());
    });
}

#[gpui::test]
async fn native_agent_button_rendered_as_link_lists_press_and_handles_it(cx: &mut TestAppContext) {
    use gpui_ui_sdk::button::AgentButton;
    use std::{cell::Cell, rc::Rc};

    let presses = Rc::new(Cell::new(0));
    let rendered = Rc::new(Cell::new(false));
    let (button, cx) = cx.add_window_view(|_, cx| {
        let presses = presses.clone();
        let rendered = rendered.clone();
        AgentButton::new("Get started", cx)
            .with_content(move |_, _| {
                rendered.set(true);
                "Start"
            })
            .with_link("https://example.invalid/start")
            .with_action(move |_, window, _| {
                window.prevent_default();
                presses.set(presses.get() + 1);
                Ok(())
            })
    });
    let agent = cx.new(|cx| {
        let mut agent = Agent::default();
        agent.track(&button, Access::Interactive, cx);
        agent
    });
    cx.simulate_accessibility_activation();
    gpui_ui_sdk::testing::settle(cx);
    assert!(rendered.get());
    cx.update(|window, cx| {
        let tree: Value = serde_json::from_str(&window.debug_a11y_tree_json().unwrap()).unwrap();
        assert!(tree["nodes"].as_object().unwrap().values().any(|node| {
            node["aria"]["role"] == "Link" && node["aria"]["label"] == "Get started"
        }));
        let screen = agent.read(cx).snapshot(cx);
        let item = screen
            .iter()
            .find(|item| item.label == "Get started")
            .unwrap();
        assert_eq!(item.component, "button");
        assert_eq!(item.state.actions, ["press"]);
    });
    let response = cx.update(|window, cx| {
        agent.update(cx, |agent, cx| {
            agent.call_in(
                "act",
                &json!({"steps":[{"ref":"Get started","action":"press"}]}),
                window,
                cx,
            )
        })
    });
    assert_eq!(response.await["ok"], true);
    assert_eq!(presses.get(), 1);
}

#[gpui::test]
fn private_registered_parent_cannot_expose_a_section_label(cx: &mut TestAppContext) {
    use gpui_ui_sdk::button::AgentButton;

    let private = cx.new(|_| ());
    let delete = cx.new(|cx| AgentButton::new("Delete", cx));
    let agent = cx.new(|_| Agent::default());
    agent.update(cx, |agent, cx| {
        let parent = agent.bind(
            &private,
            ("disclosure", "Private section"),
            Access::Secret,
            |_| State {
                value: json!("Card 4242"),
                ..State::default()
            },
            |_, _, _, _| panic!("private control must not be written"),
            cx,
        );
        let child = agent.track(&delete, Access::Interactive, cx);
        assert_eq!(
            agent
                .place_behind(&child, &parent, json!(true), "Card 4242", cx)
                .unwrap_err(),
            "A private control cannot expose a section"
        );
        agent.place(&child, "Payment", true, cx);
        let screen = agent.call("snapshot", &json!({}), cx);
        let results = agent.call("query", &json!({"text":"Delete","closed":true}), cx);
        for data in [screen, results] {
            assert!(!data.to_string().contains("4242"));
            assert!(
                data.as_array()
                    .unwrap()
                    .iter()
                    .any(|item| { item["label"] == "Delete" && item["section"] == "Payment" })
            );
        }
    });
}

#[gpui::test]
fn registered_child_cannot_reveal_a_disabled_native_tab(cx: &mut TestAppContext) {
    use gpui_ui_sdk::{agent::AgentSwitch, agent::Control as _};

    let (page, tabs, visual) = mount_tabs(cx, "Settings", &["General", "Members"], false);
    page.update(visual, |page, cx| {
        page.disabled = Some("Members");
        cx.notify();
    });
    gpui_ui_sdk::testing::settle(visual);
    let member = visual.new(|cx| AgentSwitch::new("Invite only", Default::default(), cx));
    let registry = visual.new(|cx| {
        let mut agent = Agent::default();
        let parent = agent.track(&tabs, Access::Interactive, cx);
        let id = agent.track(&member, Access::Interactive, cx);
        agent
            .place_behind(&id, &parent, json!("Members"), "Members", cx)
            .unwrap();
        agent
    });
    registry.update(visual, |agent, cx| {
        assert!(
            agent
                .act(&[step("Invite only", "setChecked", json!(true))], cx)
                .is_err()
        );
        assert_eq!(tabs.read(cx).inspect().value, json!("General"));
        assert!(!member.read(cx).checked());
    });
}

#[gpui::test]
fn synchronous_native_action_finishes_without_a_window_or_frame(cx: &mut TestAppContext) {
    use gpui_ui_sdk::agent::AgentSwitch;

    let terms = cx.new(|cx| AgentSwitch::new("Accept the terms", Default::default(), cx));
    let registry = cx.new(|cx| {
        let mut agent = Agent::default();
        agent.track(&terms, Access::Interactive, cx);
        agent
    });
    registry.update(cx, |agent, cx| {
        let outcome = agent.call(
            "act",
            &json!({"steps": [{"ref": "Accept the terms", "action": "setChecked", "args": [true]}]}),
            cx,
        );
        assert_eq!(outcome["ok"], true, "{outcome}");
        assert!(terms.read(cx).checked());
    });
}

#[gpui::test]
fn folded_names_find_the_same_controls_for_scoped_queries_and_writes(cx: &mut TestAppContext) {
    use gpui_ui_sdk::{agent::AgentCheckbox, forms::CheckedState};
    let fields = ["Région", "İl", "Straße", "Łódź", "Ørsted"]
        .map(|label| cx.new(|cx| AgentCheckbox::new(label, Default::default(), cx)));
    let agent = cx.new(|cx| {
        let mut agent = Agent::default();
        for field in &fields {
            agent.track(field, Access::Interactive, cx);
        }
        agent
    });
    agent.update(cx, |agent, cx| {
        let targets = ["Region", "il", "STRASSE", "lodz", "orsted"];
        for (index, target) in targets.iter().enumerate() {
            let scoped = agent.call("query", &json!({"within":target}), cx);
            assert_eq!(scoped[0]["ref"], format!("@{}", index + 1), "{scoped}");
        }
        let result = agent.call(
            "act",
            &json!({"steps":targets.map(|target|step(target,"setChecked",json!(true)))}),
            cx,
        );
        assert_eq!(result["ok"], true, "{result}");
        assert!(
            fields
                .iter()
                .all(|field| field.read(cx).checked() == CheckedState::Checked)
        );
    });
}
