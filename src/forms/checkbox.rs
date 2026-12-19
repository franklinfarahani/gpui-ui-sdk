use super::{FormControl, FormValue, Violation};
use gpui::{
    App, Context, EventEmitter, FocusHandle, Focusable, Role, SharedString, Toggled, Window, div,
    prelude::*, px, rgb,
};

/// One checkbox in a group.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckboxOption {
    /// The submitted value, unique within the group.
    pub value: SharedString,
    /// Visible and accessible label.
    pub label: SharedString,
    /// Prevents interaction and omits this value from submission.
    pub disabled: bool,
}

impl CheckboxOption {
    /// Creates an enabled checkbox option.
    pub fn new(value: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
            disabled: false,
        }
    }
}

/// Configuration for a checkbox group.
#[derive(Debug, Default)]
pub struct CheckboxGroupOptions {
    /// Values selected at initialization and reset.
    pub default_value: Vec<SharedString>,
    /// Bars the entire group from interaction and submission.
    pub disabled: bool,
    /// Keeps selected entries focusable and submittable while preventing presses from changing them.
    pub read_only: bool,
    /// Requires at least one enabled selection.
    pub required: bool,
    /// Renders a parent checkbox with the given label.
    pub select_all: Option<SharedString>,
}

/// Why the selection changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckboxChangeReason {
    /// A checkbox or its parent was pressed.
    ItemPress,
    /// A caller set the group value.
    Imperative,
    /// The form restored its defaults.
    Reset,
    /// Saved state was restored.
    Restore,
}

/// A committed checkbox selection change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckboxChanged {
    /// The current values in group order.
    pub value: Vec<SharedString>,
    /// The operation that changed them.
    pub reason: CheckboxChangeReason,
}

type CheckedChange = Box<dyn Fn(usize, bool, CheckboxChangeReason)>;
type BeforeChange = Box<dyn Fn(&CheckboxChanged) -> bool>;

/// A group of independently focusable checkboxes with an optional mixed-state parent.
pub struct CheckboxGroup {
    label: SharedString,
    items: Vec<CheckboxOption>,
    options: CheckboxGroupOptions,
    value: Vec<SharedString>,
    controlled: bool,
    field_disabled: bool,
    has_default: bool,
    all_values: Option<Vec<SharedString>>,
    on_checked_change: Option<CheckedChange>,
    focuses: Vec<FocusHandle>,
    parent_focus: FocusHandle,
    group_focus: FocusHandle,
    before_change: Option<BeforeChange>,
}

impl std::fmt::Debug for CheckboxGroup {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CheckboxGroup")
            .field("label", &self.label)
            .field("items", &self.items)
            .field("options", &self.options)
            .field("value", &self.value)
            .field("controlled", &self.controlled)
            .field("field_disabled", &self.field_disabled)
            .field("has_default", &self.has_default)
            .field("all_values", &self.all_values)
            .field("focuses", &self.focuses)
            .field("parent_focus", &self.parent_focus)
            .field("group_focus", &self.group_focus)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<CheckboxChanged> for CheckboxGroup {}

impl CheckboxGroup {
    /// Creates the group with its initial values in option order.
    pub fn new(
        label: impl Into<SharedString>,
        mut items: Vec<CheckboxOption>,
        options: CheckboxGroupOptions,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut seen = std::collections::HashSet::new();
        items.retain(|item| seen.insert(item.value.clone()));
        let focuses = items
            .iter()
            .map(|_| cx.focus_handle().tab_stop(true))
            .collect();
        let value = ordered(items.iter().map(|item| &item.value), &options.default_value);
        let has_default = !options.default_value.is_empty();
        Self {
            label: label.into(),
            items,
            options,
            value,
            controlled: false,
            field_disabled: false,
            has_default,
            all_values: None,
            on_checked_change: None,
            focuses,
            parent_focus: cx.focus_handle().tab_stop(true),
            group_focus: cx.focus_handle(),
            before_change: None,
        }
    }

    /// Installs a callback that approves or cancels proposed changes.
    #[must_use]
    pub fn on_before_change(
        mut self,
        approve: impl Fn(&CheckboxChanged) -> bool + 'static,
    ) -> Self {
        self.before_change = Some(Box::new(approve));
        self
    }

