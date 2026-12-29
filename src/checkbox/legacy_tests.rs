use super::*;
use crate::{
    field::Field,
    form::{Form, FormController},
    foundation::forms::ValidityKey,
    kernel::define_primitive,
};
use gpui::{Context, ParentElement, Render, TestAppContext, div};

struct EmptyView;

impl Render for EmptyView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl gpui::IntoElement {
        div()
    }
}

fn group(options: CheckboxGroupOptions) -> Rc<PrimitiveInstance<CheckboxGroupApi>> {
    define_primitive::<CheckboxGroupApi>().create("group", options)
}

fn child(
    group: &Rc<PrimitiveInstance<CheckboxGroupApi>>,
    value: &'static str,
    mut options: CheckboxOptions,
) -> Rc<PrimitiveInstance<CheckboxApi>> {
    options.group = Some(group.clone());
    options.value = Some(value.into());
    let child = define_primitive::<CheckboxApi>().create(value, options);
    if !child.context.options().parent {
        group.children.bind(&child);
    }
    child
}

fn restore() -> CheckboxChangeOptions {
    CheckboxChangeOptions {
        reason: Some(CheckboxCheckedChangeReason::Restore),
        ..Default::default()
    }
}

#[gpui::test]
fn checkbox_child_restore_and_parent_restore_have_separate_paths(cx: &mut TestAppContext) {
    let calls = Rc::new(RefCell::new(Vec::new()));
    let group = group(CheckboxGroupOptions {
        default_value: Some(vec!["a".into()]),
        read_only: true,
        on_value_change: Some({
            let calls = calls.clone();
            Rc::new(move |value, details, _, _| {
                assert_eq!(details.reason, CheckboxGroupValueChangeReason::Restore);
                calls.borrow_mut().push("group");
                if value.is_empty() {
                    details.cancel();
                }
            })
        }),
        ..Default::default()
    });
    let a = child(&group, "a", CheckboxOptions::default());
    let b = child(
        &group,
        "b",
        CheckboxOptions {
            on_checked_change: Some({
                let calls = calls.clone();
                Rc::new(move |checked, details, _, _| {
                    assert_eq!(*checked, CheckedState::Checked);
                    assert_eq!(details.reason, CheckboxCheckedChangeReason::Restore);
                    calls.borrow_mut().push("child");
                })
            }),
            ..Default::default()
        },
    );
    let parent = child(
        &group,
        "all",
        CheckboxOptions {
            parent: true,
            ..Default::default()
        },
    );
    let changes = Rc::new(Cell::new(0));
    let _subscription = group.subscribe({
        let changes = changes.clone();
        move || changes.set(changes.get() + 1)
    });
    let (_, cx) = cx.add_window_view(|_, _| EmptyView);
    cx.update(|w, c| {
        for state in [CheckedState::Indeterminate, CheckedState::Unchecked] {
            assert!(!parent.write(state, checkbox_interaction(restore()), w, c));
        }
        assert_eq!(parent.get_checked(), CheckedState::Indeterminate);
        assert!(calls.borrow().is_empty());
        assert!(!b.toggle_with(
            toggle_details(CheckboxCheckedChangeReason::Press, None),
            w,
            c
        ));
        assert!(!a.write(
            CheckedState::Indeterminate,
            checkbox_interaction(restore()),
            w,
            c
        ));
        assert_eq!(group.get_value(), [SharedString::from("a")]);
        assert_eq!(changes.get(), 0);
        assert!(!b.set_checked(CheckedState::Checked, restore(), w, c));
        assert!(b.write(CheckedState::Checked, checkbox_interaction(restore()), w, c));
        assert_eq!(parent.get_checked(), CheckedState::Checked);
        assert_eq!(group.submitted(), [SharedString::from("a"), "b".into()]);
    });
    assert_eq!(*calls.borrow(), ["group", "group", "child"]);
    assert_eq!(changes.get(), 1);
}

