//! Cross-control focus, controlled keys and selective agent undo in a single mounted form.
use gpui::{App, Context, Entity, KeyDownEvent, TestAppContext, Window, div, prelude::*};
use gpui_ui_sdk::{
    agent::{Access, Agent, Source},
    checkbox::Checkbox,
    collapsible::{Collapsible, CollapsiblePanel, CollapsibleTrigger},
    forms::CheckedState,
    lists::ListItem,
    page::AgentStep,
    segmented_control::{
        SegmentedControl, SegmentedControlController, SegmentedControlItem,
        create_segmented_control_controller,
    },
    select::{
        Select, SelectBinding, SelectContent, SelectController, SelectItem, SelectTrigger,
        SelectValue,
    },
    slider::{SliderBinding, SliderControl, SliderOptions, SliderThumb, SliderTrack},
    switch::Switch,
};
use std::{cell::Cell, rc::Rc};

const HOSTS: [&str; 5] = [
    "Ada Lovelace",
    "Grace Hopper",
    "Alan Turing",
    "Margaret Hamilton",
    "Katherine Johnson",
];

const FORMATS: [&str; 3] = ["Remote", "In person", "Hybrid"];

struct Format(SegmentedControlController);
impl Format {
    fn selected(&self) -> Option<usize> {
        let value = self.0.get_value()?;
        FORMATS.iter().position(|item| *item == value.as_str())
    }
}
impl gpui_ui_sdk::agent::Control for Format {
    fn name(&self) -> (&str, &str) {
        ("segmented-control", "Meeting format")
    }
    fn inspect(&self) -> gpui_ui_sdk::agent::State {
        gpui_ui_sdk::agent::State {
            value: self.selected().unwrap_or_default().into(),
            items: FORMATS.map(String::from).into(),
            actions: vec!["setValue"],
            ..Default::default()
        }
    }
    fn apply(
        &mut self,
        action: &str,
        args: &[serde_json::Value],
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let ("setValue", [value]) = (action, args) else {
            return Err("Expected one format".into());
        };
        let index = FORMATS
            .iter()
            .position(|item| Some(*item) == value.as_str())
            .or_else(|| usize::try_from(value.as_u64()?).ok())
            .ok_or("Unknown format")?;
        let key = *FORMATS.get(index).ok_or("Unknown format")?;
        if self.selected() != Some(index)
            && !self.0.set_value(Some(key.into()), Default::default(), cx)
        {
            return Err("Unavailable format".into());
        }
        cx.notify();
        Ok(())
    }
}

struct Controls {
    agent: Entity<Agent>,
    assignee: SelectController,
    initial_focus: bool,
    host_binding: Entity<SelectBinding>,
    location: Entity<Format>,
    duration: Entity<SliderBinding>,
    reminders: Rc<Cell<bool>>,
    details: Rc<Cell<bool>>,
    agenda: Rc<Cell<CheckedState>>,
}

impl Controls {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let assignee = SelectController::new();
        let host_binding = cx.new(|cx| SelectBinding::new("Host", &assignee, window, cx));
        let location = cx.new(|_| Format(create_segmented_control_controller()));
        let duration = cx.new(|cx| {
            SliderBinding::new(
                "Duration in minutes",
                SliderOptions {
                    min: 15.,
                    max: 120.,
                    step: 15.,
                    default_value: Some(45.0.into()),
                    ..Default::default()
                },
                |s| {
                    s.child(
                        SliderControl::new().w_full().h_7().child(
                            SliderTrack::new()
                                .w_full()
                                .h_1()
                                .child(SliderThumb::new().size_4()),
                        ),
                    )
                },
                cx,
            )
        });
        let agent = cx.new(|_| Agent::new(64));
        cx.observe(&agent, |_, _, cx| cx.notify()).detach();
        cx.observe(&host_binding, |_, _, cx| cx.notify()).detach();
        cx.observe(&duration, |_, _, cx| cx.notify()).detach();
        cx.observe(&location, |_, _, cx| cx.notify()).detach();

        Self {
            agent,
            assignee,
            initial_focus: true,
            host_binding,
            location,
            duration,
            reminders: Rc::new(Cell::new(true)),
            details: Default::default(),
            agenda: Rc::new(Cell::new(CheckedState::Unchecked)),
        }
    }
    fn apply_preset(&self, cx: &mut App) {
        let steps = [
            ("Host", serde_json::json!("Ada Lovelace")),
            ("Meeting format", serde_json::json!("Hybrid")),
            ("Duration in minutes", serde_json::json!(60)),
        ]
        .map(|(target, value)| AgentStep {
            r#ref: target.into(),
            action: "setValue".into(),
            args: vec![value],
        });
        let agent = self.agent.clone();
        cx.defer(move |cx| {
            agent.update(cx, |agent, cx| {
                agent.act(&steps, cx).expect("preset values are available");
            })
        });
    }
}

