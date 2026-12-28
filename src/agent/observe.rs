use super::{Agent, Change};
use crate::kernel::{ChangeReason, ChangeSource};
use gpui::{App, Context, Entity, Subscription};
use serde_json::Value;

/// An accepted control request, including requests awaiting an owner update.
#[derive(Clone, Debug)]
pub struct RequestedChange {
    /// Which stream receives this transition. None delivers a discrete edit to both streams.
    pub mode: Option<Observation>,
    /// The affected property.
    pub key: &'static str,
    /// Value immediately before this step or gesture.
    pub previous: Value,
    /// Proposed value.
    pub value: Value,
    /// Cause of the request.
    pub reason: ChangeReason,
    /// Input device or caller.
    pub input: ChangeSource,
    /// Thumb index when editing a slider.
    pub thumb: Option<usize>,
}

pub(super) struct Observed(pub Option<Observation>, pub Change);
impl gpui::EventEmitter<Observed> for Agent {}

/// Selects which value transitions a listener receives.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Observation {
    /// Completed changes, with the value before the interaction as the baseline.
    #[default]
    Committed,
    /// Each observed edit, without a second event when the interaction commits.
    Live,
}

/// Observe registered controls on this agent, including controls off-page.
/// Dropping the returned subscription stops delivery.
pub fn observe(
    agent: &Entity<Agent>,
    mode: Observation,
    mut listener: impl FnMut(&Change, &mut App) + 'static,
    cx: &mut App,
) -> Subscription {
    cx.subscribe(agent, move |_, event: &Observed, cx| {
        if event.0.is_none_or(|source| source == mode) {
            listener(&event.1, cx);
        }
    })
}

impl Agent {
    pub(super) fn observe_control<T: super::Control>(
        view: &Entity<T>,
        key: u64,
        cx: &mut Context<Self>,
    ) -> Option<Subscription> {
        let owner = cx.weak_entity();
        T::observe_requests(
            view,
            move |request, app| {
                _ = owner.update(app, |agent, cx| agent.report_request(key, request, cx));
            },
            cx,
        )
    }

    fn report_request(&self, registration: u64, request: RequestedChange, cx: &mut Context<Self>) {
        let Some(entry) = self.entries.get(&registration) else {
            return;
        };
        let redact = |value| {
            if entry.access.private() {
                Value::from("[redacted]")
            } else {
                value
            }
        };
        let restore = self
            .restoring_request
            .as_ref()
            .filter(|(id, key, value, _)| {
                *id == registration && *key == request.key && *value == request.value
            });
        cx.emit(Observed(
            request.mode,
            Change {
                registration,
                id: entry.info.id.clone(),
                component: entry.info.component.clone(),
                label: entry.info.label.clone(),
                key: request.key,
                previous: redact(request.previous),
                value: redact(request.value),
                source: if restore.is_some() {
                    super::Source::History
                } else if request.input == ChangeSource::Agent {
                    super::Source::Agent
                } else {
                    super::Source::User
                },
                input: Some(restore.map_or(request.input, |(_, _, _, source)| *source)),
                thumb: request.thumb,
                reason: request.reason.as_str().into(),
                reverted: false,
            },
        ));
    }

    /// Register a password field for redacted change notifications only.
    /// It exposes no actions and neither reads nor retains the password.
    ///
    /// # Panics
    ///
    /// Only on a broken internal invariant: registering always adds an entry.
    pub fn track_password(
        &mut self,
        view: &Entity<crate::text::PasswordEditor>,
        label: &str,
        cx: &mut Context<Self>,
    ) -> String {
        let id = self.bind(
            view,
            ("password-input", label),
            super::Access::Secret,
            |_| unreachable!(),
            |_, _, _, _| unreachable!(),
            cx,
        );
        self.observe_password(view, cx);
        id
    }

    pub(super) fn observe_password(
        &mut self,
        view: &Entity<crate::text::PasswordEditor>,
        cx: &mut Context<Self>,
    ) {
        let key = self.next;
        let subscription = cx.subscribe(
            view,
            move |agent, _, event: &crate::text::PasswordEdit, cx| {
                agent.report_request(
                    key,
                    RequestedChange {
                        mode: None,
                        key: "value",
                        previous: Value::Null,
                        value: Value::Null,
                        thumb: None,
                        reason: if event.user {
                            ChangeReason::InputChange
                        } else {
                            ChangeReason::Imperative
                        },
                        input: event.source,
                    },
                    cx,
                );
            },
        );
        self.entries.get_mut(&key).unwrap().requests = Some(subscription);
    }

