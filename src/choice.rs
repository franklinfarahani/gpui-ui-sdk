use crate::kernel::{Cause, ChangeDetails, ChangeReason, ChangeSource, EventDetails, dispatch};
use crate::navigation::{Item, NavigationKey, Orientation, RovingNavigation};
use crate::theme::Palette;
use gpui::{
    AnyElement, App, Context, EventEmitter, FocusHandle, Focusable, KeyDownEvent, Role,
    SharedString, Window, div, prelude::*, px, rgb,
};

/// The presentation and accessibility semantics for a row of options.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChoiceStyle {
    /// A segmented radio group.
    Segmented,
    /// A vertical group with separate radio indicators.
    Radio,
    /// An automatically activated tab strip.
    Tabs,
}

/// The newly active index in a choice group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChoiceChanged(pub usize);

struct TabPanel {
    focus: FocusHandle,
    keep_mounted: bool,
    kept_by_agent: bool,
    render: Box<dyn Fn() -> AnyElement>,
}

impl std::fmt::Debug for TabPanel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TabPanel")
            .field("focus", &self.focus)
            .field("keep_mounted", &self.keep_mounted)
            .field("kept_by_agent", &self.kept_by_agent)
            .finish_non_exhaustive()
    }
}

type ChangeHandler = dyn Fn(Option<usize>, &mut ChangeDetails<ChangeReason>);

/// A row of tabs or mutually exclusive options with wrapping arrow navigation.
pub struct ChoiceGroup {
    label: SharedString,
    items: Vec<Item>,
    item_focus: Vec<FocusHandle>,
    panels: Vec<Option<TabPanel>>,
    owner_disabled: bool,
    field_disabled: bool,
    controlled: bool,
    on_value_change: Option<Box<ChangeHandler>>,
    agent_on: Option<usize>,
    selected: Option<usize>,
    initial: Option<usize>,
    style: ChoiceStyle,
    focus: FocusHandle,
    current: Option<usize>,
    navigation: RovingNavigation,
    manual: bool,
    blur: Option<gpui::Subscription>,
}

impl std::fmt::Debug for ChoiceGroup {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ChoiceGroup")
            .field("label", &self.label)
            .field("items", &self.items)
            .field("item_focus", &self.item_focus)
            .field("panels", &self.panels)
            .field("owner_disabled", &self.owner_disabled)
            .field("field_disabled", &self.field_disabled)
            .field("controlled", &self.controlled)
            .field("agent_on", &self.agent_on)
            .field("selected", &self.selected)
            .field("initial", &self.initial)
            .field("style", &self.style)
            .field("focus", &self.focus)
            .field("current", &self.current)
            .field("navigation", &self.navigation)
            .field("manual", &self.manual)
            .field("blur", &self.blur)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<ChoiceChanged> for ChoiceGroup {}

impl Focusable for ChoiceGroup {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.tab_stop().map_or_else(
            || self.focus.clone(),
            |index| self.item_focus[index].clone(),
        )
    }
}

impl ChoiceGroup {
    /// Selects the initial item, falling back to the first enabled option.
    pub fn new(
        label: impl Into<SharedString>,
        items: Vec<Item>,
        style: ChoiceStyle,
        initial: usize,
        cx: &mut Context<Self>,
    ) -> Self {
        let selected =
            RovingNavigation::tab_stop(&items, None, Some(initial)).filter(|&i| !items[i].disabled);
        Self {
            item_focus: items.iter().map(|_| cx.focus_handle()).collect(),
            panels: items.iter().map(|_| None).collect(),
            owner_disabled: false,
            field_disabled: false,
            controlled: false,
            on_value_change: None,
            agent_on: None,
            label: label.into(),
            selected,
            initial: selected,
            current: selected
                .or_else(|| (style == ChoiceStyle::Tabs && !items.is_empty()).then_some(0)),
            items,
            manual: false,
            blur: None,
            navigation: RovingNavigation {
                orientation: if style == ChoiceStyle::Radio {
                    Orientation::Both
                } else {
                    Orientation::Horizontal
                },
                wrap: true,
                rtl: false,
            },
            style,
            focus: cx.focus_handle(),
        }
    }

    /// Configure wrapping, arrow direction and orientation.
    #[must_use]
    pub fn navigation(mut self, navigation: RovingNavigation) -> Self {
        self.navigation = navigation;
        self
    }

    /// Move focus independently of activation until Space or Enter.
    #[must_use]
    pub fn manual(mut self, manual: bool) -> Self {
        self.manual = manual;
        self
    }

    /// Changes the direction and orientation of a mounted group.
    pub fn set_navigation(&mut self, navigation: RovingNavigation, cx: &mut Context<Self>) {
        self.navigation = navigation;
        cx.notify();
    }