    fn disabled(&self) -> bool {
        self.options.disabled || self.field_disabled
    }

    /// Sets the initial controlled value. User actions request changes via
    /// `on_before_change` until the owner supplies a value via `sync_value`.
    #[must_use]
    pub fn controlled_value(mut self, value: &[SharedString]) -> Self {
        self.controlled = true;
        self.value = self.order(value);
        self
    }

    /// Supplies the current controlled value without calling change listeners.
    pub fn sync_value(&mut self, value: &[SharedString], cx: &mut Context<Self>) {
        self.controlled = true;
        let value = self.order(value);
        if self.value != value {
            self.value = value;
            cx.notify();
        }
    }

    /// Changes the reset target, including an explicitly empty default.
    pub fn set_default_value(&mut self, value: Vec<SharedString>) {
        self.options.default_value = value;
        self.has_default = true;
    }

    /// Sets the values covered by the parent and their selection order.
    #[must_use]
    pub fn all_values(mut self, values: Vec<SharedString>) -> Self {
        let mut seen = std::collections::HashSet::new();
        self.all_values = Some(
            values
                .into_iter()
                .filter(|value| seen.insert(value.clone()))
                .collect(),
        );
        self.value = self.order(if self.controlled {
            &self.value
        } else {
            &self.options.default_value
        });
        self
    }

    /// Updates an option in place, preserving its position and focus handle.
    pub fn update_option(
        &mut self,
        index: usize,
        option: CheckboxOption,
        cx: &mut Context<Self>,
    ) -> bool {
        if index >= self.items.len()
            || self
                .items
                .iter()
                .enumerate()
                .any(|(i, item)| i != index && item.value == option.value)
        {
            return false;
        }
        self.items[index] = option;
        self.value = self.order(&self.value);
        cx.notify();
        true
    }

    /// Reports the effective checked state after the group accepts a child press or restore.
    #[must_use]
    pub fn on_checked_change(
        mut self,
        callback: impl Fn(usize, bool, CheckboxChangeReason) + 'static,
    ) -> Self {
        self.on_checked_change = Some(Box::new(callback));
        self
    }

    /// Returns the checked values.
    #[must_use]
    pub fn value(&self) -> &[SharedString] {
        &self.value
    }

    /// Replaces the selection unless the group is disabled or the proposal is cancelled.
    pub fn set_value(&mut self, value: &[SharedString], cx: &mut Context<Self>) -> bool {
        !self.disabled() && self.commit(value, CheckboxChangeReason::Imperative, cx)
    }

    /// Restores externally saved values, including in a disabled group.
    pub fn restore(&mut self, value: &[SharedString], cx: &mut Context<Self>) -> bool {
        self.commit(value, CheckboxChangeReason::Restore, cx)
    }

    /// Restores an individual checkbox through the group. A mixed saved state
    /// clears the child's selection, since only checked children contribute values.
    pub fn restore_child(&mut self, index: usize, state: Toggled, cx: &mut Context<Self>) -> bool {
        if self.disabled() || index >= self.items.len() {
            return false;
        }
        self.write_child(
            index,
            state == Toggled::True,
            CheckboxChangeReason::Restore,
            cx,
        )
    }

    /// Ignores saved parent state. The parent's state is derived from the group's values.
    pub fn restore_parent(&mut self, _state: Toggled, _cx: &mut Context<Self>) -> bool {
        false
    }

    /// Toggles a single option by its index.
    pub fn toggle(&mut self, index: usize, cx: &mut Context<Self>) -> bool {
        let Some(item) = self.items.get(index) else {
            return false;
        };
        if item.disabled || self.disabled() || self.options.read_only {
            return false;
        }
        self.write_child(
            index,
            !self.value.contains(&item.value),
            CheckboxChangeReason::ItemPress,
            cx,
        )
    }

    fn write_child(
        &mut self,
        index: usize,
        checked: bool,
        reason: CheckboxChangeReason,
        cx: &mut Context<Self>,
    ) -> bool {
        let key = &self.items[index].value;
        let was_checked = self.value.contains(key);
        let mut value = self.value.clone();
        value.retain(|value| value != key);
        if checked {
            value.push(key.clone());
        }
        if !self.commit(&value, reason, cx) {
            return false;
        }
        let checked = self.value.contains(&self.items[index].value);
        if (reason == CheckboxChangeReason::ItemPress || checked != was_checked)
            && let Some(callback) = &self.on_checked_change
        {
            callback(index, checked, reason);
        }
        true
    }