#[gpui::test]
fn checkbox_controlled_child_restore_waits_for_owner(cx: &mut TestAppContext) {
    let proposals = Rc::new(RefCell::new(Vec::new()));
    let group = group(CheckboxGroupOptions {
        value: Some(vec![]),
        on_value_change: Some({
            let proposals = proposals.clone();
            Rc::new(move |value, details, _, _| {
                proposals.borrow_mut().push((value.clone(), details.reason))
            })
        }),
        ..Default::default()
    });
    let child = child(
        &group,
        "a",
        CheckboxOptions {
            disabled: true,
            on_checked_change: Some(Rc::new(|_, _, _, _| {
                panic!("controlled proposal changed child")
            })),
            ..Default::default()
        },
    );
    let changes = Rc::new(Cell::new(0));
    let _subscription = group.subscribe({
        let changes = changes.clone();
        move || changes.set(changes.get() + 1)
    });
    let (_, cx) = cx.add_window_view(|_, _| EmptyView);
    cx.update(|w, c| {
        assert!(!child.set_checked(CheckedState::Checked, restore(), w, c));
        assert!(child.write(CheckedState::Checked, checkbox_interaction(restore()), w, c));
        assert_eq!(child.get_checked(), CheckedState::Unchecked);
        assert!(group.get_value().is_empty());
        assert_eq!(changes.get(), 0);
        assert_eq!(
            *proposals.borrow(),
            [(
                vec![SharedString::from("a")],
                CheckboxGroupValueChangeReason::Restore
            )]
        );
        let mut options = (*group.context.options()).clone();
        options.value = Some(vec!["a".into()]);
        group.set_options(options);
        assert_eq!(child.get_checked(), CheckedState::Checked);
        assert!(group.submitted().is_empty());
    });
}

#[gpui::test]
fn checkbox_disabled_group_accepts_only_group_restore(cx: &mut TestAppContext) {
    let (_, cx) = cx.add_window_view(|_, _| EmptyView);
    for inherited in [false, true] {
        let group = group(CheckboxGroupOptions {
            disabled: !inherited,
            set_disabled: inherited,
            ..Default::default()
        });
        let child = child(&group, "a", CheckboxOptions::default());
        cx.update(|w, c| {
            assert!(child.is_disabled());
            assert!(!child.toggle(Default::default(), w, c));
            assert!(!group.set_value(vec!["a".into()], Default::default(), w, c));
            assert!(!child.set_checked(CheckedState::Checked, restore(), w, c));
            assert!(!child.write(CheckedState::Checked, checkbox_interaction(restore()), w, c));
            let saved = CheckboxGroupChangeOptions {
                reason: Some(CheckboxGroupValueChangeReason::Restore),
                ..Default::default()
            };
            assert!(!group.set_value(vec!["a".into()], saved.clone(), w, c));
            assert!(group.get_value().is_empty());
            assert!(group.change(vec!["a".into()], group_interaction(saved), w, c));
            assert_eq!(group.get_value(), [SharedString::from("a")]);
            assert!(group.submitted().is_empty());
        });
    }
}

#[gpui::test]
fn checkbox_restore_reason_keeps_public_guards_and_internal_writes_can_restore(
    cx: &mut TestAppContext,
) {
    let (_, cx) = cx.add_window_view(|_, _| EmptyView);
    for guard in ["disabled", "readOnly", "formDisabled"] {
        let mut options = CheckboxOptions {
            disabled: guard == "disabled",
            read_only: guard == "readOnly",
            ..Default::default()
        };
        options.field.disabled = guard == "formDisabled";
        let checkbox = define_primitive::<CheckboxApi>().create("checkbox", options);
        cx.update(|w, c| {
            assert!(
                !checkbox.set_checked(CheckedState::Checked, restore(), w, c),
                "{guard}"
            );
            assert_eq!(checkbox.get_checked(), CheckedState::Unchecked);
            assert!(checkbox.write(CheckedState::Checked, checkbox_interaction(restore()), w, c));
            assert_eq!(checkbox.get_checked(), CheckedState::Checked);
        });
    }
}