    /// Disables or enables user interaction while retaining the selection.
    pub fn set_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        let was_disabled = self.is_disabled();
        self.owner_disabled = disabled;
        self.sync_disabled(was_disabled, cx);
    }

    fn is_disabled(&self) -> bool {
        self.owner_disabled || self.field_disabled
    }

    fn sync_disabled(&mut self, was_disabled: bool, cx: &mut Context<Self>) {
        let disabled = self.is_disabled();
        if was_disabled == disabled {
            return;
        }
        if disabled {
            self.current = None;
        } else {
            self.current = self.tab_stop();
        }
        cx.notify();
    }

    /// Requests changes without committing them until the owner calls `set_value`.
    #[must_use]
    pub fn controlled(mut self, controlled: bool) -> Self {
        self.controlled = controlled;
        self
    }

    /// Installs a synchronous, cancelable callback for proposed selections.
    #[must_use]
    pub fn on_value_change(
        mut self,
        callback: impl Fn(Option<usize>, &mut ChangeDetails<ChangeReason>) + 'static,
    ) -> Self {
        self.on_value_change = Some(Box::new(callback));
        self
    }

    /// Applies an external value without emitting a change request.
    pub fn set_value(&mut self, value: Option<usize>, cx: &mut Context<Self>) {
        let value = value.filter(|&index| index < self.items.len());
        if value != self.selected && (value.is_none() || value != self.agent_on) {
            self.release_selected_panel();
            self.agent_on = None;
        }
        self.selected = value;
        self.current = self.tab_stop();
        cx.notify();
    }

    /// Changes the value restored by a form reset.
    pub fn set_default_value(&mut self, value: Option<usize>) {
        self.initial = value.filter(|&index| index < self.items.len());
    }

    /// Attaches a focusable panel to a tab. Its renderer runs while that tab is selected.
    pub fn set_panel(
        &mut self,
        index: usize,
        render: impl Fn() -> AnyElement + 'static,
        cx: &mut Context<Self>,
    ) {
        if self.style == ChoiceStyle::Tabs
            && let Some(panel) = self.panels.get_mut(index)
        {
            let render = Box::new(render);
            if let Some(panel) = panel {
                panel.render = render;
            } else {
                *panel = Some(TabPanel {
                    focus: cx.focus_handle(),
                    keep_mounted: false,
                    kept_by_agent: false,
                    render,
                });
            }
            cx.notify();
        }
    }

    /// Keeps an attached panel mounted while its tab is inactive.
    pub fn set_panel_keep_mounted(
        &mut self,
        index: usize,
        keep_mounted: bool,
        cx: &mut Context<Self>,
    ) {
        if let Some(Some(panel)) = self.panels.get_mut(index) {
            panel.keep_mounted = keep_mounted;
            cx.notify();
        }
    }

    /// Replaces the items, matching existing choices by label and occurrence order.
    pub fn set_items(&mut self, items: Vec<Item>, window: &mut Window, cx: &mut Context<Self>) {
        let had_items = !self.items.is_empty();
        let had_selection = self.selected.is_some();
        let focused_item = self
            .item_focus
            .iter()
            .position(|focus| focus.is_focused(window));
        let focused_panel = self.panels.iter().position(|panel| {
            panel
                .as_ref()
                .is_some_and(|panel| panel.focus.contains_focused(window, cx))
        });
        let mut old = std::collections::HashMap::<_, std::collections::VecDeque<_>>::new();
        for (index, item) in std::mem::take(&mut self.items).into_iter().enumerate() {
            old.entry(item.label).or_default().push_back(index);
        }
        let matches: Vec<_> = items
            .iter()
            .map(|item| {
                old.get_mut(&item.label)
                    .and_then(|indices| indices.pop_front())
            })
            .collect();
        let remap = |index: Option<usize>| {
            index.and_then(|index| matches.iter().position(|&old| old == Some(index)))
        };
        self.initial = remap(self.initial);
        self.selected = remap(self.selected);
        self.current = remap(focused_item.or(self.current));
        let retained_panel_focus =
            remap(focused_panel).is_some_and(|index| Some(index) == self.selected);
        self.agent_on = remap(self.agent_on);
        self.item_focus = matches
            .iter()
            .map(|index| {
                index.map_or_else(|| cx.focus_handle(), |index| self.item_focus[index].clone())
            })
            .collect();
        self.panels = matches
            .iter()
            .map(|index| index.and_then(|i| self.panels[i].take()))
            .collect();
        self.items = items;

        if self.style == ChoiceStyle::Tabs && !self.controlled && self.selected.is_none() {
            let fallback = self.items.iter().position(|item| !item.disabled);
            if !had_items || !had_selection {
                self.selected = fallback;
            } else if self.propose(fallback, ChangeReason::ItemRemoved, None) {
                self.selected = fallback;
                if let Some(index) = fallback {
                    cx.emit(ChoiceChanged(index));
                }
            }
        }
        self.current = self
            .current
            .filter(|&index| {
                !self.is_disabled()
                    && (self.style == ChoiceStyle::Tabs || !self.items[index].disabled)
            })
            .or_else(|| self.tab_stop());
        if focused_item.is_some() || (focused_panel.is_some() && !retained_panel_focus) {
            if let Some(index) = self.current {
                self.item_focus[index].focus(window, cx);
            } else {
                window.blur(cx);
            }
        }
        cx.notify();
    }

    fn tab_stop(&self) -> Option<usize> {
        if self.is_disabled() {
            return None;
        }
        RovingNavigation::tab_stop_where(&self.items, None, self.selected, |item| {
            self.style == ChoiceStyle::Tabs || !item.disabled
        })
    }

    /// Index targeted by keyboard navigation, including an uncommitted tab.
    #[must_use]
    pub fn focused_index(&self) -> Option<usize> {
        self.current
    }

    /// The active index, or none if there are no enabled options.
    #[must_use]
    pub fn selected(&self) -> Option<usize> {
        self.selected
    }

    /// Activates an enabled item and emits an event when it changes.
    pub fn select(&mut self, index: usize, cx: &mut Context<Self>) {
        self.select_with_reason(index, ChangeReason::Imperative, None, cx);
    }

    fn propose(
        &self,
        value: Option<usize>,
        reason: ChangeReason,
        source: Option<ChangeSource>,
    ) -> bool {
        let interaction = EventDetails {
            reason,
            source: reason.source(source, Cause::current()),
            event: None,
        };
        !self.on_value_change.as_ref().is_some_and(|callback| {
            dispatch(&value, interaction, |value, details| {
                callback(*value, details)
            })
        })
    }

    fn release_selected_panel(&mut self) {
        if let Some(panel) = self.selected.and_then(|index| self.panels[index].as_mut()) {
            panel.kept_by_agent = false;
        }
    }

    fn select_with_reason(
        &mut self,
        index: usize,
        reason: ChangeReason,
        source: Option<ChangeSource>,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.is_disabled() || self.items.get(index).is_none_or(|item| item.disabled) {
            return false;
        }
        self.current = Some(index);
        let value = Some(index);
        let agent =
            self.style == ChoiceStyle::Tabs && Cause::current().source == Some(ChangeSource::Agent);
        if self.selected == value {
            self.agent_on = agent.then_some(index);
            cx.notify();
            return true;
        }
        if !self.propose(value, reason, source) {
            cx.notify();
            return false;
        }

        if agent {
            if self.selected != self.agent_on
                && let Some(panel) = self.selected.and_then(|index| self.panels[index].as_mut())
            {
                panel.kept_by_agent = true;
            }
            self.agent_on = value;
        } else {
            self.release_selected_panel();
            self.agent_on = None;
        }
        if !self.controlled {
            self.selected = value;
        }
        cx.emit(ChoiceChanged(index));
        cx.notify();
        true
    }

    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(current) = self
            .item_focus
            .iter()
            .position(|focus| focus.is_focused(window))
        else {
            return;
        };
        if self.is_disabled() || event.keystroke.modifiers.modified() || window.default_prevented()
        {
            return;
        }
        let key = match event.keystroke.key.as_str() {
            "home" => NavigationKey::Home,
            "end" => NavigationKey::End,
            "up" => NavigationKey::Up,
            "down" => NavigationKey::Down,
            "left" => NavigationKey::Left,
            "right" => NavigationKey::Right,
            key if key == "space"
                || (key == "enter" && (self.style == ChoiceStyle::Tabs || self.manual)) =>
            {
                self.select_with_reason(
                    current,
                    ChangeReason::ItemPress,
                    Some(ChangeSource::Keyboard),
                    cx,
                );
                window.prevent_default();
                cx.stop_propagation();
                return;
            }
            _ => return,
        };
        let target = if self.style == ChoiceStyle::Tabs {
            self.navigation.navigate(&self.items, current, key)
        } else if matches!(key, NavigationKey::Home | NavigationKey::End) {
            None
        } else {
            RovingNavigation {
                orientation: Orientation::Both,
                ..self.navigation
            }
            .navigate_focusable(&self.items, current, key, |item| !item.disabled)
        };
        let Some(index) = target else { return };
        if index != current {
            self.current = Some(index);
            self.item_focus[index].focus(window, cx);
            if !self.manual && !self.items[index].disabled {
                self.select_with_reason(
                    index,
                    ChangeReason::ListNavigation,
                    Some(ChangeSource::Keyboard),
                    cx,
                );
            } else {
                cx.notify();
            }
        }
        window.prevent_default();
        cx.stop_propagation();
    }
}

