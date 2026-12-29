use super::*;
use crate::{
    form::{Form, FormController},
    forms::FormValue,
};
use gpui::{IntoElement, ParentElement as _, Render, TestAppContext};

#[derive(Clone, Copy)]
struct Member {
    id: &'static str,
    value: &'static str,
    disabled: bool,
}

const A: Member = Member {
    id: "first",
    value: "a",
    disabled: false,
};

const B: Member = Member {
    id: "changing",
    value: "b",
    disabled: false,
};

const C: Member = Member { value: "c", ..B };

const REPLACEMENT: Member = Member {
    id: "replacement",
    ..C
};

struct GroupFixture {
    group: CheckboxGroupController,
    child: CheckboxController,
    form: FormController,
    members: &'static [Member],
    submitted: Rc<RefCell<FormData>>,
}

impl Render for GroupFixture {
    fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
        let submitted = self.submitted.clone();
        Form::new()
            .controller(&self.form)
            .on_submit(move |data, _, _| {
                submitted.replace(data.clone());
            })
            .child(
                CheckboxGroup::new()
                    .controller(&self.group)
                    .name("choices")
                    .default_value(["a", "b", "c"])
                    .children(self.members.iter().map(|member| {
                        let checkbox = Checkbox::new()
                            .id(member.id)
                            .value(member.value)
                            .disabled(member.disabled)
                            .child(member.value);
                        if member.id == B.id {
                            checkbox.controller(&self.child)
                        } else {
                            checkbox
                        }
                    })),
            )
    }
}

#[gpui::test]
fn mounted_checkbox_group_refreshes_members_selection_order_and_form_data(cx: &mut TestAppContext) {
    let group = create_checkbox_group_controller();
    let child = create_checkbox_controller();
    let form = FormController::new();
    let submitted = Rc::new(RefCell::new(FormData::default()));
    let (root, cx) = cx.add_window_view(|_, _| GroupFixture {
        group: group.clone(),
        child: child.clone(),
        form: form.clone(),
        members: &[A],
        submitted: submitted.clone(),
    });
    crate::testing::settle(cx);
    let mounted = group.0.instance().unwrap();

    let assert_state = |cx: &mut gpui::VisualTestContext,
                        ids: &[&str],
                        value: &[&'static str],
                        entries: &[&str]| {
        assert_eq!(mounted.child_ids().as_ref(), ids.join(" "));
        assert_eq!(group.get_value(), values(value));
        cx.update(|window, cx| form.submit(window, cx));
        assert_eq!(
            submitted
                .borrow()
                .get_all("choices")
                .into_iter()
                .cloned()
                .collect::<Vec<_>>(),
            entries
                .iter()
                .map(|value| FormValue::Text((*value).into()))
                .collect::<Vec<_>>()
        );
    };
    let render = |cx: &mut gpui::VisualTestContext, members| {
        root.update(cx, |root, cx| {
            root.members = members;
            cx.notify();
        });
        crate::testing::settle(cx);
    };

    assert_state(cx, &["first"], &["a", "b", "c"], &["a"]);

    render(cx, &[B, A]);
    let removed = child.0.instance().unwrap();
    assert_state(cx, &["changing", "first"], &["b", "a", "c"], &["b", "a"]);

    render(cx, &[A, B]);
    assert_state(cx, &["first", "changing"], &["a", "b", "c"], &["a", "b"]);

    render(
        cx,
        &[
            Member {
                disabled: true,
                ..C
            },
            A,
        ],
    );
    assert!(Rc::ptr_eq(&removed, &child.0.instance().unwrap()));
    assert_state(cx, &["changing", "first"], &["c", "a", "b"], &["a"]);

    render(cx, &[C, A]);
    assert_state(cx, &["changing", "first"], &["c", "a", "b"], &["c", "a"]);

    #[cfg(debug_assertions)]
    crate::kernel::dev::events::take("checkbox-group");
    render(cx, &[A, REPLACEMENT]);
    #[cfg(debug_assertions)]
    assert!(
        !crate::kernel::dev::events::take("checkbox-group")
            .iter()
            .any(|event| event["type"] == "warn"
                && event["message"]
                    .as_str()
                    .is_some_and(|message| message.contains("share the value")))
    );
    assert_state(cx, &["first", "replacement"], &["a", "c", "b"], &["a", "c"]);

    render(cx, &[A]);
    assert_state(cx, &["first"], &["a", "c", "b"], &["a"]);
    assert_eq!(removed.id().as_ref(), "changing");
    assert!(removed.is_destroyed() && removed.form().is_none());
}

struct ReparentFixture {
    groups: [CheckboxGroupController; 2],
    child: CheckboxController,
    forms: [FormController; 2],
    submitted: Rc<RefCell<Vec<FormData>>>,
    owner: usize,
}

impl Render for ReparentFixture {
    fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
        gpui::div().children(
            ["left", "right"]
                .into_iter()
                .enumerate()
                .map(|(index, name)| {
                    let submitted = self.submitted.clone();
                    let group = CheckboxGroup::new()
                        .id(name)
                        .name(name)
                        .default_value(["x"])
                        .controller(&self.groups[index]);
                    let group = if self.owner == index {
                        group.child(
                            Checkbox::new()
                                .id("moving")
                                .value("x")
                                .controller(&self.child),
                        )
                    } else {
                        group
                    };
                    Form::new()
                        .id(name)
                        .controller(&self.forms[index])
                        .on_submit(move |data, _, _| submitted.borrow_mut().push(data.clone()))
                        .child(group)
                }),
        )
    }
}