#[gpui::test]
fn checkbox_proposal_precedes_child_callback_and_cancellation_stops_both_events(
    cx: &mut TestAppContext,
) {
    let calls = Rc::new(RefCell::new(Vec::new()));
    let group = group(CheckboxGroupOptions {
        on_value_change: Some({
            let calls = calls.clone();
            Rc::new(move |value, details, _, _| {
                assert_eq!(details.reason, CheckboxGroupValueChangeReason::ItemPress);
                calls.borrow_mut().push(("group", value.clone()));
                if value.contains(&"b".into()) {
                    details.cancel();
                }
            })
        }),
        ..Default::default()
    });
    let a = child(
        &group,
        "a",
        CheckboxOptions {
            on_checked_change: Some({
                let calls = calls.clone();
                Rc::new(move |checked, details, _, _| {
                    assert_eq!(*checked, CheckedState::Checked);
                    assert_eq!(details.reason, CheckboxCheckedChangeReason::Press);
                    calls.borrow_mut().push(("child", vec!["a".into()]));
                })
            }),
            ..Default::default()
        },
    );
    let b = child(
        &group,
        "b",
        CheckboxOptions {
            on_checked_change: Some(Rc::new(|_, _, _, _| {
                panic!("canceled group change reached child")
            })),
            ..Default::default()
        },
    );
    let changes = Rc::new(Cell::new(0));
    let _subscription = group.subscribe({
        let changes = changes.clone();
        move || changes.set(changes.get() + 1)
    });
    let (_, cx) = cx.add_window_view(|_, _| EmptyView);
    cx.update(|w, c| {
        assert!(a.toggle_with(
            toggle_details(CheckboxCheckedChangeReason::Press, None),
            w,
            c
        ));
        assert!(!b.toggle_with(
            toggle_details(CheckboxCheckedChangeReason::Press, None),
            w,
            c
        ));
        assert_eq!(a.get_checked(), CheckedState::Checked);
        assert_eq!(b.get_checked(), CheckedState::Unchecked);
    });
    assert_eq!(
        *calls.borrow(),
        [
            ("group", vec![SharedString::from("a")]),
            ("child", vec!["a".into()]),
            ("group", vec!["a".into(), "b".into()]),
        ]
    );
    assert_eq!(changes.get(), 1);
}

#[gpui::test]
fn checkbox_controlled_reset_proposes_default_and_waits_for_owner(cx: &mut TestAppContext) {
    let proposals = Rc::new(RefCell::new(Vec::new()));
    let group = group(CheckboxGroupOptions {
        value: Some(vec!["a".into()]),
        on_value_change: Some({
            let proposals = proposals.clone();
            Rc::new(move |value, details, _, _| {
                proposals.borrow_mut().push((value.clone(), details.reason))
            })
        }),
        ..Default::default()
    });
    let _a = child(&group, "a", CheckboxOptions::default());
    let _b = child(&group, "b", CheckboxOptions::default());
    let (_, cx) = cx.add_window_view(|_, _| EmptyView);
    cx.update(|w, c| {
        Control::reset(&*group, w, c);
        assert!(proposals.borrow().is_empty());
        let mut options = (*group.context.options()).clone();
        options.default_value = Some(vec!["b".into()]);
        group.set_options(options.clone());
        Control::reset(&*group, w, c);
        assert_eq!(group.get_value(), [SharedString::from("a")]);
        assert_eq!(
            *proposals.borrow(),
            [(
                vec![SharedString::from("b")],
                CheckboxGroupValueChangeReason::Reset
            )]
        );
        options.value = options.default_value.clone();
        group.set_options(options.clone());
        assert_eq!(group.submitted(), [SharedString::from("b")]);
        assert_eq!(proposals.borrow().len(), 1);

        options.default_value = Some(Vec::new());
        group.set_options(options.clone());
        Control::reset(&*group, w, c);
        assert_eq!(group.get_value(), [SharedString::from("b")]);
        assert_eq!(
            proposals.borrow().last(),
            Some(&(Vec::new(), CheckboxGroupValueChangeReason::Reset))
        );
        assert_eq!(proposals.borrow().len(), 2);
        options.value = Some(Vec::new());
        group.set_options(options);
        assert!(group.submitted().is_empty());
        assert_eq!(proposals.borrow().len(), 2);
    });
}