impl Render for ChoiceGroup {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.blur.is_none() {
            self.blur = Some(cx.on_focus_out(&self.focus, window, |this, _, _, cx| {
                this.current = this.tab_stop();
                cx.notify();
            }));
        }
        let tabs = self.style == ChoiceStyle::Tabs;
        let radio = self.style == ChoiceStyle::Radio;
        let palette = (!radio).then(|| Palette::get(cx));
        let vertical = self.navigation.orientation == Orientation::Vertical
            || (radio && self.navigation.orientation == Orientation::Both);
        let stop = self
            .item_focus
            .iter()
            .position(|focus| focus.is_focused(window))
            .or_else(|| self.tab_stop());
        let list = div()
            .id("choices")
            .role(if tabs {
                Role::TabList
            } else {
                Role::RadioGroup
            })
            .aria_label(self.label.clone())
            .when(
                self.style == ChoiceStyle::Segmented || (tabs && vertical),
                |d| {
                    d.aria_orientation(if vertical {
                        gpui::Orientation::Vertical
                    } else {
                        gpui::Orientation::Horizontal
                    })
                },
            )
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key_down))
            .w_full()
            .flex()
            .when(vertical, |d| d.flex_col())
            .when(!vertical && self.navigation.rtl, |d| d.flex_row_reverse())
            .when_some(palette, |d, palette| {
                d.p(px(3.))
                    .gap(px(3.))
                    .bg(rgb(palette.track))
                    .rounded_lg()
                    .border_1()
                    .border_color(gpui::transparent_black())
                    .focus_visible(|s| s.border_color(rgb(palette.accent)))
            })
            .children(self.items.iter().enumerate().map(|(i, item)| {
                let active = self.selected == Some(i);
                let disabled = self.is_disabled() || item.disabled;
                div()
                    .id(&self.item_focus[i])
                    .aria_label(item.label.clone())
                    .when(!self.is_disabled() && (tabs || !item.disabled), |d| {
                        let focus = self.item_focus[i]
                            .clone()
                            .tab_index(0)
                            .tab_stop(stop == Some(i));
                        d.track_focus(&focus).when_some(palette, |d, palette| {
                            d.focus_visible(|s| s.border_1().border_color(rgb(palette.accent)))
                        })
                    })
                    .map(|d| {
                        if tabs {
                            d.role(Role::Tab).aria_selected(active)
                        } else {
                            d.role(Role::RadioButton).aria_toggled(active.into())
                        }
                    })
                    .when_some(palette, |d, palette| {
                        d.when(!vertical, |d| d.flex_1())
                            .flex()
                            .items_center()
                            .justify_center()
                            .h(px(30.))
                            .text_sm()
                            .text_color(rgb(palette.muted))
                            .rounded_md()
                            .when(active, |d| {
                                d.bg(rgb(palette.surface))
                                    .text_color(rgb(palette.accent))
                                    .shadow_sm()
                            })
                            .when(disabled, |d| d.opacity(0.5))
                    })
                    .when(disabled, |d| d.aria_description("Unavailable"))
                    .when(!disabled, |d| {
                        d.cursor_pointer()
                            .on_click(cx.listener(move |this, _, window, cx| {
                                if let Some(focus) = this.item_focus.get(i) {
                                    focus.focus(window, cx);
                                }
                                this.select_with_reason(
                                    i,
                                    ChangeReason::ItemPress,
                                    Some(ChangeSource::Mouse),
                                    cx,
                                );
                            }))
                    })
                    .child(item.label.clone())
            }));
        let panels = self.panels.iter().enumerate().filter_map(|(index, panel)| {
            let panel = panel.as_ref()?;
            let active = self.selected == Some(index);
            if !active && !panel.keep_mounted && !panel.kept_by_agent {
                return None;
            }
            Some(
                div()
                    .id(&panel.focus)
                    .when(active, |d| {
                        d.role(Role::TabPanel)
                            .aria_label(self.items[index].label.clone())
                            .track_focus(&panel.focus.clone().tab_index(0).tab_stop(true))
                    })
                    .when(!active, |d| d.hidden())
                    .child((panel.render)()),
            )
        });
        div()
            .w_full()
            .flex()
            .flex_col()
            .child(list)
            .children(panels)
    }
}