#[gpui::test]
fn reparented_checkbox_leaves_its_previous_group_and_form(cx: &mut TestAppContext) {
    let groups = std::array::from_fn(|_| create_checkbox_group_controller());
    let child = create_checkbox_controller();
    let forms = std::array::from_fn(|_| FormController::new());
    let submitted = Rc::new(RefCell::new(Vec::new()));
    let (root, cx) = cx.add_window_view(|_, _| ReparentFixture {
        groups: groups.clone(),
        child: child.clone(),
        forms: forms.clone(),
        submitted: submitted.clone(),
        owner: 0,
    });
    crate::testing::settle(cx);
    let old = child.0.instance().unwrap();

    for owner in 0..2 {
        root.update(cx, |root, cx| {
            root.owner = owner;
            cx.notify();
        });
        crate::testing::settle(cx);

        let mut expected = vec![FormData::default(); 2];
        expected[owner].append(["left", "right"][owner], "x");
        for (index, group) in groups.iter().enumerate() {
            let ids = group.0.instance().unwrap().child_ids();
            if owner == index {
                assert_eq!(ids.as_ref(), "moving");
            } else {
                assert!(ids.is_empty());
            }
        }
        cx.update(|window, cx| {
            for form in &forms {
                form.submit(window, cx);
            }
        });
        assert_eq!(submitted.take(), expected);
    }
    assert_eq!(old.id().as_ref(), "moving");
}