    /// Returns the parent's state over the values it covers.
    #[must_use]
    pub fn parent_state(&self) -> Toggled {
        let all = self.parent_values();
        match all
            .clone()
            .filter(|value| self.value.contains(value))
            .count()
        {
            0 => Toggled::False,
            count if count == all.count() => Toggled::True,
            _ => Toggled::Mixed,
        }
    }

    /// Selects or clears the parent's enabled values, retaining disabled selections.
    pub fn toggle_all(&mut self, cx: &mut Context<Self>) -> bool {
        if self.disabled() || self.options.read_only {
            return false;
        }
        let locked = |value: &SharedString| {
            self.items
                .iter()
                .any(|item| item.disabled && &item.value == value)
        };
        let mut value: Vec<_> = self
            .value
            .iter()
            .filter(|value| locked(value))
            .cloned()
            .collect();
        {
            let enabled = self.parent_values().filter(|value| !locked(value));
            if enabled.clone().any(|value| !self.value.contains(value)) {
                value.extend(enabled.cloned());
            }
        }
        self.commit(&value, CheckboxChangeReason::ItemPress, cx)
    }

    fn parent_values(&self) -> impl Iterator<Item = &SharedString> + Clone {
        self.all_values.iter().flatten().chain(
            self.items
                .iter()
                .filter(|_| self.all_values.is_none())
                .map(|item| &item.value),
        )
    }

    fn order(&self, value: &[SharedString]) -> Vec<SharedString> {
        ordered(self.parent_values(), value)
    }

    fn commit(
        &mut self,
        value: &[SharedString],
        reason: CheckboxChangeReason,
        cx: &mut Context<Self>,
    ) -> bool {
        let value = self.order(value);
        if self.value == value {
            return true;
        }
        let change = CheckboxChanged { value, reason };
        if self
            .before_change
            .as_ref()
            .is_some_and(|approve| !approve(&change))
        {
            return false;
        }
        if !self.controlled {
            self.value.clone_from(&change.value);
            cx.emit(change);
            cx.notify();
        }
        true
    }

    fn checkbox(
        &self,
        index: Option<usize>,
        label: SharedString,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let palette = crate::theme::Palette::get(cx);
        let (focus, state, disabled) = index.map_or_else(
            || {
                (
                    &self.parent_focus,
                    self.parent_state(),
                    self.parent_values().all(|value| {
                        self.items
                            .iter()
                            .any(|item| item.disabled && &item.value == value)
                    }),
                )
            },
            |index| {
                (
                    &self.focuses[index],
                    self.value.contains(&self.items[index].value).into(),
                    self.items[index].disabled,
                )
            },
        );
        let disabled = disabled || self.disabled();
        let toggle = move |this: &mut Self, cx: &mut Context<Self>| {
            if let Some(index) = index {
                this.toggle(index, cx);
            } else {
                this.toggle_all(cx);
            }
        };
        div()
            .id(("checkbox", index.map_or(0, |index| index + 1)))
            .role(Role::CheckBox)
            .aria_label(label.clone())
            .aria_toggled(state)
            .flex()
            .gap(px(6.))
            .items_center()
            .p(px(3.))
            .border_1()
            .border_color(gpui::transparent_black())
            .focus_visible(|style| style.border_color(rgb(palette.accent)))
            .when(disabled, |element| {
                element.opacity(0.5).aria_description("Unavailable")
            })
            .when(self.options.read_only && !disabled, |element| {
                element.aria_description("Read only")
            })
            .when(!disabled, |element| {
                let target = focus.clone();
                element
                    .track_focus(focus)
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, window, cx| {
                        target.focus(window, cx);
                        toggle(this, cx);
                    }))
            })
            .child(match state {
                Toggled::False => "☐",
                Toggled::True => "☑",
                Toggled::Mixed => "⊟",
            })
            .child(label)
    }
}

fn ordered<'a>(
    order: impl Iterator<Item = &'a SharedString>,
    value: &[SharedString],
) -> Vec<SharedString> {
    let ranks: std::collections::HashMap<_, _> = order
        .enumerate()
        .map(|(index, value)| (value, index))
        .collect();
    let mut ordered = value.to_vec();
    ordered.sort_by_key(|value| ranks.get(value).copied().unwrap_or(usize::MAX));
    ordered
}