impl crate::agent::Control for ChoiceGroup {
    fn name(&self) -> (&str, &str) {
        (
            match self.style {
                ChoiceStyle::Tabs => "tabs",
                ChoiceStyle::Radio => "radio",
                ChoiceStyle::Segmented => "segmented-control",
            },
            &self.label,
        )
    }
    fn inspect(&self) -> crate::agent::State {
        let mut state = crate::agent::choices(&self.items, self.selected.into());
        state
            .properties
            .insert("disabled".into(), self.is_disabled().into());
        if self.is_disabled() {
            state.actions.clear();
        }
        state
    }
    fn apply(
        &mut self,
        action: &str,
        args: &[serde_json::Value],
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let ("setValue", [item]) = (action, args) else {
            return Err("Expected one choice".into());
        };
        let index = crate::agent::item_index(&self.items, item)?;
        Cause {
            source: Some(ChangeSource::Agent),
            acting_for: Cause::current().acting_for,
        }
        .run(|| self.select_with_reason(index, ChangeReason::Imperative, None, cx))
        .then_some(())
        .ok_or_else(|| "Choice change was refused".into())
    }

    fn restore(&mut self, value: &serde_json::Value, cx: &mut Context<Self>) -> Result<(), String> {
        let index = crate::agent::item_index(&self.items, value)?;
        self.select_with_reason(index, ChangeReason::Restore, None, cx)
            .then_some(())
            .ok_or_else(|| "Choice restoration was refused".into())
    }
}

impl crate::forms::FormControl for ChoiceGroup {
    fn set_field_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        let was_disabled = self.is_disabled();
        self.field_disabled = disabled;
        self.sync_disabled(was_disabled, cx);
    }

    fn on_label_press(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_disabled() {
            self.focus_handle(cx).focus(window, cx);
        }
    }

    fn form_values(&self) -> Vec<crate::forms::FormValue> {
        self.selected
            .filter(|&i| !self.is_disabled() && !self.items[i].disabled)
            .map(|i| crate::forms::FormValue::Text(self.items[i].label.clone().into()))
            .into_iter()
            .collect()
    }
    fn violations(&self) -> Vec<crate::forms::Violation> {
        vec![]
    }
    fn reset(&mut self, cx: &mut Context<Self>) {
        if !self.controlled
            && self.selected != self.initial
            && self.propose(self.initial, ChangeReason::Reset, None)
        {
            self.set_value(self.initial, cx);
            if let Some(index) = self.initial {
                cx.emit(ChoiceChanged(index));
            }
        }
    }
}
#[cfg(all(test, any(not(sdk_focus), sdk_focus = "choice")))]
mod tests {
    use super::*;
    use gpui::{TestAppContext, VisualContext};

    #[gpui::test]
    fn choice_field_disable_preserves_owner_state(cx: &mut TestAppContext) {
        use crate::agent::Control;
        use crate::forms::{Field, FormControl, FormValue};

        let items = || ["Apple", "Banana"].map(Item::new).to_vec();
        let mut mounted_control = None;
        let (field, cx) = cx.add_window_view(|_, cx| {
            let control =
                cx.new(|cx| ChoiceGroup::new("Fruit", items(), ChoiceStyle::Radio, 0, cx));
            mounted_control = Some(control.clone());
            Field::new("fruit", "Fruit", control, cx)
        });
        let control = mounted_control.unwrap();
        cx.focus(&control);
        field.update(cx, |field, cx| field.set_disabled(true, cx));
        cx.simulate_keystrokes("right");
        control.update(cx, |control, cx| {
            assert!(control.form_values().is_empty());
            assert!(control.violations().is_empty());
            assert!(control.inspect().actions.is_empty());
            assert!(control.apply("setValue", &[1.into()], cx).is_err());
            control.set_disabled(true, cx);
        });
        field.update(cx, |field, cx| field.set_disabled(false, cx));
        control.read_with(cx, |control, _| assert!(control.form_values().is_empty()));

        field.update(cx, |field, cx| field.set_disabled(true, cx));
        control.update(cx, |control, cx| {
            control.set_disabled(false, cx);
            assert!(control.form_values().is_empty());
        });
        field.update(cx, |field, cx| field.set_disabled(false, cx));
        control.update(cx, |control, cx| {
            assert_eq!(control.form_values(), vec![FormValue::Text("Apple".into())]);
            assert!(control.apply("setValue", &[1.into()], cx).is_ok());
        });
    }

    #[gpui::test]
    fn tabs_focus_disabled_without_selecting_and_wrap(cx: &mut TestAppContext) {
        let (tabs, cx) = cx.add_window_view(|_, cx| {
            let mut items = ["One", "Two", "Three"].map(Item::new);
            items[1].disabled = true;
            ChoiceGroup::new("Layout", items.into(), ChoiceStyle::Tabs, 0, cx)
        });
        cx.focus(&tabs);
        cx.simulate_keystrokes("right");
        assert_eq!(
            tabs.read_with(cx, |t, _| (t.focused_index(), t.selected())),
            (Some(1), Some(0))
        );
        cx.simulate_keystrokes("space right");
        assert_eq!(tabs.read_with(cx, |t, _| t.selected()), Some(2));
        cx.simulate_keystrokes("right down");
        assert_eq!(tabs.read_with(cx, |t, _| t.selected()), Some(0));
    }