#[gpui::test]
fn checkbox_parent_preserves_locked_values_outside_its_scope(cx: &mut TestAppContext) {
    let group = group(CheckboxGroupOptions {
        default_value: Some(vec!["ghost".into(), "locked".into()]),
        all_values: Some(vec!["b".into(), "c".into()]),
        ..Default::default()
    });
    let _b = child(&group, "b", CheckboxOptions::default());
    let _c = child(&group, "c", CheckboxOptions::default());
    let _locked = child(
        &group,
        "locked",
        CheckboxOptions {
            disabled: true,
            ..Default::default()
        },
    );
    let parent = child(
        &group,
        "all",
        CheckboxOptions {
            parent: true,
            ..Default::default()
        },
    );
    let (_, cx) = cx.add_window_view(|_, _| EmptyView);
    cx.update(|w, c| {
        assert_eq!(
            group.get_value(),
            [SharedString::from("ghost"), "locked".into()]
        );
        assert_eq!(parent.get_checked(), CheckedState::Unchecked);
        assert!(parent.toggle_with(
            toggle_details(CheckboxCheckedChangeReason::Press, None),
            w,
            c
        ));
        assert_eq!(
            group.get_value(),
            [SharedString::from("b"), "c".into(), "locked".into()]
        );
        assert_eq!(parent.get_checked(), CheckedState::Checked);
        assert!(parent.toggle_with(
            toggle_details(CheckboxCheckedChangeReason::Press, None),
            w,
            c
        ));
        assert_eq!(group.get_value(), [SharedString::from("locked")]);
        assert_eq!(parent.get_checked(), CheckedState::Unchecked);
    });
}

#[test]
fn checkbox_required_uses_checked_enabled_options_after_updates() {
    let group = group(CheckboxGroupOptions {
        default_value: Some(vec!["cheese".into(), "olives".into(), "ghost".into()]),
        required: true,
        ..Default::default()
    });
    let child = child(&group, "cheese", CheckboxOptions::default());
    assert!(group.validity().is_valid());
    let mut options = (*child.context.options()).clone();
    options.disabled = true;
    child.set_options(options.clone());
    assert!(group.validity().has(ValidityKey::ValueMissing));
    assert!(group.submitted().is_empty());
    options.disabled = false;
    options.value = Some("olives".into());
    child.set_options(options);
    assert!(group.validity().is_valid());
    assert_eq!(group.submitted(), [SharedString::from("olives")]);
}

#[gpui::test]
fn checkbox_parent_and_form_ignore_disabled_options(cx: &mut TestAppContext) {
    let group = group(CheckboxGroupOptions {
        default_value: Some(vec!["b".into(), "a".into()]),
        ..Default::default()
    });
    let _a = child(&group, "a", CheckboxOptions::default());
    let _b = child(
        &group,
        "b",
        CheckboxOptions {
            disabled: true,
            ..Default::default()
        },
    );
    let _c = child(&group, "c", CheckboxOptions::default());
    let parent = child(
        &group,
        "all",
        CheckboxOptions {
            parent: true,
            ..Default::default()
        },
    );
    let (_, cx) = cx.add_window_view(|_, _| EmptyView);
    cx.update(|w, c| {
        assert_eq!(parent.get_checked(), CheckedState::Indeterminate);
        assert_eq!(group.submitted(), [SharedString::from("a")]);
        assert!(parent.toggle_with(
            toggle_details(CheckboxCheckedChangeReason::Press, None),
            w,
            c
        ));
        assert_eq!(parent.get_checked(), CheckedState::Checked);
        assert_eq!(
            group.get_value(),
            [SharedString::from("a"), "b".into(), "c".into()]
        );
        assert!(parent.toggle_with(
            toggle_details(CheckboxCheckedChangeReason::Press, None),
            w,
            c
        ));
        assert_eq!(group.get_value(), [SharedString::from("b")]);
        assert_eq!(parent.get_checked(), CheckedState::Indeterminate);
    });
}