impl Focusable for CheckboxGroup {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        if !self.disabled()
            && let Some(index) = self.items.iter().position(|item| !item.disabled)
        {
            return self.focuses[index].clone();
        }
        self.group_focus.clone()
    }
}

impl FormControl for CheckboxGroup {
    fn set_field_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        if self.field_disabled != disabled {
            self.field_disabled = disabled;
            cx.notify();
        }
    }

    fn form_values(&self) -> Vec<FormValue> {
        self.items
            .iter()
            .filter(|item| !self.disabled() && !item.disabled && self.value.contains(&item.value))
            .map(|item| FormValue::Text(item.value.clone()))
            .collect()
    }

    fn violations(&self) -> Vec<Violation> {
        if self.options.required && !self.disabled() && self.form_values().is_empty() {
            vec![Violation::new(
                "valueMissing",
                "Select at least one option.",
            )]
        } else {
            Vec::new()
        }
    }

    fn reset(&mut self, cx: &mut Context<Self>) {
        if self.controlled && !self.has_default {
            return;
        }
        self.commit(
            &self.options.default_value.clone(),
            CheckboxChangeReason::Reset,
            cx,
        );
    }
}

impl Render for CheckboxGroup {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("checkbox-group")
            .role(Role::Group)
            .aria_label(self.label.clone())
            .when(!self.disabled(), |element| {
                element.track_focus(&self.group_focus)
            })
            .when(self.options.required, |element| {
                element.aria_description("Required")
            })
            .flex()
            .flex_col()
            .children(
                self.options
                    .select_all
                    .iter()
                    .map(|label| self.checkbox(None, label.clone(), cx)),
            )
            .children(
                self.items
                    .iter()
                    .enumerate()
                    .map(|(index, item)| self.checkbox(Some(index), item.label.clone(), cx)),
            )
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "forms")))]
mod tests {
    use super::*;
    use gpui::{TestAppContext, VisualContext};
    use std::{cell::RefCell, rc::Rc};

    #[gpui::test]
    fn checkbox_child_restore_and_parent_restore_have_separate_paths(cx: &mut TestAppContext) {
        let calls = Rc::new(RefCell::new(Vec::new()));
        let (group, visual) = cx.add_window_view(|_, cx| {
            let proposals = calls.clone();
            let children = calls.clone();
            CheckboxGroup::new(
                "Choices",
                vec![CheckboxOption::new("a", "A"), CheckboxOption::new("b", "B")],
                CheckboxGroupOptions {
                    default_value: vec!["a".into()],
                    select_all: Some("All".into()),
                    read_only: true,
                    ..Default::default()
                },
                cx,
            )
            .on_before_change(move |change| {
                assert_eq!(change.reason, CheckboxChangeReason::Restore);
                proposals.borrow_mut().push(("group", change.value.clone()));
                !change.value.is_empty()
            })
            .on_checked_change(move |index, checked, reason| {
                assert_eq!(
                    (index, checked, reason),
                    (1, true, CheckboxChangeReason::Restore)
                );
                children.borrow_mut().push(("child", vec!["b".into()]));
            })
        });
        let _subscription = visual.update(|_, cx| {
            let calls = calls.clone();
            cx.subscribe(&group, move |group, change: &CheckboxChanged, cx| {
                assert_eq!(change.reason, CheckboxChangeReason::Restore);
                assert_eq!(group.read(cx).value(), change.value);
                calls.borrow_mut().push(("event", change.value.clone()));
            })
        });

        visual.update(|_, cx| {
            group.update(cx, |group, cx| {
                assert!(!group.restore_parent(Toggled::Mixed, cx));
                assert!(!group.restore_parent(Toggled::False, cx));
                assert_eq!(group.value(), ["a"]);
                assert_eq!(group.parent_state(), Toggled::Mixed);
                assert!(calls.borrow().is_empty());
                assert!(!group.toggle(1, cx));
                assert!(!group.restore_child(0, Toggled::Mixed, cx));
                assert_eq!(group.value(), ["a"]);
                assert!(group.restore_child(1, Toggled::True, cx));
                assert_eq!(group.parent_state(), Toggled::True);
                assert_eq!(
                    group.form_values(),
                    [FormValue::Text("a".into()), FormValue::Text("b".into())]
                );
            })
        });
        assert_eq!(
            *calls.borrow(),
            [
                ("group", vec![]),
                ("group", vec!["a".into(), "b".into()]),
                ("child", vec!["b".into()]),
                ("event", vec!["a".into(), "b".into()]),
            ]
        );
    }