    #[gpui::test]
    fn manual_rtl_tabs_require_activation(cx: &mut TestAppContext) {
        let (tabs, cx) = cx.add_window_view(|_, cx| {
            ChoiceGroup::new(
                "Pages",
                ["A", "B", "C"].map(Item::new).into(),
                ChoiceStyle::Tabs,
                1,
                cx,
            )
            .manual(true)
            .navigation(RovingNavigation {
                orientation: Orientation::Horizontal,
                wrap: false,
                rtl: true,
            })
        });
        cx.focus(&tabs);
        cx.simulate_keystrokes("left left");
        tabs.read_with(cx, |t, _| {
            assert_eq!((t.focused_index(), t.selected()), (Some(2), Some(1)))
        });
        cx.simulate_keystrokes("space");
        assert_eq!(tabs.read_with(cx, |t, _| t.selected()), Some(2));
    }
    #[gpui::test]
    fn controlled_tabs_request_once_and_wait_for_the_owner(cx: &mut TestAppContext) {
        use std::{cell::RefCell, rc::Rc};

        let (tabs, cx) = cx.add_window_view(|_, cx| {
            ChoiceGroup::new(
                "Pages",
                vec![Item::new("A"), Item::new("B")],
                ChoiceStyle::Tabs,
                0,
                cx,
            )
            .controlled(true)
        });
        let requests = Rc::new(RefCell::new(Vec::new()));
        let observed = requests.clone();
        let _subscription = cx.update(|_, cx| {
            cx.subscribe(&tabs, move |tabs, change: &ChoiceChanged, cx| {
                observed
                    .borrow_mut()
                    .push((change.0, tabs.read(cx).selected()));
            })
        });

        cx.focus(&tabs);
        cx.simulate_keystrokes("right");
        assert_eq!(tabs.read_with(cx, |tabs, _| tabs.selected()), Some(0));
        assert_eq!(&*requests.borrow(), &[(1, Some(0))]);
        tabs.update(cx, |tabs, cx| tabs.set_value(Some(1), cx));
        assert_eq!(tabs.read_with(cx, |tabs, _| tabs.selected()), Some(1));
        assert_eq!(&*requests.borrow(), &[(1, Some(0))]);
    }

    #[gpui::test]
    fn tabs_navigation_callback_reports_reason_and_can_veto(cx: &mut TestAppContext) {
        use std::{cell::RefCell, rc::Rc};

        let proposals = Rc::new(RefCell::new(Vec::new()));
        let seen = proposals.clone();
        let (tabs, cx) = cx.add_window_view(|_, cx| {
            ChoiceGroup::new(
                "Pages",
                ["A", "B", "C"].map(Item::new).into(),
                ChoiceStyle::Tabs,
                0,
                cx,
            )
            .on_value_change(move |value, details| {
                seen.borrow_mut().push((
                    value,
                    details.interaction.reason,
                    details.interaction.source,
                ));
                if value == Some(1) {
                    details.cancel();
                }
            })
        });
        cx.focus(&tabs);
        cx.simulate_keystrokes("right");
        assert_eq!(tabs.read_with(cx, |tabs, _| tabs.selected()), Some(0));
        cx.simulate_keystrokes("right");
        assert_eq!(tabs.read_with(cx, |tabs, _| tabs.selected()), Some(2));
        assert_eq!(
            &*proposals.borrow(),
            &[
                (
                    Some(1),
                    ChangeReason::ListNavigation,
                    ChangeSource::Keyboard
                ),
                (
                    Some(2),
                    ChangeReason::ListNavigation,
                    ChangeSource::Keyboard
                ),
            ]
        );
    }

    #[gpui::test]
    fn tabs_controller_rejects_disabled_tabs_before_mount(cx: &mut TestAppContext) {
        let tabs = cx.update(|cx| {
            cx.new(|cx| {
                let mut items = ["A", "B"].map(Item::new);
                items[1].disabled = true;
                ChoiceGroup::new("Pages", items.into(), ChoiceStyle::Tabs, 0, cx)
                    .on_value_change(|_, _| panic!("Disabled tabs cannot propose changes"))
            })
        });
        tabs.update(cx, |tabs, cx| tabs.select(1, cx));
        assert_eq!(tabs.read_with(cx, |tabs, _| tabs.selected()), Some(0));
    }

    #[gpui::test]
    fn restoration_and_removal_preserve_their_change_reasons(cx: &mut TestAppContext) {
        use crate::agent::Control;
        let (tabs, cx) = cx.add_window_view(|_, cx| {
            ChoiceGroup::new(
                "Tabs",
                ["First", "Second"].map(Item::new).into(),
                ChoiceStyle::Tabs,
                0,
                cx,
            )
            .on_value_change(|_, details| {
                if details.interaction.reason == ChangeReason::ItemRemoved
                    || details.interaction.source == ChangeSource::Agent
                {
                    details.cancel();
                }
            })
        });
        tabs.update_in(cx, |tabs, window, cx| {
            assert!(tabs.apply("setValue", &[1.into()], cx).is_err());
            tabs.restore(&1.into(), cx).unwrap();
            assert_eq!(tabs.selected(), Some(1));
            tabs.set_items(vec![Item::new("First")], window, cx);
            assert_eq!(tabs.selected(), None);
        });
    }