    /// Subscribe to changes for controls visible to this agent at delivery time.
    /// Opening and closing a disclosure is also reported while it is off-page.
    /// Dropping the returned subscription stops delivery.
    pub fn subscribe(
        agent: &Entity<Self>,
        mode: Observation,
        mut listener: impl FnMut(&Change, &mut App) + 'static,
        cx: &mut App,
    ) -> Subscription {
        let owner = agent.downgrade();
        observe(
            agent,
            mode,
            move |change, cx| {
                if owner
                    .upgrade()
                    .and_then(|agent| agent.read(cx).current(change.registration, cx))
                    .is_some_and(|component| !component.off_page || change.key == "open")
                {
                    listener(change, cx);
                }
            },
            cx,
        )
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "agent")))]
mod tests {
    use super::*;
    use crate::{
        agent::AgentCheckbox,
        agent::{Access, Source, Step},
        basic::Collapsible,
        forms::CheckedState,
    };
    use gpui::{AppContext, Context, TestAppContext, VisualContext, div};
    use serde_json::json;
    use std::{cell::RefCell, rc::Rc};

    #[derive(Clone, Default)]
    struct Events(Rc<RefCell<Vec<Change>>>);

    impl Events {
        fn listener(&self) -> impl FnMut(&Change, &mut App) + 'static {
            let events = self.clone();
            move |change, _| events.0.borrow_mut().push(change.clone())
        }
    }

    fn checkbox(cx: &mut Context<AgentCheckbox>) -> AgentCheckbox {
        AgentCheckbox::new("Send a weekly digest", Default::default(), cx)
    }

    #[gpui::test]
    fn observation_reports_controlled_requests_once_before_the_echo(cx: &mut TestAppContext) {
        use crate::agent::ToggleOptions;
        let changes = Events::default();
        let (control, cx) = cx.add_window_view(|_, cx| {
            AgentCheckbox::new(
                "Digest",
                ToggleOptions {
                    checked: Some(CheckedState::Unchecked),
                    ..Default::default()
                },
                cx,
            )
        });
        let (agent, _sub) = cx.update(|_, cx| {
            let agent = cx.new(|_| Agent::new(10));
            agent.update(cx, |agent, cx| {
                agent.track(&control, Access::Interactive, cx)
            });
            let sub = observe(&agent, Observation::Committed, changes.listener(), cx);
            (agent, sub)
        });
        cx.focus(&control);
        cx.simulate_keystrokes("space");
        cx.simulate_event(gpui::KeyUpEvent {
            keystroke: gpui::Keystroke::parse("space").unwrap(),
        });
        control.read_with(cx, |control, _| {
            assert_eq!(control.checked(), CheckedState::Unchecked)
        });
        assert_eq!(changes.0.borrow()[0].value, true);
        assert_eq!(changes.0.borrow()[0].input, Some(ChangeSource::Keyboard));
        agent.read_with(cx, |a, _| assert!(a.history().0.is_empty()));
        control.update(cx, |control, cx| {
            control.set_options(
                ToggleOptions {
                    checked: Some(CheckedState::Checked),
                    ..Default::default()
                },
                cx,
            )
        });
        assert_eq!(changes.0.borrow().len(), 1);
        agent.read_with(cx, |a, _| assert_eq!(a.history().1, 1));
    }

    #[gpui::test]
    fn discrete_changes_on_an_auxiliary_key_are_never_coalesced(cx: &mut TestAppContext) {
        struct Dial;
        impl gpui::EventEmitter<RequestedChange> for Dial {}
        impl crate::agent::Control for Dial {
            fn name(&self) -> (&str, &str) {
                ("dial", "Volume")
            }
            fn inspect(&self) -> crate::agent::State {
                crate::agent::State::default()
            }
            fn apply(&mut self, _: &str, _: &[Value], _: &mut Context<Self>) -> Result<(), String> {
                Err("Read only".into())
            }
            fn observe_requests(
                view: &Entity<Self>,
                mut notify: impl FnMut(RequestedChange, &mut App) + 'static,
                cx: &mut App,
            ) -> Option<Subscription> {
                Some(cx.subscribe(view, move |_, event: &RequestedChange, cx| {
                    notify(event.clone(), cx)
                }))
            }
        }
        let dial = cx.new(|_| Dial);
        let changes = Events::default();
        let (agent, _sub) = cx.update(|cx| {
            let agent = cx.new(|_| Agent::new(10));
            agent.update(cx, |agent, cx| agent.track(&dial, Access::ReadOnly, cx));
            let sub = observe(&agent, Observation::Committed, changes.listener(), cx);
            (agent, sub)
        });
        dial.update(cx, |_, cx| {
            for previous in 0..2 {
                cx.emit(RequestedChange {
                    mode: None,
                    key: "turns",
                    previous: previous.into(),
                    value: (previous + 1).into(),
                    reason: ChangeReason::StepKey,
                    input: ChangeSource::Keyboard,
                    thumb: None,
                });
            }
        });
        let changes = changes.0.borrow();
        assert_eq!(changes.len(), 2);
        for (i, change) in changes.iter().enumerate() {
            assert_eq!(change.key, "turns");
            assert_eq!(change.previous, i);
            assert_eq!(change.value, i + 1);
        }
        agent.read_with(cx, |agent, _| assert!(agent.history().0.is_empty()));
    }

    #[gpui::test]
    fn password_notifications_are_redacted_and_never_enter_history(cx: &mut TestAppContext) {
        let changes = Events::default();
        let (field, cx) = cx
            .add_window_view(|window, cx| crate::text::PasswordEditor::new("Passcode", window, cx));
        let (agent, _sub) = cx.update(|_, cx| {
            let agent = cx.new(|_| Agent::new(10));
            agent.update(cx, |agent, cx| agent.track_password(&field, "Password", cx));
            let sub = observe(&agent, Observation::Committed, changes.listener(), cx);
            (agent, sub)
        });
        field.update(cx, |field, cx| field.set_value("hidden", cx));
        let list = changes.0.borrow();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].value, "[redacted]");
        assert_eq!(list[0].previous, "[redacted]");
        agent.read_with(cx, |agent, cx| {
            assert!(agent.history().0.is_empty());
            assert_eq!(agent.snapshot(cx)[0].state.value, "[redacted]");
        });
    }

    #[gpui::test]
    fn select_reports_open_and_query_without_a_value_or_history_change(cx: &mut TestAppContext) {
        use crate::select::*;
        use gpui::ParentElement as _;
        struct Fruit(SelectController);
        impl gpui::Render for Fruit {
            fn render(
                &mut self,
                _: &mut gpui::Window,
                _: &mut gpui::Context<Self>,
            ) -> impl gpui::IntoElement {
                Select::new()
                    .controller(&self.0)
                    .child(SelectTrigger::new().child("Fruit"))
                    .child(
                        SelectContent::new()
                            .child(SelectInput::new("Filter"))
                            .child(SelectItem::new("Pear").child("Pear")),
                    )
            }
        }
        let changes = Events::default();
        let select = SelectController::new();
        let (_root, cx) = cx.add_window_view(|_, _| Fruit(select.clone()));
        cx.run_until_parked();
        let view =
            cx.update(|window, cx| cx.new(|cx| SelectBinding::new("Fruit", &select, window, cx)));
        let (agent, _sub) = cx.update(|_, cx| {
            let agent = cx.new(|_| Agent::new(10));
            agent.update(cx, |agent, cx| agent.track(&view, Access::Interactive, cx));
            let sub = Agent::subscribe(&agent, Observation::Committed, changes.listener(), cx);
            (agent, sub)
        });
        cx.update(|window, cx| select.set_open(true, Default::default(), window, cx));
        cx.run_until_parked();
        cx.update(|window, cx| select.set_query("Pe", Default::default(), window, cx));
        cx.run_until_parked();
        let changes = changes.0.borrow();
        assert_eq!(
            changes.iter().map(|event| event.key).collect::<Vec<_>>(),
            ["open", "query"]
        );
        assert_eq!(changes[0].previous, false);
        assert_eq!(changes[0].value, true);
        assert_eq!(changes[1].previous, "");
        assert_eq!(changes[1].value, "Pe");
        assert_eq!(agent.read_with(cx, |agent, _| agent.history().1), 0);
    }

    #[gpui::test]
    fn reports_native_and_agent_checkbox_changes(cx: &mut TestAppContext) {
        let changes = Events::default();
        let scoped = Events::default();
        let control = cx.new(checkbox);
        let (agent, id, _observe, _subscribe) = cx.update(|cx| {
            let agent = cx.new(|_| Agent::default());
            let id = agent.update(cx, |agent, cx| {
                agent.track(&control, Access::Interactive, cx)
            });
            let observer = observe(&agent, Observation::Committed, changes.listener(), cx);
            let subscriber =
                Agent::subscribe(&agent, Observation::Committed, scoped.listener(), cx);
            (agent, id, observer, subscriber)
        });

        control.update(cx, |control, cx| assert!(control.toggle(cx)));
        {
            let changes = changes.0.borrow();
            let [change] = changes.as_slice() else {
                panic!("expected one native change, got {changes:?}");
            };
            assert_eq!(change.label, "Send a weekly digest");
            assert_eq!(change.previous, json!(false));
            assert_eq!(change.value, json!(true));
            assert_eq!(change.reason, "imperative");
            assert_eq!(change.key, "checked");
            assert_eq!(change.component, "checkbox");
            assert_eq!(change.source, Source::User);
            assert_eq!(*changes, *scoped.0.borrow());
        }

        cx.update(|cx| assert_eq!(agent.read(cx).snapshot(cx)[0].id, id));
        agent.update(cx, |agent, cx| {
            agent
                .act(
                    &[Step {
                        target: "Send a weekly digest".into(),
                        action: "setChecked".into(),
                        args: vec![json!(false)],
                    }],
                    cx,
                )
                .unwrap();
        });
        let changes = changes.0.borrow();
        assert_eq!(changes.len(), 2);
        assert_eq!(changes[1].id, id);
        assert_eq!(changes[1].source, Source::Agent);
        assert_eq!(changes[1].value, json!(false));
    }

    #[gpui::test]
    fn vetoed_change_is_silent_and_dropping_subscription_stops_delivery(cx: &mut TestAppContext) {
        let changes = Events::default();
        let declined = cx.new(|cx| checkbox(cx).on_checked_change(|_| false));
        let accepted = cx.new(checkbox);
        let (_agent, subscription) = cx.update(|cx| {
            let agent = cx.new(|_| Agent::default());
            agent.update(cx, |agent, cx| {
                agent.track(&declined, Access::Interactive, cx);
                agent.track(&accepted, Access::Interactive, cx);
            });
            let subscription = observe(&agent, Observation::Committed, changes.listener(), cx);
            (agent, subscription)
        });
        declined.update(cx, |control, cx| assert!(!control.toggle(cx)));
        assert!(changes.0.borrow().is_empty());

        accepted.update(cx, |control, cx| assert!(control.toggle(cx)));
        assert_eq!(changes.0.borrow().len(), 1);
        drop(subscription);
        accepted.update(cx, |control, cx| assert!(control.toggle(cx)));
        assert_eq!(changes.0.borrow().len(), 1);
    }

    #[gpui::test]
    fn scoped_subscription_excludes_hidden_controls_and_hears_unrendered_controls(
        cx: &mut TestAppContext,
    ) {
        let changes = Events::default();
        let scoped = Events::default();
        let control = cx.new(checkbox);
        let (agent, id, _observer, _subscriber) = cx.update(|cx| {
            let agent = cx.new(|_| Agent::default());
            let id = agent.update(cx, |agent, cx| {
                agent.track(&control, Access::Interactive, cx)
            });
            let observer = observe(&agent, Observation::Committed, changes.listener(), cx);
            let subscriber =
                Agent::subscribe(&agent, Observation::Committed, scoped.listener(), cx);
            (agent, id, observer, subscriber)
        });

        agent.update(cx, |agent, cx| agent.place(&id, "Options", false, cx));
        control.update(cx, |control, cx| {
            assert!(control.set_checked(CheckedState::Checked, cx));
        });
        assert!(scoped.0.borrow().is_empty());
        assert_eq!(changes.0.borrow().len(), 1);

        agent.update(cx, |agent, cx| agent.place(&id, "Options", true, cx));
        control.update(cx, |control, cx| {
            assert!(control.set_checked(CheckedState::Unchecked, cx));
        });
        assert_eq!(scoped.0.borrow().as_slice(), &changes.0.borrow()[1..]);
        assert_eq!(scoped.0.borrow().len(), 1);
    }

    #[gpui::test]
    fn scoped_subscription_hears_disclosure_as_its_panel_opens_and_closes(cx: &mut TestAppContext) {
        let changes = Events::default();
        let disclosure =
            cx.new(|cx| Collapsible::new("Details", false, |_, _| div(), cx).keep_mounted());
        let panel_control = cx.new(checkbox);
        let (_agent, _subscriber) = cx.update(|cx| {
            let agent = cx.new(|_| Agent::default());
            agent.update(cx, |agent, cx| {
                let parent = agent.track(&disclosure, Access::Interactive, cx);
                let child = agent.track(&panel_control, Access::Interactive, cx);
                agent.place(&parent, "Details", false, cx);
                agent
                    .place_behind(&child, &parent, json!(true), "Details", cx)
                    .unwrap();
            });
            let subscription =
                Agent::subscribe(&agent, Observation::Committed, changes.listener(), cx);
            (agent, subscription)
        });

        disclosure.update(cx, |control, cx| control.set_open(true, cx));
        disclosure.update(cx, |control, cx| control.set_open(false, cx));

        let changes = changes.0.borrow();
        assert_eq!(changes.len(), 2);
        assert!(changes.iter().all(|change| change.label == "Details"));
        assert_eq!(changes[0].value, json!(true));
        assert_eq!(changes[1].value, json!(false));
    }

    #[gpui::test]
    #[cfg(debug_assertions)]
    fn slider_reports_each_live_step_and_one_commit_with_the_programmatic_baseline(
        cx: &mut TestAppContext,
    ) {
        use crate::{number::StepRange, slider::SliderBinding};
        use gpui::{Modifiers, MouseButton, point};

        let committed = Events::default();
        let live = Events::default();
        let native_commits = Rc::new(RefCell::new(Vec::new()));
        let heard = native_commits.clone();
        let (slider, cx) = cx.add_window_view(|_, cx| {
            SliderBinding::sample("Volume", StepRange::new(0.0, 100.0, 1.0).unwrap(), 0.0, cx)
        });
        let (_agent, _committed, _live, _native) = cx.update(|_, cx| {
            let agent = cx.new(|_| Agent::default());
            agent.update(cx, |agent, cx| {
                agent.track(&slider, Access::Interactive, cx)
            });
            let steps = observe(&agent, Observation::Live, live.listener(), cx);
            let commits = observe(&agent, Observation::Committed, committed.listener(), cx);
            let native = cx.subscribe(
                &slider,
                move |_, event: &crate::agent::RequestedChange, _| {
                    if event.mode == Some(Observation::Committed) {
                        heard.borrow_mut().push(event.value.as_f64().unwrap());
                    }
                },
            );
            (agent, commits, steps, native)
        });

        slider.update(cx, |slider, cx| slider.set_value(50.0, cx));
        assert_eq!(committed.0.borrow().len(), 1);
        let track = cx.debug_bounds("slider-track").unwrap();
        let at = |fraction| point(track.left() + track.size.width * fraction, track.center().y);
        cx.simulate_mouse_down(at(0.6), MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(at(0.7), MouseButton::Left, Modifiers::default());
        assert_eq!(committed.0.borrow().len(), 1);
        assert!(native_commits.borrow().is_empty());
        cx.simulate_mouse_up(at(0.7), MouseButton::Left, Modifiers::default());

        let transitions = |events: &Events| {
            events
                .0
                .borrow()
                .iter()
                .map(|change| {
                    (
                        change.previous.as_f64().unwrap(),
                        change.value.as_f64().unwrap(),
                    )
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(transitions(&committed), [(0.0, 50.0), (50.0, 70.0)]);
        assert_eq!(
            transitions(&live),
            [(0.0, 50.0), (50.0, 60.0), (60.0, 70.0)]
        );
        assert_eq!(*native_commits.borrow(), [70.0]);
        let commits = committed.0.borrow();
        assert_eq!(commits[1].reason, "drag");
        assert_eq!(commits[1].input, Some(ChangeSource::Mouse));
        assert_eq!(commits[1].thumb, Some(0));
    }
}