    #[gpui::test]
    fn checkbox_controlled_child_restore_waits_for_owner(cx: &mut TestAppContext) {
        let proposals = Rc::new(RefCell::new(Vec::new()));
        let (group, visual) = cx.add_window_view(|_, cx| {
            let proposals = proposals.clone();
            CheckboxGroup::new(
                "Choices",
                vec![CheckboxOption {
                    disabled: true,
                    ..CheckboxOption::new("a", "A")
                }],
                CheckboxGroupOptions::default(),
                cx,
            )
            .controlled_value(&[])
            .on_before_change(move |change| {
                proposals.borrow_mut().push(change.clone());
                true
            })
            .on_checked_change(|_, _, _| panic!("controlled restore changed child state"))
        });
        let _subscription = visual.update(|_, cx| {
            cx.subscribe(&group, |_, _: &CheckboxChanged, _| {
                panic!("controlled restore emitted a commit")
            })
        });

        visual.update(|_, cx| {
            group.update(cx, |group, cx| {
                assert!(group.restore_child(0, Toggled::True, cx));
                assert!(group.value().is_empty());
                assert_eq!(
                    proposals.borrow().as_slice(),
                    &[CheckboxChanged {
                        value: vec!["a".into()],
                        reason: CheckboxChangeReason::Restore,
                    }]
                );
                group.sync_value(&["a".into()], cx);
                assert_eq!(group.value(), ["a"]);
                assert!(group.form_values().is_empty());
            })
        });
    }

    #[gpui::test]
    fn checkbox_disabled_group_accepts_only_group_restore(cx: &mut TestAppContext) {
        let (group, visual) = cx.add_window_view(|_, cx| {
            CheckboxGroup::new(
                "Choices",
                vec![CheckboxOption::new("a", "A")],
                CheckboxGroupOptions {
                    disabled: true,
                    ..Default::default()
                },
                cx,
            )
        });
        visual.update(|_, cx| {
            group.update(cx, |group, cx| {
                assert!(!group.set_value(&["a".into()], cx));
                assert!(!group.restore_child(0, Toggled::True, cx));
                assert!(group.value().is_empty());
                assert!(group.restore(&["a".into()], cx));
                assert_eq!(group.value(), ["a"]);
                assert!(group.form_values().is_empty());
            })
        });
    }

    #[gpui::test]
    fn checkbox_proposal_precedes_child_callback_and_cancellation_stops_both_events(
        cx: &mut TestAppContext,
    ) {
        let calls = Rc::new(RefCell::new(Vec::new()));
        let (group, visual) = cx.add_window_view(|_, cx| {
            let proposals = calls.clone();
            let presses = calls.clone();
            CheckboxGroup::new(
                "Choices",
                vec![CheckboxOption::new("a", "A"), CheckboxOption::new("b", "B")],
                CheckboxGroupOptions::default(),
                cx,
            )
            .on_before_change(move |change| {
                proposals.borrow_mut().push(("group", change.clone()));
                !change.value.contains(&"b".into())
            })
            .on_checked_change(move |index, checked, reason| {
                assert_eq!((index, checked), (0, true));
                presses.borrow_mut().push((
                    "child",
                    CheckboxChanged {
                        value: vec!["a".into()],
                        reason,
                    },
                ));
            })
        });
        let _subscribe = visual.update(|_, cx| {
            let calls = calls.clone();
            cx.subscribe(&group, move |group, change: &CheckboxChanged, cx| {
                assert_eq!(group.read(cx).value(), change.value);
                calls.borrow_mut().push(("event", change.clone()));
            })
        });
        visual.focus(&group);
        visual.simulate_keystrokes("space");
        visual.simulate_event(gpui::KeyUpEvent {
            keystroke: gpui::Keystroke::parse("space").unwrap(),
        });
        visual.update(|_, cx| group.update(cx, |group, cx| assert!(!group.toggle(1, cx))));
        let calls = calls.borrow();
        assert_eq!(
            calls.iter().map(|(who, _)| *who).collect::<Vec<_>>(),
            ["group", "child", "event", "group"]
        );
        assert!(
            calls
                .iter()
                .all(|(_, change)| change.reason == CheckboxChangeReason::ItemPress)
        );
        assert_eq!(calls[0].1.value, ["a"]);
        assert_eq!(calls[3].1.value, ["a", "b"]);
    }