    #[gpui::test]
    fn controlled_choice_callbacks_only_run_for_proposed_input(cx: &mut TestAppContext) {
        use std::{cell::RefCell, rc::Rc};

        for style in [ChoiceStyle::Radio, ChoiceStyle::Segmented] {
            let changes = Rc::new(RefCell::new(Vec::new()));
            let observed = changes.clone();
            let (group, cx) = cx.add_window_view(|_, cx| {
                ChoiceGroup::new("Tools", ["A", "B", "C"].map(Item::new).into(), style, 0, cx)
                    .controlled(true)
                    .on_value_change(move |value, details| {
                        observed
                            .borrow_mut()
                            .push((value, details.interaction.reason));
                    })
            });
            cx.focus(&group);
            cx.simulate_keystrokes("right");
            assert_eq!(group.read_with(cx, |group, _| group.selected()), Some(0));
            assert_eq!(
                &*changes.borrow(),
                &[(Some(1), ChangeReason::ListNavigation)]
            );
            group.update(cx, |group, cx| group.set_value(Some(2), cx));
            assert_eq!(group.read_with(cx, |group, _| group.selected()), Some(2));
            assert_eq!(
                &*changes.borrow(),
                &[(Some(1), ChangeReason::ListNavigation)]
            );
            group.update(cx, |group, cx| group.set_value(None, cx));
            assert_eq!(group.read_with(cx, |group, _| group.selected()), None);
        }
    }

    #[gpui::test]
    fn controlled_agent_panels_stay_mounted_until_the_owner_leaves_them(cx: &mut TestAppContext) {
        use crate::agent::Control;
        use std::{cell::RefCell, rc::Rc};

        let rendered = Rc::new(RefCell::new(Vec::new()));
        let (tabs, cx) = cx.add_window_view(|_, cx| {
            let mut tabs = ChoiceGroup::new(
                "Pages",
                ["A", "B", "C"].map(Item::new).into(),
                ChoiceStyle::Tabs,
                0,
                cx,
            )
            .controlled(true)
            .on_value_change(|value, details| {
                if value == Some(2) {
                    details.cancel();
                }
            });
            for (index, label) in ["Panel A", "Panel B", "Panel C"].into_iter().enumerate() {
                let rendered = rendered.clone();
                tabs.set_panel(
                    index,
                    move || {
                        rendered.borrow_mut().push(index);
                        div()
                            .id(label)
                            .role(Role::Label)
                            .aria_label(label)
                            .into_any_element()
                    },
                    cx,
                );
            }
            tabs
        });
        cx.simulate_accessibility_activation();
        assert!(!rendered.borrow().contains(&1));
        tabs.update(cx, |tabs, cx| {
            assert!(
                tabs.apply("setValue", &[serde_json::json!("C")], cx)
                    .is_err()
            );
            assert!(!tabs.panels[0].as_ref().unwrap().kept_by_agent);
        });
        tabs.update(cx, |tabs, cx| {
            tabs.apply("setValue", &[serde_json::json!("B")], cx)
                .unwrap();
            assert_eq!(tabs.selected(), Some(0));
        });
        rendered.borrow_mut().clear();
        tabs.update(cx, |tabs, cx| tabs.set_value(Some(1), cx));
        let tree = cx
            .update(|window, _| window.debug_a11y_tree_json())
            .unwrap();
        assert!(rendered.borrow().contains(&0));
        assert!(rendered.borrow().contains(&1));
        assert!(tree.contains("Panel B"));
        assert!(!tree.contains("Panel A"));

        tabs.update(cx, |tabs, cx| tabs.set_value(Some(0), cx));
        rendered.borrow_mut().clear();
        tabs.update(cx, |tabs, cx| tabs.set_value(Some(1), cx));
        assert!(!rendered.borrow().contains(&0));

        rendered.borrow_mut().clear();
        tabs.update(cx, |tabs, cx| tabs.set_panel_keep_mounted(0, true, cx));
        assert!(rendered.borrow().contains(&0));
    }

    #[gpui::test]
    fn agent_tab_moves_keep_human_panels_until_the_human_leaves(cx: &mut TestAppContext) {
        use crate::agent::Control;
        use std::{cell::Cell, rc::Rc};

        let rendered = Rc::new(Cell::new([false; 3]));
        let (tabs, cx) = cx.add_window_view(|_, cx| {
            let mut tabs = ChoiceGroup::new(
                "Pages",
                ["A", "B", "C"].map(Item::new).into(),
                ChoiceStyle::Tabs,
                0,
                cx,
            );
            for index in 0..3 {
                let rendered = rendered.clone();
                tabs.set_panel(
                    index,
                    move || {
                        let mut panels = rendered.get();
                        panels[index] = true;
                        rendered.set(panels);
                        div().into_any_element()
                    },
                    cx,
                );
            }
            tabs
        });
        for (label, expected) in [
            ("B", [true, true, false]),
            ("A", [true, false, false]),
            ("C", [true, false, true]),
            ("A", [true, false, false]),
            ("B", [true, true, false]),
        ] {
            rendered.set([false; 3]);
            tabs.update(cx, |tabs, cx| {
                tabs.apply("setValue", &[serde_json::json!(label)], cx)
                    .unwrap();
            });
            assert_eq!(rendered.get(), expected);
        }
        tabs.update(cx, |tabs, cx| tabs.select(0, cx));
        rendered.set([false; 3]);
        tabs.update(cx, |tabs, cx| tabs.select(2, cx));
        assert_eq!(rendered.get(), [false, false, true]);

        tabs.update(cx, |tabs, cx| {
            tabs.apply("setValue", &[serde_json::json!("B")], cx)
                .unwrap();
        });
        tabs.update(cx, |tabs, cx| tabs.select(1, cx));
        rendered.set([false; 3]);
        tabs.update(cx, |tabs, cx| {
            tabs.apply("setValue", &[serde_json::json!("A")], cx)
                .unwrap();
        });
        assert_eq!(rendered.get(), [true, true, true]);
    }