#[gpui::test]
fn form_reveals_errors_and_restores_default_values(cx: &mut TestAppContext) {
    #[derive(Default)]
    struct FormView {
        form: FormController,
        group: CheckboxGroupController,
        invalid: Rc<Cell<bool>>,
        submissions: Rc<RefCell<Vec<Vec<String>>>>,
    }

    impl Render for FormView {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl gpui::IntoElement {
            let invalid = self.invalid.clone();
            let submissions = self.submissions.clone();
            Form::new()
                .controller(&self.form)
                .on_submit(move |data, _, _| {
                    submissions.borrow_mut().push(
                        data.iter()
                            .map(|(name, value)| format!("{name}={value}"))
                            .collect(),
                    );
                })
                .child(
                    Field::new()
                        .name("options")
                        .with_state(move |part, state| {
                            invalid.set(state.invalid);
                            part
                        })
                        .child(
                            CheckboxGroup::new()
                                .controller(&self.group)
                                .required(true)
                                .child(Checkbox::new().value("blocked").disabled(true))
                                .child(Checkbox::new().value("a")),
                        ),
                )
        }
    }

    let (view, visual) = cx.add_window_view(|_, _| FormView::default());
    visual.run_until_parked();
    let (form, group, invalid, submissions) = view.read_with(visual, |view, _| {
        (
            view.form.clone(),
            view.group.clone(),
            view.invalid.clone(),
            view.submissions.clone(),
        )
    });
    assert!(!invalid.get());
    visual.update(|w, c| form.submit(w, c));
    visual.run_until_parked();
    assert!(invalid.get());
    assert!(submissions.borrow().is_empty());
    visual.simulate_keystrokes("space");
    visual.simulate_event(gpui::KeyUpEvent {
        keystroke: gpui::Keystroke::parse("space").unwrap(),
    });
    visual.run_until_parked();
    assert!(!invalid.get());
    visual.update(|w, c| form.submit(w, c));
    assert_eq!(*submissions.borrow(), [vec!["options=a".to_owned()]]);
    visual.update(|w, c| {
        assert!(group.set_value(Vec::<SharedString>::new(), Default::default(), w, c))
    });
    visual.run_until_parked();
    assert!(invalid.get());
    visual.update(|w, c| form.reset(w, c));
    visual.run_until_parked();
    assert!(group.get_value().is_empty());
    assert!(!invalid.get());
}

#[gpui::test]
fn field_label_follows_rebound_group_and_disabled_field_blocks_submission(cx: &mut TestAppContext) {
    struct ReboundField {
        form: FormController,
        members: [CheckboxController; 2],
        groups: [CheckboxGroupController; 2],
        submissions: Rc<RefCell<Vec<Option<SharedString>>>>,
        second: bool,
        disabled: bool,
    }

    impl Render for ReboundField {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl gpui::IntoElement {
            let index = usize::from(self.second);
            let name = ["old", "new"][index];
            let submissions = self.submissions.clone();
            Form::new()
                .controller(&self.form)
                .on_submit(move |data, _, _| {
                    submissions.borrow_mut().push(
                        data.get(name)
                            .and_then(crate::forms::FormValue::as_text)
                            .cloned(),
                    );
                })
                .child(
                    Field::new()
                        .name(name)
                        .disabled(self.disabled)
                        .child(crate::field::FieldLabel::new().child("Options"))
                        .child(
                            CheckboxGroup::new()
                                .id(name)
                                .controller(&self.groups[index])
                                .required(true)
                                .child(Checkbox::new().value("a").controller(&self.members[index])),
                        ),
                )
        }
    }

    let (view, visual) = cx.add_window_view(|_, _| ReboundField {
        form: FormController::new(),
        members: std::array::from_fn(|_| create_checkbox_controller()),
        groups: std::array::from_fn(|_| create_checkbox_group_controller()),
        submissions: Default::default(),
        second: false,
        disabled: false,
    });
    let (form, members, groups, submissions) = view.read_with(visual, |view, _| {
        (
            view.form.clone(),
            view.members.clone(),
            view.groups.clone(),
            view.submissions.clone(),
        )
    });
    let label = gpui::point(gpui::px(5.), gpui::px(5.));
    visual.run_until_parked();
    visual.simulate_click(label, gpui::Modifiers::default());
    visual.update(|w, c| assert!(members[0].0.instance().unwrap().is_focused(w, c)));
    assert!(groups[0].get_value().is_empty());

    view.update(visual, |view, cx| {
        view.second = true;
        cx.notify();
    });
    visual.run_until_parked();
    visual.simulate_click(label, gpui::Modifiers::default());
    visual.update(|w, c| {
        assert!(members[1].0.instance().unwrap().is_focused(w, c));
        assert!(groups[1].get_value().is_empty());
        form.submit(w, c);
        assert!(submissions.borrow().is_empty());
    });

    for disabled in [true, false] {
        view.update(visual, |view, cx| {
            view.disabled = disabled;
            cx.notify();
        });
        visual.run_until_parked();
        visual.update(|w, c| {
            assert_eq!(members[1].toggle(Default::default(), w, c), !disabled);
            form.submit(w, c);
        });
    }
    assert_eq!(*submissions.borrow(), [None, Some("a".into())]);
}