    #[gpui::test]
    fn checkbox_controlled_reset_proposes_default_and_waits_for_owner(cx: &mut TestAppContext) {
        let proposals = Rc::new(RefCell::new(Vec::new()));
        let (group, visual) = cx.add_window_view(|_, cx| {
            let proposals = proposals.clone();
            CheckboxGroup::new(
                "Choices",
                vec![CheckboxOption::new("a", "A"), CheckboxOption::new("b", "B")],
                CheckboxGroupOptions::default(),
                cx,
            )
            .controlled_value(&["a".into()])
            .on_before_change(move |change| {
                proposals.borrow_mut().push(change.clone());
                true
            })
        });
        visual.update(|_, cx| {
            group.update(cx, |group, cx| {
                group.reset(cx);
                assert!(proposals.borrow().is_empty());
                group.set_default_value(vec!["b".into()]);
                group.reset(cx);
                assert_eq!(group.value(), &["a"]);
                assert_eq!(
                    proposals.borrow().as_slice(),
                    &[CheckboxChanged {
                        value: vec!["b".into()],
                        reason: CheckboxChangeReason::Reset,
                    }]
                );
                group.sync_value(&["b".into()], cx);
                assert_eq!(group.form_values(), [FormValue::Text("b".into())]);
                assert_eq!(proposals.borrow().len(), 1);
            })
        });
    }

    #[gpui::test]
    fn checkbox_parent_preserves_locked_values_outside_its_scope(cx: &mut TestAppContext) {
        let (group, visual) = cx.add_window_view(|_, cx| {
            CheckboxGroup::new(
                "Choices",
                vec![
                    CheckboxOption::new("b", "B"),
                    CheckboxOption::new("c", "C"),
                    CheckboxOption {
                        disabled: true,
                        ..CheckboxOption::new("locked", "Locked")
                    },
                ],
                CheckboxGroupOptions {
                    default_value: vec!["ghost".into(), "locked".into()],
                    select_all: Some("All".into()),
                    ..Default::default()
                },
                cx,
            )
            .all_values(vec!["b".into(), "c".into()])
        });
        visual.update(|_, cx| {
            group.update(cx, |group, cx| {
                assert_eq!(group.value(), &["ghost", "locked"]);
                assert_eq!(group.parent_state(), Toggled::False);
                assert!(group.toggle_all(cx));
                assert_eq!(group.value(), &["b", "c", "locked"]);
                assert_eq!(group.parent_state(), Toggled::True);
                assert!(group.toggle_all(cx));
                assert_eq!(group.value(), &["locked"]);
                assert_eq!(group.parent_state(), Toggled::False);
            })
        });
    }

    #[gpui::test]
    fn checkbox_required_uses_checked_enabled_options_after_updates(cx: &mut TestAppContext) {
        let (group, visual) = cx.add_window_view(|_, cx| {
            CheckboxGroup::new(
                "Choices",
                vec![CheckboxOption::new("cheese", "Cheese")],
                CheckboxGroupOptions {
                    default_value: vec!["cheese".into(), "olives".into(), "ghost".into()],
                    required: true,
                    ..Default::default()
                },
                cx,
            )
        });
        visual.update(|_, cx| {
            group.update(cx, |group, cx| {
                let mut option = CheckboxOption::new("cheese", "Cheese");
                assert!(group.violations().is_empty());
                option.disabled = true;
                assert!(group.update_option(0, option, cx));
                assert_eq!(group.violations()[0].code, "valueMissing");
                assert!(group.form_values().is_empty());
                assert!(group.update_option(0, CheckboxOption::new("olives", "Olives"), cx));
                assert!(group.violations().is_empty());
                assert_eq!(group.form_values(), [FormValue::Text("olives".into())]);
            })
        });
    }
}