    #[gpui::test]
    fn controlled_agent_return_keeps_the_panel_it_leaves(cx: &mut TestAppContext) {
        use crate::agent::Control;
        use std::{cell::Cell, rc::Rc};

        let rendered = Rc::new(Cell::new([false; 3]));
        let (tabs, cx) = cx.add_window_view(|_, cx| {
            let mut tabs = ChoiceGroup::new(
                "Pages",
                ["A", "B", "C"].map(Item::new).into(),
                ChoiceStyle::Tabs,
                0,
                cx,
            )
            .controlled(true);
            for index in 0..3 {
                let rendered = rendered.clone();
                tabs.set_panel(
                    index,
                    move || {
                        let mut panels = rendered.get();
                        panels[index] = true;
                        rendered.set(panels);
                        div().into_any_element()
                    },
                    cx,
                );
            }
            tabs
        });
        tabs.update(cx, |tabs, cx| {
            tabs.apply("setValue", &[serde_json::json!("B")], cx)
                .unwrap();
            tabs.set_value(Some(1), cx);
            tabs.select(2, cx);
            tabs.set_value(Some(2), cx);
        });
        rendered.set([false; 3]);
        tabs.update(cx, |tabs, cx| {
            tabs.apply("setValue", &[serde_json::json!("A")], cx)
                .unwrap();
            tabs.set_value(Some(0), cx);
        });
        assert_eq!(tabs.read_with(cx, |tabs, _| tabs.selected()), Some(0));
        assert_eq!(rendered.get(), [true, false, true]);
    }

    #[gpui::test]
    fn replacing_tabs_preserves_focus_in_retained_panel(cx: &mut TestAppContext) {
        let (tabs, cx) = cx.add_window_view(|_, cx| {
            let mut tabs = ChoiceGroup::new(
                "Tabs",
                ["First", "Second"].map(Item::new).into(),
                ChoiceStyle::Tabs,
                0,
                cx,
            );
            tabs.set_panel(0, || div().into_any_element(), cx);
            tabs
        });
        cx.focus(&tabs);
        cx.update(|window, cx| window.focus_next(cx));
        tabs.update_in(cx, |tabs, window, cx| {
            let panel_focus = tabs.panels[0].as_ref().unwrap().focus.clone();
            assert!(panel_focus.is_focused(window));
            tabs.set_items(["Second", "First"].map(Item::new).into(), window, cx);
            assert!(panel_focus.is_focused(window));
            tabs.set_items(vec![Item::new("Second")], window, cx);
            assert!(tabs.item_focus[0].is_focused(window));
        });
    }

    #[gpui::test]
    fn tabs_default_selects_the_tab_and_its_panel_on_first_render(cx: &mut TestAppContext) {
        let (tabs, cx) = cx.add_window_view(|_, cx| {
            let mut tabs = ChoiceGroup::new(
                "Pages",
                ["A", "B"].map(Item::new).into(),
                ChoiceStyle::Tabs,
                1,
                cx,
            )
            .on_value_change(|_, _| panic!("Rendering the default must not propose a change"));
            tabs.set_panel(0, || div().into_any_element(), cx);
            tabs.set_panel(1, || div().into_any_element(), cx);
            tabs
        });
        cx.simulate_accessibility_activation();
        cx.update(|window, cx| {
            let tree: serde_json::Value =
                serde_json::from_str(&window.debug_a11y_tree_json().unwrap()).unwrap();
            let nodes = tree["nodes"].as_object().unwrap();
            for (label, selected) in [("A", false), ("B", true)] {
                let tab = nodes
                    .values()
                    .map(|node| &node["aria"])
                    .find(|aria| aria["role"] == "Tab" && aria["label"] == label)
                    .unwrap();
                assert_eq!(tab["selected"], selected);
            }
            let panels: Vec<_> = nodes
                .values()
                .map(|node| &node["aria"])
                .filter(|aria| aria["role"] == "TabPanel")
                .collect();
            assert_eq!(panels.len(), 1);
            assert_eq!(panels[0]["label"], "B");

            window.focus_next(cx);
            assert!(tabs.read(cx).item_focus[1].is_focused(window));
            window.focus_next(cx);
            assert!(
                tabs.read(cx).panels[1]
                    .as_ref()
                    .unwrap()
                    .focus
                    .is_focused(window)
            );
        });
    }

    #[gpui::test]
    fn tabs_can_be_selected_imperatively_from_outside_the_view(cx: &mut TestAppContext) {
        let (tabs, cx) = cx.add_window_view(|_, cx| {
            ChoiceGroup::new(
                "Pages",
                ["A", "B", "C"].map(Item::new).into(),
                ChoiceStyle::Tabs,
                0,
                cx,
            )
        });
        cx.simulate_accessibility_activation();
        tabs.update(cx, |tabs, cx| tabs.select(2, cx));
        assert_eq!(tabs.read_with(cx, |tabs, _| tabs.selected()), Some(2));
        cx.update(|window, _| {
            let tree: serde_json::Value =
                serde_json::from_str(&window.debug_a11y_tree_json().unwrap()).unwrap();
            assert!(tree["nodes"].as_object().unwrap().values().any(|node| {
                let aria = &node["aria"];
                aria["role"] == "Tab" && aria["label"] == "C" && aria["selected"] == true
            }));
        });
    }

    #[gpui::test]
    fn segmented_focus_skips_the_disabled_checked_option(cx: &mut TestAppContext) {
        let (group, cx) = cx.add_window_view(|_, cx| {
            let mut items = ["Draw", "Select", "Erase"].map(Item::new);
            items[0].disabled = true;
            let mut group = ChoiceGroup::new("Tools", items.into(), ChoiceStyle::Segmented, 1, cx);
            group.set_value(Some(0), cx);
            group
        });
        cx.focus(&group);
        group.update_in(cx, |group, window, _| {
            assert_eq!(group.selected(), Some(0));
            assert!(group.item_focus[1].is_focused(window));
        });
    }