fn values(items: &[&'static str]) -> Vec<SharedString> {
    items.iter().copied().map(SharedString::from).collect()
}

#[gpui::test]
fn group_projects_one_ordered_patch_and_keeps_controlled_reset_separate(cx: &mut TestAppContext) {
    let group = crate::kernel::define_primitive::<CheckboxGroupApi>().create(
        "g",
        CheckboxGroupOptions {
            value: Some(values(&["b", "a", "a", "ghost"])),
            all_values: Some(values(&["a", "b"])),
            ..Default::default()
        },
    );
    assert_eq!(group.get_value(), values(&["b", "a", "a", "ghost"]));
    let updates = Rc::new(RefCell::new(Vec::new()));
    let _watch = group.api().subscribe({
        let updates = updates.clone();
        move |live, delivered, keys| updates.borrow_mut().push((live, delivered, keys.to_vec()))
    });
    let proposals = Rc::new(RefCell::new(Vec::new()));
    let mut options = CheckboxGroupOptions {
        value: Some(values(&["b", "c", "c", "a"])),
        default_value: Some(values(&["c"])),
        all_values: Some(values(&["a", "b", "c", "b"])),
        disabled: true,
        read_only: true,
        required: true,
        name: Some("checks".into()),
        form: Some("owner".into()),
        on_value_change: Some({
            let proposals = proposals.clone();
            Rc::new(move |value, details, _, _| {
                proposals.borrow_mut().push((value.clone(), details.reason))
            })
        }),
        ..Default::default()
    };
    let preview = group.preview(&options, true).unwrap();
    assert_eq!(preview.value, values(&["a", "c", "c", "b"]));
    group.view(preview.clone(), || {
        assert_eq!(group.api().name().as_deref(), Some("checks"));
        assert!(group.api().disabled() && group.read_only());
        assert_eq!(group.api().form().as_deref(), Some("owner"));
    });
    assert!(updates.borrow().is_empty());
    group.set_options(options.clone());
    group.set_options(options.clone());
    assert_eq!(group.get(), preview);
    assert_eq!(
        updates.take(),
        [(
            false,
            true,
            vec![
                "allValues",
                "disabled",
                "readOnly",
                "required",
                "name",
                "form",
                "initial",
                "value"
            ]
        )]
    );
    options.set_disabled = true;
    group.set_options(options);
    assert_eq!(updates.take(), [(false, false, vec!["formDisabled"])]);
    let (_, cx) = cx.add_window_view(|_, _| super::tests::View);
    cx.update(|w, c| Control::reset(&*group, w, c));
    assert_eq!(
        proposals.take(),
        [(values(&["c"]), CheckboxGroupValueChangeReason::Reset)]
    );
    assert_eq!(
        group.get(),
        CheckboxGroupStore {
            form_disabled: true,
            ..preview
        }
    );
    assert!(updates.borrow().is_empty());
}

#[test]
fn registration_delivers_derived_order_then_members_and_only_the_current_owner_can_leave() {
    use crate::kernel::define_primitive;
    let group = define_primitive::<CheckboxGroupApi>().create(
        "g",
        CheckboxGroupOptions {
            default_value: Some(values(&["b", "a"])),
            ..Default::default()
        },
    );
    let updates = Rc::new(RefCell::new(Vec::new()));
    let _watch = group.api().subscribe({
        let updates = updates.clone();
        let weak = Rc::downgrade(&group);
        move |live, delivered, keys| {
            assert!(!delivered);
            if let Some(group) = weak.upgrade() {
                updates
                    .borrow_mut()
                    .push((live, keys.to_vec(), group.get_value()));
            }
        }
    });
    let make = |id| {
        define_primitive::<CheckboxApi>().create(
            id,
            CheckboxOptions {
                group: Some(group.clone()),
                value: Some("a".into()),
                ..Default::default()
            },
        )
    };
    let first = make("first");
    let old = group.register(&first);
    let sorted = values(&["a", "b"]);
    assert_eq!(
        updates.take(),
        [
            (false, vec!["value"], sorted.clone()),
            (false, vec!["children", "enabled", "ids"], sorted.clone()),
        ]
    );
    let second = make("second");
    let replacement = group.register(&second);
    assert_eq!(updates.take(), [(true, vec!["ids"], sorted.clone())]);
    drop(old);
    assert_eq!(group.child_ids().as_ref(), "second");
    assert!(updates.borrow().is_empty());
    let mut options = (*second.options()).clone();
    options.disabled = true;
    second.set_options(options.clone());
    assert_eq!(updates.take(), [(false, vec!["enabled"], sorted)]);
    options.value = Some("b".into());
    second.set_options(options.clone());
    let reordered = values(&["b", "a"]);
    assert_eq!(
        updates.take(),
        [
            (false, vec!["value"], reordered.clone()),
            (false, vec!["children"], reordered.clone())
        ]
    );
    drop(replacement);
    assert_eq!(
        updates.take(),
        [(false, vec!["children", "ids"], reordered)]
    );
    options.value = Some("another".into());
    second.set_options(options);
    assert!(group.child_ids().is_empty());
    assert!(updates.borrow().is_empty());
}

#[test]
fn group_listener_can_remove_the_next_listener_and_deliver_nested_options() {
    let group =
        crate::kernel::define_primitive::<CheckboxGroupApi>().create("g", Default::default());
    let next = Rc::new(RefCell::new(None));
    let seen = Rc::new(RefCell::new(Vec::new()));
    let _first = group.api().subscribe({
        let weak = Rc::downgrade(&group);
        let seen = seen.clone();
        let next = next.clone();
        move |live, delivered, keys| {
            assert!(!live && delivered);
            let group = weak.upgrade().unwrap();
            seen.borrow_mut().push(keys.to_vec());
            if keys == ["required"] {
                next.take();
                group.set_options(CheckboxGroupOptions {
                    name: Some("inner".into()),
                    ..(*group.options()).clone()
                });
            }
        }
    });
    next.replace(Some(
        group.api().subscribe(|_, _, _| panic!("released listener")),
    ));
    group.set_options(CheckboxGroupOptions {
        required: true,
        ..Default::default()
    });
    assert_eq!(seen.take(), [vec!["required"], vec!["name"]]);
}

#[gpui::test]
fn group_lands_followed_name_before_local_value_and_suppresses_normalized_noops(
    cx: &mut TestAppContext,
) {
    let group = crate::kernel::define_primitive::<CheckboxGroupApi>().create(
        "g",
        CheckboxGroupOptions {
            all_values: Some(values(&["a", "b"])),
            ..Default::default()
        },
    );
    let updates = Rc::new(RefCell::new(Vec::new()));
    let _watch = group.api().subscribe({
        let updates = updates.clone();
        move |_, delivered, keys| updates.borrow_mut().push((delivered, keys.to_vec()))
    });
    group.follow(|| {
        Rc::new(CheckboxGroupOptions {
            name: Some("after".into()),
            all_values: Some(values(&["a", "b"])),
            ..Default::default()
        })
    });
    assert_eq!(group.api().name().as_deref(), Some("after"));
    let (_, cx) = cx.add_window_view(|_, _| super::tests::View);
    cx.update(|w, c| {
        let mut set = |v| group.set_value(values(v), Default::default(), w, c);
        assert!(set(&["a", "b"]));
        assert!(set(&["a", "b"]));
        assert!(!set(&["b", "a"]));
    });
    assert_eq!(
        updates.take(),
        [(true, vec!["name"]), (false, vec!["value"])]
    );
}

#[gpui::test]
fn group_retargets_a_named_form_and_reset_without_overriding_child_names(cx: &mut TestAppContext) {
    struct Fixture {
        forms: [FormController; 2],
        group: CheckboxGroupController,
        submitted: Rc<RefCell<Vec<FormData>>>,
        moved: bool,
    }

    impl Render for Fixture {
        fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
            gpui::div()
                .children(
                    ["owner", "other"]
                        .into_iter()
                        .enumerate()
                        .map(|(index, id)| {
                            let submitted = self.submitted.clone();
                            Form::new().id(id).controller(&self.forms[index]).on_submit(
                                move |data, _, _| submitted.borrow_mut().push(data.clone()),
                            )
                        }),
                )
                .child(
                    CheckboxGroup::new()
                        .controller(&self.group)
                        .form(if self.moved { "other" } else { "owner" })
                        .name(if self.moved { "relocated" } else { "choices" })
                        .required(true)
                        .default_value(
                            if self.moved {
                                &["a"][..]
                            } else {
                                &["b", "a"][..]
                            }
                            .iter()
                            .copied(),
                        )
                        .child(Checkbox::new().parent(true).name("parent"))
                        .child(Checkbox::new().value("a"))
                        .child(Checkbox::new().value("b").name("override").form("other")),
                )
        }
    }

    let forms = std::array::from_fn(|_| FormController::new());
    let group = create_checkbox_group_controller();
    let submitted = Rc::new(RefCell::new(Vec::new()));
    let (root, cx) = cx.add_window_view(|_, _| Fixture {
        forms: forms.clone(),
        group: group.clone(),
        submitted: submitted.clone(),
        moved: false,
    });
    crate::testing::settle(cx);
    let instance = group.0.instance().unwrap();
    let mut owner = FormData::default();
    owner.append("choices", "a");
    let mut other = FormData::default();
    other.append("override", "b");
    cx.update(|w, c| {
        forms[0].submit(w, c);
        forms[1].submit(w, c);
        assert_eq!(submitted.take(), [owner, other]);
        assert!(group.set_value(Vec::<SharedString>::new(), Default::default(), w, c));
        forms[0].submit(w, c);
        assert!(submitted.borrow().is_empty());
        forms[0].reset(w, c);
        assert_eq!(group.get_value(), values(&["a", "b"]));
    });
    let keys = Rc::new(RefCell::new(Vec::new()));
    let _watch = instance.api().subscribe({
        let keys = keys.clone();
        move |_, delivered, changed| keys.borrow_mut().push((delivered, changed.to_vec()))
    });
    root.update(cx, |root, cx| {
        root.moved = true;
        cx.notify();
    });
    crate::testing::settle(cx);
    assert_eq!(keys.take(), [(true, vec!["name", "form", "initial"])]);
    assert_eq!(instance.form_owner().unwrap().id().as_ref(), "other");
    cx.update(|w, c| {
        forms[0].submit(w, c);
        forms[1].submit(w, c);
        let mut relocated = FormData::default();
        relocated.append("relocated", "a");
        relocated.append("override", "b");
        assert_eq!(submitted.take(), [FormData::default(), relocated]);
        assert!(group.set_value(Vec::<SharedString>::new(), Default::default(), w, c));
        forms[0].reset(w, c);
        assert!(group.get_value().is_empty());
        forms[1].reset(w, c);
        assert_eq!(group.get_value(), values(&["a"]));
    });
}