impl Render for Controls {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if std::mem::take(&mut self.initial_focus) {
            let focus = self.assignee.clone();
            let agent = self.agent.clone();
            let host = self.host_binding.clone();
            let location = self.location.clone();
            let duration = self.duration.clone();
            window.defer(cx, move |window, cx| {
                focus.focus(window, cx);
                // Snapshot the controls only once their initial values are mounted.
                agent.update(cx, |agent, cx| {
                    agent.track(&host, Access::Interactive, cx);
                    agent.track(&location, Access::Interactive, cx);
                    agent.track(&duration, Access::Interactive, cx);
                });
            });
        }
        let reminders = self.reminders.clone();
        let details = self.details.clone();
        let agenda = self.agenda.clone();
        div()
            .flex()
            .flex_col()
            .size_full()
            .on_key_down(|event: &KeyDownEvent, window, cx| {
                let stroke = &event.keystroke;
                let m = stroke.modifiers;
                if stroke.key == "tab" && !m.alt && !m.control && !m.platform {
                    if m.shift {
                        window.focus_prev(cx);
                    } else {
                        window.focus_next(cx);
                    }
                    cx.stop_propagation();
                }
            })
            .child(
                Select::new()
                    .controller(&self.assignee)
                    .default_value(HOSTS[1])
                    .items(HOSTS.map(|name| ListItem::new(name, name).disabled(name == HOSTS[2])))
                    .child(SelectTrigger::new().child(SelectValue::new()))
                    .child(SelectContent::new().children(HOSTS.map(|name| {
                        SelectItem::new(name)
                            .label(name)
                            .disabled(name == HOSTS[2])
                            .child(name)
                    }))),
            )
            .child(
                SegmentedControl::new()
                    .controller(&self.location.read(cx).0)
                    .default_value(FORMATS[0])
                    .children(FORMATS.map(|name| SegmentedControlItem::new(name).child(name))),
            )
            .child(self.duration.clone())
            .child(
                Switch::new()
                    .checked(reminders.get())
                    .child("Reminders")
                    .on_checked_change(move |value, _, _, _| {
                        reminders.set(*value);
                    }),
            )
            .child(
                Collapsible::new()
                    .on_open_change(move |open, _| details.set(open))
                    .child(CollapsibleTrigger::new().child("Details"))
                    .child(
                        CollapsiblePanel::new().child(
                            Checkbox::new()
                                .checked(agenda.get())
                                .child("Agenda")
                                .on_checked_change(move |value, _, _, _| agenda.set(*value)),
                        ),
                    ),
            )
    }
}

#[gpui::test]
fn undo_preset_keeps_a_later_duration_edit(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(Controls::new);
    view.update(cx, |view, cx| view.apply_preset(cx));
    cx.run_until_parked();
    let duration = view.read_with(cx, |controls, cx| {
        assert_eq!(controls.assignee.get_value().as_deref(), Some(HOSTS[0]));
        assert_eq!(controls.location.read(cx).selected(), Some(2));
        assert_eq!(controls.duration.read(cx).get_value().as_ref()[0], 60.);
        controls.duration.clone()
    });
    cx.focus(&duration);
    // A held key is a live edit. Release it to commit before undoing.
    cx.simulate_keystrokes("right");
    cx.simulate_event(gpui::KeyUpEvent {
        keystroke: gpui::Keystroke {
            key: "right".into(),
            ..Default::default()
        },
    });
    cx.run_until_parked();
    let agent = view.read_with(cx, |view, _| view.agent.clone());
    agent.update(cx, |agent, cx| {
        let failures = agent.undo_source(Source::Agent, cx);
        assert!(failures.is_empty(), "{failures:?}");
    });
    cx.run_until_parked();
    view.read_with(cx, |controls, cx| {
        assert_eq!(controls.assignee.get_value().as_deref(), Some(HOSTS[1]));
        assert_eq!(controls.location.read(cx).selected(), Some(0));
        assert_eq!(controls.duration.read(cx).get_value().as_ref()[0], 75.);
    });
}

#[gpui::test]
fn tab_dismisses_the_picker_and_moves_to_the_next_control(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(Controls::new);
    cx.simulate_keystrokes("down down tab right");
    view.read_with(cx, |controls, cx| {
        assert!(!controls.assignee.is_open());
        assert_eq!(controls.assignee.get_value().as_deref(), Some(HOSTS[1]));
        assert_eq!(controls.location.read(cx).selected(), Some(1));
    });
    cx.simulate_keystrokes("tab right");
    view.read_with(cx, |controls, cx| {
        assert_eq!(controls.duration.read(cx).get_value().as_ref()[0], 60.);
    });
}

fn press_space(cx: &mut gpui::VisualTestContext) {
    cx.simulate_keystrokes("space");
    cx.simulate_event(gpui::KeyUpEvent {
        keystroke: gpui::Keystroke {
            key: "space".into(),
            ..Default::default()
        },
    });
}

#[gpui::test]
fn tab_and_space_operate_controlled_widgets(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(Controls::new);
    cx.simulate_keystrokes("tab tab tab");
    press_space(cx);
    view.read_with(cx, |controls, _| assert!(!controls.reminders.get()));
    cx.simulate_keystrokes("tab");
    press_space(cx);
    view.read_with(cx, |controls, _| assert!(controls.details.get()));
    cx.simulate_keystrokes("tab");
    press_space(cx);
    view.read_with(cx, |controls, _| {
        assert_eq!(controls.agenda.get(), CheckedState::Checked)
    });
}