    #[gpui::test]
    fn vertical_tabs_keep_their_panel_associations_across_reordering(cx: &mut TestAppContext) {
        let (tabs, cx) = cx.add_window_view(|_, cx| {
            let mut tabs = ChoiceGroup::new(
                "Pages",
                vec![Item::new("A"), Item::new("B")],
                ChoiceStyle::Tabs,
                0,
                cx,
            );
            tabs.set_panel(
                0,
                || {
                    div()
                        .id("panel-a-content")
                        .role(Role::Label)
                        .aria_label("Panel A")
                        .child("Panel A")
                        .into_any_element()
                },
                cx,
            );
            tabs.set_panel(
                1,
                || {
                    div()
                        .id("panel-b-content")
                        .role(Role::Label)
                        .aria_label("Panel B")
                        .child("Panel B")
                        .into_any_element()
                },
                cx,
            );
            tabs
        });
        cx.update(|window, cx| {
            tabs.update(cx, |tabs, cx| {
                tabs.set_navigation(
                    RovingNavigation {
                        orientation: Orientation::Vertical,
                        wrap: true,
                        rtl: true,
                    },
                    cx,
                );
                tabs.set_items(vec![Item::new("B"), Item::new("A")], window, cx);
            });
        });
        cx.simulate_accessibility_activation();
        let tree = cx
            .update(|window, _| window.debug_a11y_tree_json())
            .unwrap();
        assert!(tree.contains("Vertical"));
        assert!(tree.contains("Panel A"));
        assert!(!tree.contains("Panel B"));

        cx.focus(&tabs);
        cx.simulate_keystrokes("left");
        assert_eq!(tabs.read_with(cx, |tabs, _| tabs.selected()), Some(1));
        cx.simulate_keystrokes("up");
        assert_eq!(tabs.read_with(cx, |tabs, _| tabs.selected()), Some(0));
        cx.update(|window, cx| {
            let tree = window.debug_a11y_tree_json().unwrap();
            assert!(tree.contains("Panel B"));
            assert!(!tree.contains("Panel A"));
            window.focus_next(cx);
            let panel = tabs.read(cx).panels[0].as_ref().unwrap();
            assert!(panel.focus.is_focused(window));
        });
    }

    #[gpui::test]
    fn radio_controller_cannot_check_disabled_items_and_reset_restores_default(
        cx: &mut TestAppContext,
    ) {
        use crate::forms::FormControl;
        use std::{cell::RefCell, rc::Rc};

        let events = Rc::new(RefCell::new(Vec::new()));
        let observed = events.clone();
        let (radio, _subscription) = cx.update(|cx| {
            let radio = cx.new(|cx| {
                let mut items = ["One", "Two", "Three"].map(Item::new);
                items[1].disabled = true;
                ChoiceGroup::new("Options", items.into(), ChoiceStyle::Radio, 0, cx)
            });
            let subscription = cx.subscribe(&radio, move |_, event: &ChoiceChanged, _| {
                observed.borrow_mut().push(event.0);
            });
            (radio, subscription)
        });
        radio.update(cx, |radio, cx| {
            radio.set_value(None, cx);
            radio.select(1, cx);
        });
        assert_eq!(radio.read_with(cx, |radio, _| radio.selected()), None);
        assert!(events.borrow().is_empty());
        radio.update(cx, |radio, cx| {
            radio.select(2, cx);
            radio.set_disabled(true, cx);
            assert!(radio.form_values().is_empty());
            radio.set_disabled(false, cx);
            assert_eq!(
                radio.form_values(),
                vec![crate::forms::FormValue::Text("Three".into())]
            );
            radio.reset(cx);
        });
        assert_eq!(radio.read_with(cx, |radio, _| radio.selected()), Some(0));
        assert_eq!(&*events.borrow(), &[2, 0]);
    }
    #[gpui::test]
    fn segmented_group_publishes_orientation_and_checks_the_radio_reached(cx: &mut TestAppContext) {
        let (group, cx) = cx.add_window_view(|_, cx| {
            let mut items = ["Brush", "Pencil", "Eraser"].map(Item::new);
            items[1].disabled = true;
            ChoiceGroup::new("Tools", items.into(), ChoiceStyle::Segmented, 0, cx)
        });
        cx.simulate_accessibility_activation();
        cx.focus(&group);
        let tree = cx
            .update(|window, _| window.debug_a11y_tree_json())
            .unwrap();
        assert!(tree.contains("RadioGroup"));
        assert!(tree.contains("Horizontal"));
        group.update(cx, |group, cx| {
            group.set_navigation(
                RovingNavigation {
                    orientation: Orientation::Vertical,
                    wrap: true,
                    rtl: false,
                },
                cx,
            )
        });
        cx.simulate_keystrokes("shift-right");
        assert_eq!(group.read_with(cx, |group, _| group.selected()), Some(0));
        cx.simulate_keystrokes("right");
        assert_eq!(group.read_with(cx, |group, _| group.selected()), Some(2));
        cx.simulate_keystrokes("down");
        assert_eq!(group.read_with(cx, |group, _| group.selected()), Some(0));
        let tree = cx
            .update(|window, _| window.debug_a11y_tree_json())
            .unwrap();
        assert!(tree.contains("Vertical"));
        let tree: serde_json::Value = serde_json::from_str(&tree).unwrap();
        let nodes = tree["nodes"].as_object().unwrap();
        for (label, toggled) in [("Brush", "True"), ("Pencil", "False"), ("Eraser", "False")] {
            let radio = nodes
                .values()
                .map(|node| &node["aria"])
                .find(|aria| aria["role"] == "RadioButton" && aria["label"] == label)
                .unwrap();
            assert_eq!(radio["toggled"], toggled);
        }
    }
}
