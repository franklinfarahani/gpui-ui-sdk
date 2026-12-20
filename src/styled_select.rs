//! The styled Select that came before [`crate::select`]'s parts. Forms, agents,
//! Calendar and Combobox still need it. It goes once they move to the parts.

mod options;
pub(crate) use options::{OptionFocus, OptionMetadata};
pub use options::{PickerFilter, PickerOption, ValuedPickerOption};

use crate::forms::{FormControl, FormValue, Violation};
use crate::kernel::{ChangeDetails, ChangeReason, ChangeSource, EventDetails, dispatch};
use crate::navigation::{GridNavigation, Item, NavigationKey, Selection, SelectionMode};
use crate::overlays::{DialogPanels, PanelOwner};
use crate::text::TextInput;
use crate::text::Typeahead;
use crate::theme::Palette;
use gpui::{
    Anchor, App, Bounds, Context, Entity, EventEmitter, FocusHandle, Focusable, KeyDownEvent,
    MouseButton, Pixels, Role, ScrollHandle, SharedString, Window, anchored, deferred, div, point,
    prelude::*, px, rgb,
};
use std::{cell::Cell, rc::Rc};
use web_time::Instant;

pub(crate) fn below_trigger(trigger: Bounds<Pixels>) -> gpui::Anchored {
    anchored()
        .attach(trigger, Anchor::BottomLeft)
        .offset(point(px(0.), px(5.)))
}

/// Places content below a trigger, flipping or shifting it to stay on screen.
/// Pass window coordinates, for example from `Div::on_children_prepainted`.
pub fn popup(trigger: Bounds<Pixels>, content: impl IntoElement) -> impl IntoElement {
    deferred(anchored_panel(
        trigger,
        PanelOwner::Anchor(trigger),
        content,
    ))
}

fn anchored_panel(
    trigger: Bounds<Pixels>,
    owner: PanelOwner,
    content: impl IntoElement,
) -> impl IntoElement {
    below_trigger(trigger)
        .snap_to_window_with_margin(px(6.))
        .child(
            div()
                .on_children_prepainted(move |children, window, cx| {
                    if let Some(bounds) = children.first() {
                        crate::overlays::register_panel(owner, *bounds, None, window, cx)
                    }
                })
                .child(content),
        )
}

/// A committed change. The index refers to the original item order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SelectionChanged(pub Option<usize>);

/// The complete committed selection after a change in either mode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectValuesChanged(pub Vec<usize>);

/// A contiguous group of options in the original collection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OptionGroup {
    /// Visible group heading.
    pub label: SharedString,
    /// Original item indices belonging to the group.
    pub items: std::ops::Range<usize>,
}

pub(crate) fn list_arrow(key: &str, modifiers: gpui::Modifiers, mac: bool) -> (&str, bool) {
    if mac
        && modifiers.control
        && !modifiers.platform
        && !modifiers.alt
        && !modifiers.shift
        && !modifiers.function
    {
        match key {
            "n" => return ("down", true),
            "p" => return ("up", true),
            _ => {}
        }
    }
    (key, false)
}

#[derive(Debug, Default)]
pub(crate) struct RestoredKeys(Vec<String>);

impl RestoredKeys {
    pub(crate) fn new(keys: &[String], mode: SelectionMode) -> Self {
        let limit = if mode == SelectionMode::Single {
            1
        } else {
            keys.len()
        };
        let mut seen = std::collections::HashSet::new();
        Self(
            keys.iter()
                .take(limit)
                .filter(|key| seen.insert(*key))
                .cloned()
                .collect(),
        )
    }

    pub(crate) fn reconcile(
        &mut self,
        items: &[Item],
        metadata: &OptionMetadata,
        mode: SelectionMode,
    ) -> Selection {
        let indices: std::collections::HashMap<_, _> = items
            .iter()
            .enumerate()
            .rev()
            .filter(|(_, item)| !item.disabled)
            .map(|(index, _)| (metadata.key(items, index), index))
            .collect();
        let mut selection = Selection::new(mode);
        for key in &self.0 {
            if let Some(&index) = indices.get(key.as_str()) {
                selection.toggle(items, index);
            }
        }
        if selection.selected().len() == self.0.len() {
            self.0.clear();
        }
        selection
    }

    pub(crate) fn update(
        &mut self,
        items: &[Item],
        metadata: &OptionMetadata,
        next: &Selection,
        reason: ChangeReason,
    ) {
        if next.mode() != SelectionMode::Multiple
            || !matches!(
                reason,
                ChangeReason::ItemPress | ChangeReason::Shortcut | ChangeReason::ListNavigation
            )
        {
            self.0.clear();
            return;
        }
        if self.0.is_empty() {
            return;
        }
        let available: std::collections::HashSet<_> = items
            .iter()
            .enumerate()
            .filter(|(_, item)| !item.disabled)
            .map(|(index, _)| metadata.key(items, index))
            .collect();
        let selected: std::collections::HashSet<_> = next
            .selected()
            .iter()
            .map(|&i| metadata.key(items, i))
            .collect();
        self.0
            .retain(|key| !available.contains(key.as_str()) || selected.contains(key.as_str()));
        for &i in next.selected() {
            let key = metadata.key(items, i);
            if self.0.iter().any(|saved| saved == key) {
                continue;
            }
            self.0.push(key.to_owned());
        }
    }

    pub(crate) fn is_pending(&self) -> bool {
        !self.0.is_empty()
    }

    pub(crate) fn values(&self) -> Option<Vec<FormValue>> {
        self.is_pending().then(|| {
            self.0
                .iter()
                .cloned()
                .map(|key| FormValue::Text(key.into()))
                .collect()
        })
    }
}

pub(crate) fn list_destination(
    listing: &[usize],
    items: &[Item],
    current: Option<usize>,
    key: NavigationKey,
    skip_disabled: bool,
    wrap_arrows: bool,
) -> Option<usize> {
    use NavigationKey::*;

    let enabled = |index: usize| !skip_disabled || !items[index].disabled;
    let rows = listing.iter().copied().filter(|&index| enabled(index));
    let (forward, distance) = match key {
        Home => return rows.into_iter().next(),
        End => return rows.into_iter().next_back(),
        Up => (false, 1),
        Down => (true, 1),
        PageUp => (false, 10),
        PageDown => (true, 10),
        _ => return None,
    };

    let Some(position) = current.and_then(|index| listing.iter().position(|&i| i == index)) else {
        return if forward {
            rows.into_iter().next()
        } else {
            rows.into_iter().next_back()
        };
    };
    let next = if forward {
        listing[position + 1..]
            .iter()
            .copied()
            .filter(|&i| enabled(i))
            .take(distance)
            .last()
    } else {
        listing[..position]
            .iter()
            .rev()
            .copied()
            .filter(|&i| enabled(i))
            .take(distance)
            .last()
    };
    next.or_else(|| {
        if wrap_arrows && distance == 1 {
            if forward {
                rows.into_iter().next()
            } else {
                rows.into_iter().next_back()
            }
        } else {
            rows.into_iter().next().and(current)
        }
    })
}

pub(crate) fn separator_before(boundaries: &[usize], listing: &[usize], position: usize) -> bool {
    let Some(previous) = position.checked_sub(1).map(|i| listing[i]) else {
        return false;
    };
    let index = boundaries.partition_point(|&boundary| boundary <= previous);
    boundaries
        .get(index)
        .is_some_and(|&boundary| boundary <= listing[position])
}

pub(crate) fn valid_groups(mut groups: Vec<OptionGroup>, len: usize) -> Vec<OptionGroup> {
    groups.sort_by_key(|group| group.items.start);
    let mut end = 0;
    groups.retain(|group| {
        if group.items.start < end || group.items.is_empty() || group.items.end > len {
            return false;
        }
        end = group.items.end;
        true
    });
    groups
}

/// Query changes from the optional search input, including the reset on close.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectQueryChanged(pub String);

/// Requests another page for the current query.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectLoadMore(pub String);

/// Native input accompanying a picker change.
#[derive(Clone, Copy, Debug)]
pub enum PickerInput<'a> {
    /// Pointer or keyboard click.
    Click(&'a gpui::ClickEvent),
    /// Key handled directly by the picker.
    Key(&'a KeyDownEvent),
    /// A pointer press outside the popup.
    OutsidePress(&'a gpui::MouseDownEvent),
}

pub(crate) type PickerChangeHandler<T> =
    Box<dyn Fn(&T, &mut ChangeDetails<ChangeReason, PickerInput<'_>>, &mut App)>;

pub(crate) type PickerInteraction<'a> = EventDetails<ChangeReason, PickerInput<'a>>;

pub(crate) fn interaction(
    reason: ChangeReason,
    source: ChangeSource,
    event: Option<PickerInput<'_>>,
) -> PickerInteraction<'_> {
    EventDetails {
        reason,
        source,
        event,
    }
}

pub(crate) fn click_source(event: &gpui::ClickEvent) -> ChangeSource {
    match event {
        gpui::ClickEvent::Mouse(_) => ChangeSource::Mouse,
        gpui::ClickEvent::Keyboard(_) => ChangeSource::Keyboard,
        gpui::ClickEvent::Touch(_) => ChangeSource::Touch,
    }
}

pub(crate) fn approved<T>(
    callback: Option<&PickerChangeHandler<T>>,
    next: &T,
    interaction: PickerInteraction<'_>,
    cx: &mut App,
) -> bool {
    !callback.is_some_and(|callback| {
        dispatch(next, interaction, |next, details| {
            callback(next, details, cx)
        })
    })
}

/// Select focus behavior after an interactive open.
#[derive(Clone, Copy, Debug, Default)]
pub enum SelectInitialFocus {
    /// Focus search if present, or the highlighted option. Touch focuses the list.
    #[default]
    Default,
    /// Focus the search field for all input sources, including touch.
    Search,
    /// Focus the given enabled option.
    Option(usize),
    /// Focus the popup list.
    Content,
    /// Keep focus on the trigger.
    Trigger,
}

/// A single- or multiple-selection picker with an anchored popup.
/// Moving the highlight leaves the committed selection unchanged. Activate
/// a row to commit it, or press Escape to dismiss the pending highlight.
pub struct Select {
    label: SharedString,
    items: Vec<Item>,
    metadata: OptionMetadata,
    filter: PickerFilter,
    listing: Vec<usize>,
    selection: Selection,
    initial: Vec<(String, usize)>,
    restored: RestoredKeys,
    has_default_value: bool,
    controlled_value: bool,
    on_value_change: Option<PickerChangeHandler<Vec<usize>>>,
    controlled_open: bool,
    tab_requested_close: bool,
    opening_key: Option<NavigationKey>,
    opened_by_touch: bool,
    on_open_change: Option<PickerChangeHandler<bool>>,
    initial_focus: SelectInitialFocus,
    final_focus: Option<FocusHandle>,
    highlighted: Option<usize>,
    open: bool,
    owner_disabled: bool,
    field_disabled: bool,
    read_only: bool,
    clearable: bool,
    show_select_all: bool,
    max_selected: Option<usize>,
    groups: Vec<OptionGroup>,
    separators: Vec<usize>,
    skip_disabled: bool,
    placeholder: Option<SharedString>,
    empty: SharedString,
    input: Option<Entity<TextInput>>,
    query: String,
    filter_locally: bool,
    status: Option<SharedString>,
    has_more: bool,
    requested_more: bool,
    loading: bool,
    search: Typeahead,
    epoch: Instant,
    focus: FocusHandle,
    scope: FocusHandle,
    panel_scope: FocusHandle,
    content_focus: FocusHandle,
    option_focus: OptionFocus,
    tab_origin: FocusHandle,
    trigger: Rc<Cell<Bounds<Pixels>>>,
    scroll: ScrollHandle,
}

impl std::fmt::Debug for Select {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Select")
            .field("label", &self.label)
            .field("items", &self.items)
            .field("metadata", &self.metadata)
            .field("filter", &self.filter)
            .field("listing", &self.listing)
            .field("selection", &self.selection)
            .field("initial", &self.initial)
            .field("restored", &self.restored)
            .field("has_default_value", &self.has_default_value)
            .field("controlled_value", &self.controlled_value)
            .field("controlled_open", &self.controlled_open)
            .field("tab_requested_close", &self.tab_requested_close)
            .field("opening_key", &self.opening_key)
            .field("opened_by_touch", &self.opened_by_touch)
            .field("initial_focus", &self.initial_focus)
            .field("final_focus", &self.final_focus)
            .field("highlighted", &self.highlighted)
            .field("open", &self.open)
            .field("owner_disabled", &self.owner_disabled)
            .field("field_disabled", &self.field_disabled)
            .field("read_only", &self.read_only)
            .field("clearable", &self.clearable)
            .field("show_select_all", &self.show_select_all)
            .field("max_selected", &self.max_selected)
            .field("groups", &self.groups)
            .field("separators", &self.separators)
            .field("skip_disabled", &self.skip_disabled)
            .field("placeholder", &self.placeholder)
            .field("empty", &self.empty)
            .field("input", &self.input)
            .field("query", &self.query)
            .field("filter_locally", &self.filter_locally)
            .field("status", &self.status)
            .field("has_more", &self.has_more)
            .field("requested_more", &self.requested_more)
            .field("loading", &self.loading)
            .field("search", &self.search)
            .field("epoch", &self.epoch)
            .field("focus", &self.focus)
            .field("scope", &self.scope)
            .field("panel_scope", &self.panel_scope)
            .field("content_focus", &self.content_focus)
            .field("option_focus", &self.option_focus)
            .field("tab_origin", &self.tab_origin)
            .field("trigger", &self.trigger)
            .field("scroll", &self.scroll)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<SelectionChanged> for Select {}
impl EventEmitter<SelectValuesChanged> for Select {}
impl EventEmitter<SelectQueryChanged> for Select {}
impl EventEmitter<SelectLoadMore> for Select {}

impl Focusable for Select {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Select {
    /// Creates a picker. Invalid or disabled initial selections leave it empty.
    pub fn new(
        label: impl Into<SharedString>,
        items: Vec<Item>,
        initial: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle().tab_stop(true);
        let scope = cx.focus_handle();
        let panel_scope = cx.focus_handle();
        // Dialog panels are siblings of the trigger. Moving between the two
        // parts of this Select is still an internal focus change.
        for handle in [&scope, &panel_scope] {
            cx.on_focus_out(handle, window, |this, _, window, cx| {
                // A controlled or vetoed Tab exit can still be open when
                // the frame reports the same focus change.
                if !std::mem::take(&mut this.tab_requested_close)
                    && !this.contains_focus(window, cx)
                {
                    this.request_open(
                        false,
                        interaction(ChangeReason::FocusOut, ChangeSource::Programmatic, None),
                        cx,
                    );
                }
            })
            .detach();
        }
        cx.observe_window_activation(window, |this, window, cx| {
            if !window.is_window_active() {
                this.request_open(
                    false,
                    interaction(ChangeReason::WindowBlur, ChangeSource::Programmatic, None),
                    cx,
                );
            }
        })
        .detach();
        let mut selection = Selection::default();
        if let Some(index) = initial {
            selection.choose(&items, index);
        }
        let has_default_value = initial.is_some();
        let initial =
            Self::selection_identity(&items, &OptionMetadata::default(), selection.selected());
        Self {
            label: label.into(),
            listing: (0..items.len()).collect(),
            items,
            metadata: OptionMetadata::default(),
            filter: PickerFilter::Contains,
            selection,
            initial,
            restored: RestoredKeys::default(),
            has_default_value,
            controlled_value: false,
            on_value_change: None,
            controlled_open: false,
            tab_requested_close: false,
            opening_key: None,
            opened_by_touch: false,
            on_open_change: None,
            initial_focus: SelectInitialFocus::Default,
            final_focus: None,
            highlighted: None,
            open: false,
            owner_disabled: false,
            field_disabled: false,
            read_only: false,
            clearable: false,
            show_select_all: false,
            max_selected: None,
            groups: Vec::new(),
            separators: Vec::new(),
            skip_disabled: true,
            placeholder: None,
            empty: "No options".into(),
            input: None,
            query: String::new(),
            filter_locally: true,
            status: None,
            has_more: false,
            requested_more: false,
            loading: false,
            search: Typeahead::default(),
            epoch: Instant::now(),
            focus,
            scope,
            panel_scope,
            content_focus: cx.focus_handle(),
            option_focus: OptionFocus::default(),
            tab_origin: cx.focus_handle(),
            trigger: Default::default(),
            scroll: ScrollHandle::new(),
        }
    }

    /// Creates a picker in multiple mode with the supplied initial indices.
    pub fn multiple(
        label: impl Into<SharedString>,
        items: Vec<Item>,
        initial: &[usize],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut this = Self::new(label, items, None, window, cx);
        this.selection = Selection::new(SelectionMode::Multiple);
        for &i in initial {
            if !this.selection.is_selected(i) {
                this.selection.toggle(&this.items, i);
            }
        }
        this.has_default_value = true;
        this.initial =
            Self::selection_identity(&this.items, &this.metadata, this.selected_indices());
        this
    }

    pub(crate) fn selection_identity(
        items: &[Item],
        metadata: &OptionMetadata,
        indices: &[usize],
    ) -> Vec<(String, usize)> {
        indices
            .iter()
            .map(|&index| {
                let key = metadata.key(items, index);
                let occurrence = (0..index)
                    .filter(|&i| metadata.key(items, i) == key)
                    .count();
                (key.to_owned(), occurrence)
            })
            .collect()
    }

    pub(crate) fn resolve_selection(
        items: &[Item],
        metadata: &OptionMetadata,
        identities: &[(String, usize)],
    ) -> Vec<usize> {
        identities
            .iter()
            .filter_map(|(key, occurrence)| {
                (0..items.len())
                    .filter(|&i| metadata.key(items, i) == key)
                    .nth(*occurrence)
            })
            .collect()
    }

    /// Intercepts value proposals. In controlled mode, the owner applies accepted values.
    #[must_use]
    pub fn with_value_change_handler(
        mut self,
        controlled: bool,
        handler: impl Fn(&Vec<usize>, &mut ChangeDetails<ChangeReason, PickerInput<'_>>, &mut App)
        + 'static,
    ) -> Self {
        self.controlled_value = controlled;
        self.on_value_change = Some(Box::new(handler));
        self
    }

    /// Intercepts popup requests. In controlled mode, the owner applies accepted states.
    #[must_use]
    pub fn with_open_change_handler(
        mut self,
        controlled: bool,
        handler: impl Fn(&bool, &mut ChangeDetails<ChangeReason, PickerInput<'_>>, &mut App) + 'static,
    ) -> Self {
        self.controlled_open = controlled;
        self.on_open_change = Some(Box::new(handler));
        self
    }

    /// Starts with the popup open.
    #[must_use]
    pub fn with_default_open(mut self, open: bool, cx: &mut Context<Self>) -> Self {
        self.sync_open(open, cx);
        self
    }

    /// Configures focus after interactive opening and closing.
    #[must_use]
    pub fn with_popup_focus(
        mut self,
        initial: SelectInitialFocus,
        final_focus: Option<FocusHandle>,
    ) -> Self {
        self.initial_focus = initial;
        self.final_focus = final_focus;
        self
    }

    /// Returns the applied popup state.
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.open
    }

    fn contains_focus(&self, window: &Window, cx: &App) -> bool {
        self.scope.contains_focused(window, cx)
            || self.panel_scope.contains_focused(window, cx)
            || self.focus.is_focused(window)
            || self.content_focus.is_focused(window)
            || self.option_focus.focused(window).is_some()
            || self
                .input
                .as_ref()
                .is_some_and(|input| input.focus_handle(cx).is_focused(window))
    }

    /// Applies the owner's open state and updates focus when the picker owns it.
    pub fn set_open(&mut self, open: bool, window: &mut Window, cx: &mut Context<Self>) {
        let had_focus = self.contains_focus(window, cx);
        let changed = self.sync_open(open, cx);
        if changed && had_focus {
            self.update_popup_focus(window, cx);
        }
    }

    /// Returns all selected original indices, in selection order.
    #[must_use]
    pub fn selected_indices(&self) -> &[usize] {
        self.selection.selected()
    }

    /// Replaces the selection with enabled, unique indices.
    pub fn set_selected_indices(&mut self, indices: &[usize], cx: &mut Context<Self>) {
        self.change_selection(cx, |selection, items| {
            selection.clear();
            for &i in indices {
                if !selection.is_selected(i) {
                    selection.toggle(items, i);
                }
            }
        });
    }

    /// Restores saved label keys, including keys whose options have yet to arrive.
    /// The change handler receives the indices that can currently be resolved.
    pub fn restore_keys(&mut self, keys: &[String], cx: &mut Context<Self>) -> bool {
        let mut restored = RestoredKeys::new(keys, self.selection.mode());
        let next = restored.reconcile(&self.items, &self.metadata, self.selection.mode());
        if !approved(
            self.on_value_change.as_ref(),
            &next.selected().to_vec(),
            interaction(ChangeReason::Restore, ChangeSource::Programmatic, None),
            cx,
        ) {
            return false;
        }
        if !self.controlled_value {
            self.restored = restored;
            self.apply_selection(next, cx);
        }
        true
    }

    /// Replaces the collection, preserving enabled choices by label occurrence.
    /// Retains groups whose members keep their positions.
    pub fn set_items(&mut self, items: Vec<Item>, cx: &mut Context<Self>) {
        self.replace_items(items, OptionMetadata::default(), cx);
    }

    /// Replaces options, retaining selections by key even if their labels change.
    pub fn set_options(&mut self, options: Vec<PickerOption>, cx: &mut Context<Self>) {
        let (items, metadata) = OptionMetadata::split(options);
        self.replace_items(items, metadata, cx);
    }

    /// Replaces the options and their application values, retaining selections by key.
    pub fn set_valued_options(
        &mut self,
        options: Vec<crate::styled_select::ValuedPickerOption>,
        cx: &mut Context<Self>,
    ) {
        let (items, metadata) = OptionMetadata::split_valued(options);
        self.replace_items(items, metadata, cx);
    }

    /// Revision of the searchable keys, labels and keywords in display order.
    /// Changing only application values or disabled states leaves it unchanged.
    #[must_use]
    pub fn labels_version(&self) -> u64 {
        self.metadata.labels_version
    }

    /// Returns the application value at an original option index.
    #[must_use]
    pub fn option_value(&self, index: usize) -> Option<serde_json::Value> {
        self.metadata.value(&self.items, index)
    }

    /// Returns the key at an original option index.
    #[must_use]
    pub fn option_key(&self, index: usize) -> Option<&str> {
        self.items
            .get(index)
            .map(|_| self.metadata.key(&self.items, index))
    }

    /// Finds the label associated with a key in the current options.
    #[must_use]
    pub fn option_label(&self, key: &str) -> Option<&str> {
        self.items.iter().enumerate().find_map(|(index, item)| {
            (self.metadata.key(&self.items, index) == key).then_some(item.label.as_str())
        })
    }

    fn replace_items(
        &mut self,
        items: Vec<Item>,
        mut metadata: OptionMetadata,
        cx: &mut Context<Self>,
    ) {
        metadata.update_labels_version(&items, &self.metadata, &self.items);
        let remap = self.metadata.remap(&self.items, &metadata, &items);
        self.option_focus.remap(&remap, &items, self.skip_disabled);
        self.metadata = metadata;
        let selected: Vec<_> = self
            .selected_indices()
            .iter()
            .filter_map(|&i| remap[i])
            .collect();
        self.highlighted = self.highlighted.and_then(|i| remap[i]);
        if self.items.len() != items.len() {
            self.requested_more = false;
        }
        self.items = items;
        self.groups
            .retain(|group| group.items.clone().all(|index| remap[index] == Some(index)));
        self.search.reset();
        if self.restored.is_pending() {
            let next = self
                .restored
                .reconcile(&self.items, &self.metadata, self.selection.mode());
            self.apply_selection(next, cx);
        } else {
            self.set_selected_indices(&selected, cx);
        }
        self.refresh_listing();
        self.reconcile_highlight(cx);
    }

    pub(crate) fn sync_single_options(
        &mut self,
        items: Vec<Item>,
        selected: usize,
        cx: &mut Context<Self>,
    ) {
        self.sync_open(false, cx);
        let mut metadata = OptionMetadata::default();
        metadata.update_labels_version(&items, &self.metadata, &self.items);
        self.option_focus.remap(
            &self.metadata.remap(&self.items, &metadata, &items),
            &items,
            self.skip_disabled,
        );
        self.items = items;
        self.metadata = metadata;
        self.groups.clear();
        self.refresh_listing();
        self.restored = RestoredKeys::default();
        self.selection.clear();
        self.selection.choose(&self.items, selected);
        cx.notify();
    }

    /// Sets headings using non-overlapping, in-bounds ranges of original indices.
    pub fn set_groups(&mut self, groups: Vec<OptionGroup>, cx: &mut Context<Self>) {
        self.groups = valid_groups(groups, self.items.len());
        self.refresh_listing();
        cx.notify();
    }

    /// Places separators before the given original option indices.
    pub fn set_separators(&mut self, mut boundaries: Vec<usize>, cx: &mut Context<Self>) {
        boundaries.sort_unstable();
        boundaries.dedup();
        self.separators = boundaries;
        cx.notify();
    }

    /// Controls whether keyboard navigation skips disabled options.
    /// Disabled options remain unavailable for selection.
    pub fn set_skip_disabled(&mut self, skip: bool, cx: &mut Context<Self>) {
        self.skip_disabled = skip;
        self.reconcile_highlight(cx);
    }

    /// Disables interaction and removes the trigger from keyboard navigation.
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
        self.focus = self.focus.clone().tab_stop(!disabled);
        if let Some(input) = &self.input {
            input.update(cx, |input, cx| input.set_disabled(disabled, cx));
        }
        if disabled {
            self.sync_open(false, cx);
        }
        cx.notify();
    }

    /// Allows browsing the popup while preventing user and agent value changes.
    pub fn set_read_only(&mut self, read_only: bool, cx: &mut Context<Self>) {
        self.read_only = read_only;
        cx.notify();
    }

    /// Sets the trigger text used when the selection is empty.
    pub fn set_placeholder(
        &mut self,
        placeholder: impl Into<SharedString>,
        cx: &mut Context<Self>,
    ) {
        self.placeholder = Some(placeholder.into());
        cx.notify();
    }

    /// Sets the message shown when the popup has no results.
    pub fn set_empty_message(&mut self, message: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.empty = message.into();
        cx.notify();
    }

    /// Controls whether a separate clear button appears beside the trigger.
    pub fn set_clearable(&mut self, clearable: bool, cx: &mut Context<Self>) {
        self.clearable = clearable;
        cx.notify();
    }

    /// Shows select-all controls in multiple mode, including inside groups.
    pub fn show_select_all(&mut self, show: bool, cx: &mut Context<Self>) {
        self.show_select_all = show;
        cx.notify();
    }

    /// Adds a search field. Disable local filtering when a loader supplies the results.
    pub fn enable_search(
        &mut self,
        label: impl Into<SharedString>,
        filter_locally: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.filter_locally = filter_locally;
        self.refresh_listing();
        if self.input.is_none() {
            let label = label.into();
            let input = cx.new(|cx| {
                let mut input = TextInput::new(label, window, cx);
                input.set_disabled(self.is_disabled(), cx);
                input
            });
            // Unmarking a candidate can commit it without changing its text.
            cx.observe(&input, |this, input, cx| {
                let input = input.read(cx);
                if this.open && !input.is_composing() && this.query != input.value() {
                    this.set_query(input.value().to_owned(), cx);
                }
            })
            .detach();
            self.input = Some(input);
        }
        self.reconcile_highlight(cx);
    }

    /// Limits how many selections an interaction may add in multiple mode.
    pub fn set_max_selected(&mut self, limit: Option<usize>, cx: &mut Context<Self>) {
        self.max_selected = limit;
        cx.notify();
    }

    /// Returns the current search query.
    #[must_use]
    pub fn query(&self) -> &str {
        &self.query
    }

    /// Sets loader feedback such as "Loading…" or the result count.
    pub fn set_status(&mut self, status: Option<SharedString>, cx: &mut Context<Self>) {
        self.status = status;
        cx.notify();
    }

    /// Enables page requests at the end of the visible list.
    /// Changing the page length or the query allows the next request.
    pub fn set_has_more(&mut self, has_more: bool, cx: &mut Context<Self>) {
        if self.has_more != has_more {
            self.has_more = has_more;
            self.requested_more = false;
            cx.notify();
        }
    }

    /// Suspends page requests while a load is in progress.
    pub fn set_loading(&mut self, loading: bool, cx: &mut Context<Self>) {
        self.loading = loading;
        cx.notify();
    }

    /// Allows a failed page to be requested again when navigation reaches the end.
    pub fn load_more_failed(&mut self, cx: &mut Context<Self>) {
        self.loading = false;
        self.requested_more = false;
        cx.notify();
    }

    fn request_more(&mut self, cx: &mut Context<Self>) {
        if self.open && self.has_more && !self.requested_more && !self.loading {
            self.requested_more = true;
            cx.emit(SelectLoadMore(self.query.clone()));
        }
    }

    /// Configures matching and ranking for local search.
    pub fn set_filter(&mut self, filter: PickerFilter, cx: &mut Context<Self>) {
        self.filter = filter;
        self.refresh_listing();
        self.reconcile_highlight(cx);
    }

    /// Updates the search query and its visible options.
    pub fn set_query(&mut self, query: impl Into<String>, cx: &mut Context<Self>) {
        let query = query.into();
        if self.query == query {
            return;
        }
        self.query = query;
        self.search.reset();
        if let Some(input) = &self.input {
            input.update(cx, |input, cx| input.set_value(&self.query, cx));
        }
        self.requested_more = false;
        self.refresh_listing();
        if self.open {
            self.highlighted = list_destination(
                &self.listing,
                &self.items,
                None,
                NavigationKey::Home,
                self.skip_disabled,
                false,
            );
            if let Some(index) = self.highlighted {
                self.highlight(index, cx);
            }
        }
        cx.emit(SelectQueryChanged(self.query.clone()));
        cx.notify();
    }

    /// Original indices of the visible options, in display order.
    #[must_use]
    pub fn visible_indices(&self) -> &[usize] {
        &self.listing
    }

    fn refresh_listing(&mut self) {
        let filter = if self.filter_locally {
            &self.filter
        } else {
            &PickerFilter::Unfiltered
        };
        self.listing = self
            .metadata
            .listing(&self.items, &self.groups, &self.query, filter);
    }

    fn navigation_items(&self, skip_disabled: bool) -> Vec<Item> {
        self.listing
            .iter()
            .map(|&i| {
                let mut item = self.items[i].clone();
                item.disabled &= skip_disabled;
                item
            })
            .collect()
    }

    fn navigation_position(&self, index: Option<usize>) -> Option<usize> {
        let index = index?;
        self.listing.iter().position(|&i| i == index)
    }

    fn reconcile_highlight(&mut self, cx: &mut Context<Self>) {
        if self.open {
            let next = GridNavigation::new(1).tab_stop(
                &self.navigation_items(self.skip_disabled),
                self.navigation_position(self.highlighted.or(self.selected())),
            );
            if let Some(i) = next {
                self.highlight(self.listing[i], cx);
                return;
            }
            self.highlighted = None;
        }
        cx.notify();
    }

    /// Returns the committed item index, independent of the popup highlight.
    #[must_use]
    pub fn selected(&self) -> Option<usize> {
        self.selection.selected().first().copied()
    }

    /// Returns the highlighted index while the popup is open.
    #[must_use]
    pub fn highlighted(&self) -> Option<usize> {
        self.highlighted
    }

    /// Returns the committed option.
    #[must_use]
    pub fn value(&self) -> Option<&Item> {
        self.selected().map(|i| &self.items[i])
    }

    /// Changes or clears the committed selection. Invalid or disabled indices are ignored.
    pub fn set_selected(&mut self, index: Option<usize>, cx: &mut Context<Self>) {
        self.change_selection(cx, |selection, items| match index {
            Some(i) => selection.choose(items, i),
            None => selection.clear(),
        });
    }

    fn change_selection(
        &mut self,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut Selection, &[Item]),
    ) {
        self.restored = RestoredKeys::default();
        let mut next = self.selection.clone();
        change(&mut next, &self.items);
        self.apply_selection(next, cx);
    }

    fn apply_selection(&mut self, next: Selection, cx: &mut Context<Self>) {
        let previous = self.selected();
        let changed = self.selected_indices() != next.selected();
        self.selection = next;
        if changed {
            if previous != self.selected() {
                cx.emit(SelectionChanged(self.selected()));
            }
            cx.emit(SelectValuesChanged(self.selected_indices().to_vec()));
            cx.notify();
        }
    }

    fn request_selection(
        &mut self,
        interaction: PickerInteraction<'_>,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut Selection, &[Item]),
    ) -> bool {
        let reason = interaction.reason;
        let mut next = self.selection.clone();
        change(&mut next, &self.items);
        if interaction.reason != ChangeReason::Reset
            && next.selected().len() > self.selected_indices().len()
            && self.exceeds_selection_limit(next.selected().len())
        {
            return false;
        }
        if next.selected() != self.selected_indices()
            && !approved(
                self.on_value_change.as_ref(),
                &next.selected().to_vec(),
                interaction,
                cx,
            )
        {
            return false;
        }
        if !self.controlled_value {
            self.restored
                .update(&self.items, &self.metadata, &next, reason);
            self.apply_selection(next, cx);
        }
        true
    }

    /// Closes the popup without choosing the highlighted row.
    pub fn dismiss(&mut self, cx: &mut Context<Self>) {
        self.request_open(
            false,
            interaction(ChangeReason::Imperative, ChangeSource::Programmatic, None),
            cx,
        );
    }

    fn sync_open(&mut self, open: bool, cx: &mut Context<Self>) -> bool {
        if self.open == open {
            return false;
        }
        self.open = open;
        self.tab_requested_close = false;
        self.search.reset();
        if open {
            self.reconcile_highlight(cx);
            if let SelectInitialFocus::Option(index) = self.initial_focus
                && self.listing.contains(&index)
                && (!self.skip_disabled || !self.items[index].disabled)
            {
                self.opening_key = None;
                self.highlight(index, cx);
            } else if let Some(key) = self.opening_key.take() {
                self.navigate_rows(key, cx);
            }
        } else {
            self.opening_key = None;
            self.opened_by_touch = false;
            self.highlighted = None;
            if !self.query.is_empty() {
                self.query.clear();
                self.refresh_listing();
                self.requested_more = false;
                cx.emit(SelectQueryChanged(String::new()));
            }
            if let Some(input) = &self.input {
                input.update(cx, |input, cx| input.set_value("", cx));
            }
            cx.notify();
        }
        true
    }

    fn request_open(
        &mut self,
        open: bool,
        interaction: PickerInteraction<'_>,
        cx: &mut Context<Self>,
    ) -> bool {
        self.request_open_at(open, interaction, None, cx)
    }

    fn request_open_at(
        &mut self,
        open: bool,
        interaction: PickerInteraction<'_>,
        key: Option<NavigationKey>,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.open == open {
            return true;
        }
        let touch = interaction.source == ChangeSource::Touch;
        self.opening_key = None;
        if (open && self.is_disabled())
            || !approved(self.on_open_change.as_ref(), &open, interaction, cx)
        {
            return false;
        }
        if open {
            self.opening_key = key;
            self.opened_by_touch = touch;
        }
        if !self.controlled_open {
            self.sync_open(open, cx);
        }
        true
    }

    fn navigate_rows(&mut self, nav: NavigationKey, cx: &mut Context<Self>) {
        self.search.reset();
        if let Some(index) = list_destination(
            &self.listing,
            &self.items,
            self.highlighted,
            nav,
            self.skip_disabled,
            false,
        ) {
            self.highlight(index, cx);
            if matches!(
                nav,
                NavigationKey::Down | NavigationKey::End | NavigationKey::PageDown
            ) && list_destination(
                &self.listing,
                &self.items,
                None,
                NavigationKey::End,
                self.skip_disabled,
                false,
            ) == Some(index)
            {
                self.request_more(cx);
            }
        }
    }

    fn focus_highlight_if_real(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.content_focus.is_focused(window)
            || self.option_focus.focused(window).is_some()
            || (self.focus.is_focused(window)
                && !matches!(self.initial_focus, SelectInitialFocus::Trigger))
        {
            self.focus_highlight(window, cx);
        }
    }

    fn focus_highlight(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.option_focus.sync(&self.items, self.skip_disabled, cx);
        self.highlighted
            .and_then(|i| self.option_focus.get(i))
            .unwrap_or(&self.content_focus)
            .focus(window, cx);
    }

    fn update_popup_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.open {
            if (matches!(self.initial_focus, SelectInitialFocus::Search)
                || (!self.opened_by_touch
                    && matches!(self.initial_focus, SelectInitialFocus::Default)))
                && let Some(input) = &self.input
            {
                input.focus_handle(cx).focus(window, cx);
                return;
            }
            match self.initial_focus {
                SelectInitialFocus::Trigger => self.focus.focus(window, cx),
                SelectInitialFocus::Content => self.content_focus.focus(window, cx),
                SelectInitialFocus::Default if self.opened_by_touch => {
                    self.content_focus.focus(window, cx)
                }
                _ => self.focus_highlight(window, cx),
            }
        } else {
            self.final_focus
                .as_ref()
                .unwrap_or(&self.focus)
                .focus(window, cx);
        }
    }

    fn request_open_with_focus(
        &mut self,
        open: bool,
        interaction: PickerInteraction<'_>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let previous = self.open;
        self.request_open(open, interaction, cx);
        if self.open != previous {
            self.update_popup_focus(window, cx);
        }
    }

    fn choose(
        &mut self,
        index: usize,
        why: PickerInteraction<'_>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_disabled() || self.read_only || self.items.get(index).is_none_or(|i| i.disabled)
        {
            return;
        }
        if self.selection.mode() == SelectionMode::Multiple {
            self.request_selection(why, cx, |s, items| s.toggle(items, index));
        } else {
            self.request_selection(why.clone(), cx, |s, items| s.choose(items, index));
            self.request_open_with_focus(false, why, window, cx);
        }
    }

    fn highlight(&mut self, index: usize, cx: &mut Context<Self>) {
        self.highlighted = Some(index);
        let mut previous_group = None;
        let mut row = 0;
        for (position, &i) in self.listing.iter().enumerate() {
            row += usize::from(separator_before(&self.separators, &self.listing, position));
            let group = self
                .groups
                .iter()
                .position(|group| group.items.contains(&i));
            row += usize::from(group.is_some() && group != previous_group);
            if i == index {
                break;
            }
            previous_group = group;
            row += 1;
        }
        self.scroll.scroll_to_item(row);
        cx.notify();
    }

    fn activate(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !event.is_held {
            let input = PickerInput::Key(event);
            if let Some(i) = self.highlighted {
                self.choose(
                    i,
                    interaction(ChangeReason::ItemPress, ChangeSource::Keyboard, Some(input)),
                    window,
                    cx,
                );
            } else if !self.open {
                self.request_open_with_focus(
                    true,
                    interaction(
                        ChangeReason::TriggerPress,
                        ChangeSource::Keyboard,
                        Some(input),
                    ),
                    window,
                    cx,
                );
            }
        }
    }

    fn bind_keys(
        view: gpui::Stateful<gpui::Div>,
        in_dialog: bool,
        cx: &Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        view.capture_key_down(cx.listener(move |this, event, window, cx| {
            if let Some(input) = &this.input
                && input.focus_handle(cx).is_focused(window)
                && !input.read(cx).is_composing()
            {
                this.key_down(event, in_dialog, window, cx);
            }
        }))
        .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
            if this.focus.is_focused(window)
                || this.panel_scope.is_focused(window)
                || this.content_focus.is_focused(window)
                || this.option_focus.focused(window).is_some()
                || (in_dialog
                    && event.keystroke.key == "tab"
                    && this.panel_scope.contains_focused(window, cx))
            {
                this.key_down(event, in_dialog, window, cx);
            }
        }))
    }

    fn tab_within_panel(&self, backward: bool, window: &mut Window, cx: &mut App) -> bool {
        let on_control = |window: &Window, cx: &App| {
            self.panel_scope.contains_focused(window, cx) && !self.panel_scope.is_focused(window)
        };
        if (self.input.is_none() && !self.show_select_all) || !on_control(window, cx) {
            return false;
        }
        if backward {
            window.focus_prev(cx);
        } else {
            window.focus_next(cx);
        }
        on_control(window, cx)
    }

    fn key_down(
        &mut self,
        event: &KeyDownEvent,
        in_dialog: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let stroke = &event.keystroke;
        let modifiers = stroke.modifiers;
        let (key, emacs_arrow) = list_arrow(&stroke.key, modifiers, crate::platform::is_apple(cx));
        let open = self.open;
        let input = PickerInput::Key(event);
        let why = |reason| interaction(reason, ChangeSource::Keyboard, Some(input));
        let editing = open
            && self
                .input
                .as_ref()
                .is_some_and(|input| input.focus_handle(cx).is_focused(window));
        if self.is_disabled() {
            return;
        }
        let edge = modifiers.platform
            && !modifiers.control
            && !modifiers.alt
            && matches!(key, "up" | "down");
        if (modifiers.control || modifiers.platform) && !edge && !emacs_arrow {
            if key == "a"
                && !modifiers.shift
                && open
                && !editing
                && self.selection.mode() == SelectionMode::Multiple
            {
                if !event.is_held {
                    self.request_toggle_all(0..self.items.len(), why(ChangeReason::Shortcut), cx);
                }
                cx.stop_propagation();
                window.prevent_default();
            }
            return;
        }
        let now = self.epoch.elapsed();
        match key {
            "up" if modifiers.alt && open => {
                if self.selection.mode() == SelectionMode::Multiple {
                    self.request_open_with_focus(
                        false,
                        why(ChangeReason::TriggerPress),
                        window,
                        cx,
                    );
                } else if let Some(i) = self.highlighted {
                    self.choose(i, why(ChangeReason::ItemPress), window, cx);
                }
            }
            "down" if modifiers.alt && !open => {
                self.request_open_with_focus(true, why(ChangeReason::TriggerPress), window, cx)
            }
            _ if modifiers.alt => return,
            "escape" if open => {
                self.request_open_with_focus(false, why(ChangeReason::EscapeKey), window, cx)
            }
            "tab" if open && in_dialog => {
                if self.tab_within_panel(modifiers.shift, window, cx) {
                    cx.stop_propagation();
                    window.prevent_default();
                    return;
                }
                // The host traverses the last rendered frame. Keep the
                // trigger in it so wrapping can return to a sole control.
                self.request_open(false, why(ChangeReason::FocusOut), cx);
                self.focus.focus(window, cx);
                DialogPanels::tab_from_trigger(&self.panel_scope, event, window, cx);
                self.tab_requested_close = self.open && !self.contains_focus(window, cx);
                return;
            }
            "tab" if open && self.input.is_none() && !self.show_select_all => {
                self.request_open(false, why(ChangeReason::FocusOut), cx);
                self.tab_origin.focus(window, cx);
                if modifiers.shift {
                    window.focus_prev(cx);
                } else {
                    window.focus_next(cx);
                }
                if self.tab_origin.is_focused(window) {
                    self.focus.focus(window, cx);
                }
            }
            "tab" => return,
            "enter" => self.activate(event, window, cx),
            "down" | "up" if !open => {
                self.request_open_with_focus(true, why(ChangeReason::TriggerPress), window, cx)
            }
            "home" | "end" if editing => return,
            "up" | "down" | "home" | "end" | "pageup" | "pagedown" => {
                let nav = match (key, edge) {
                    ("up", true) | ("home" | "pageup", _) => NavigationKey::Home,
                    ("down", true) | ("end" | "pagedown", _) => NavigationKey::End,
                    ("up", _) => NavigationKey::Up,
                    _ => NavigationKey::Down,
                };
                if !open {
                    if self.request_open_at(true, why(ChangeReason::TriggerPress), Some(nav), cx)
                        && self.open
                    {
                        self.update_popup_focus(window, cx);
                    }
                } else {
                    self.navigate_rows(nav, cx);
                    self.focus_highlight_if_real(window, cx);
                }
            }
            _ if editing => return,
            _ => {
                let Some(ch) = crate::printable_key(stroke) else {
                    return;
                };
                let items = self.navigation_items(true);
                if let Some(i) = self.search.search_enabled(
                    &items,
                    self.navigation_position(self.highlighted.or(self.selected())),
                    ch,
                    now,
                ) {
                    let i = self.listing[i];
                    if open {
                        self.highlight(i, cx);
                        self.focus_highlight_if_real(window, cx);
                    } else if !self.read_only && self.selection.mode() == SelectionMode::Single {
                        self.request_selection(
                            why(ChangeReason::ListNavigation),
                            cx,
                            |s, items| s.choose(items, i),
                        );
                    }
                } else if ch == ' ' {
                    self.activate(event, window, cx);
                } else {
                    return;
                }
            }
        }
        cx.stop_propagation();
        window.prevent_default();
    }
}

impl Select {
    fn exceeds_selection_limit(&self, count: usize) -> bool {
        self.selection.mode() == SelectionMode::Multiple
            && self.max_selected.is_some_and(|limit| {
                let missing = self
                    .restored
                    .0
                    .len()
                    .saturating_sub(self.selected_indices().len());
                count.saturating_add(missing) > limit
            })
    }

    fn selectable_indices(
        &self,
        range: std::ops::Range<usize>,
    ) -> impl Iterator<Item = usize> + Clone {
        self.listing
            .iter()
            .copied()
            .filter(move |&i| range.contains(&i) && !self.items[i].disabled)
    }

    #[cfg(all(test, any(not(sdk_focus), sdk_focus = "styled_select")))]
    fn toggle_all(&mut self, range: std::ops::Range<usize>, cx: &mut Context<Self>) {
        self.request_toggle_all(
            range,
            interaction(ChangeReason::Imperative, ChangeSource::Programmatic, None),
            cx,
        );
    }

    fn request_toggle_all(
        &mut self,
        range: std::ops::Range<usize>,
        why: PickerInteraction<'_>,
        cx: &mut Context<Self>,
    ) {
        if self.is_disabled() || self.read_only || self.selection.mode() != SelectionMode::Multiple
        {
            return;
        }
        let enabled: Vec<_> = self.selectable_indices(range).collect();
        let clear = enabled.iter().all(|&i| self.selection.is_selected(i));
        self.request_selection(why, cx, |selection, items| {
            for i in enabled {
                if selection.is_selected(i) == clear {
                    selection.toggle(items, i);
                }
            }
        });
    }

    fn select_all_control(
        &self,
        id: usize,
        label: SharedString,
        range: std::ops::Range<usize>,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let palette = Palette::get(cx);
        let enabled = self.selectable_indices(range.clone());
        let selected = enabled
            .clone()
            .filter(|&i| self.selection.is_selected(i))
            .count();
        let total = enabled.count();
        let unavailable = total == 0
            || self.read_only
            || (selected < total
                && self.exceeds_selection_limit(self.selected_indices().len() + total - selected));
        let state = if selected == 0 {
            gpui::Toggled::False
        } else if selected == total {
            gpui::Toggled::True
        } else {
            gpui::Toggled::Mixed
        };
        div()
            .id(("select-all", id))
            .debug_selector(move || format!("select-all-{id}"))
            .role(Role::CheckBox)
            .aria_label(label.clone())
            .aria_toggled(state)
            .flex()
            .gap_2()
            .items_center()
            .px_2()
            .h(px(32.))
            .child(match state {
                gpui::Toggled::False => "☐",
                gpui::Toggled::True => "☑",
                gpui::Toggled::Mixed => "⊟",
            })
            .child(label)
            .when(unavailable, |row| {
                row.opacity(0.45).aria_description("Unavailable")
            })
            .when(!unavailable, |row| {
                let click = range.clone();
                let key_range = range.clone();

                let entity = cx.weak_entity();
                row.focusable()
                    .tab_stop(true)
                    .cursor_pointer()
                    .focus_visible(|row| row.bg(rgb(palette.highlight)))
                    .on_click(cx.listener(move |this, event, _, cx| {
                        this.request_toggle_all(
                            click.clone(),
                            interaction(
                                ChangeReason::ItemPress,
                                click_source(event),
                                Some(PickerInput::Click(event)),
                            ),
                            cx,
                        )
                    }))
                    .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                        match event.keystroke.key.as_str() {
                            "escape" => this.request_open_with_focus(
                                false,
                                interaction(
                                    ChangeReason::EscapeKey,
                                    ChangeSource::Keyboard,
                                    Some(PickerInput::Key(event)),
                                ),
                                window,
                                cx,
                            ),
                            "enter" | "space" if !event.is_held => this.request_toggle_all(
                                key_range.clone(),
                                interaction(
                                    ChangeReason::ItemPress,
                                    ChangeSource::Keyboard,
                                    Some(PickerInput::Key(event)),
                                ),
                                cx,
                            ),
                            "enter" | "space" => {}
                            _ => return,
                        }
                        cx.stop_propagation();
                        window.prevent_default();
                    }))
                    .on_a11y_action(gpui::AccessibleAction::Click, move |_, _, cx| {
                        let _ = entity.update(cx, |this, cx| {
                            this.request_toggle_all(
                                range.clone(),
                                interaction(ChangeReason::ItemPress, ChangeSource::Virtual, None),
                                cx,
                            )
                        });
                    })
            })
    }

    fn clear_from_ui(
        &mut self,
        source: ChangeSource,
        event: Option<PickerInput<'_>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.is_disabled() && !self.read_only {
            let why = interaction(ChangeReason::ClearPress, source, event);
            if self.request_selection(why.clone(), cx, |s, _| s.clear()) {
                if self.open {
                    self.request_open_with_focus(false, why, window, cx);
                } else {
                    self.focus.focus(window, cx);
                }
            }
        }
    }
}

impl Render for Select {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = Palette::get(cx);
        if self.open {
            self.option_focus.sync(&self.items, self.skip_disabled, cx);
            self.option_focus
                .recover(window, cx, &self.content_focus, |i| {
                    !self.listing.contains(&i)
                });
        } else {
            self.option_focus.recover(window, cx, &self.focus, |_| true);
            if self.content_focus.is_focused(window) {
                self.focus.focus(window, cx);
            }
        }
        if let Some(index) = self.option_focus.newly_focused(window)
            && self.open
            && self.highlighted != Some(index)
        {
            self.highlight(index, cx);
        }
        let trigger = self.trigger.clone();
        let id = cx.entity_id();
        let title: SharedString = if self.selected_indices().is_empty() {
            self.placeholder
                .clone()
                .unwrap_or_else(|| self.label.clone())
        } else {
            self.selected_indices()
                .iter()
                .map(|&i| self.items[i].label.as_str())
                .collect::<Vec<_>>()
                .join(", ")
                .into()
        };
        let bounds = trigger.get();
        let active = self.highlighted;
        let open = self.open;
        let multiple = self.selection.mode() == SelectionMode::Multiple;
        let visible_count = self.listing.len();
        let virtual_focus = self.option_focus.focused(window).is_none();
        let dialog = if open {
            DialogPanels::current(window, cx)
        } else {
            None
        };
        let mut previous_group = None;
        div()
            .relative()
            .w_full()
            .flex()
            .gap_1()
            .on_children_prepainted(move |children, _, cx| {
                if let Some(bounds) = children.first()
                    && trigger.replace(*bounds) != *bounds
                    && open
                {
                    cx.defer(move |cx| cx.notify(id));
                }
            })
            .id("select")
            .track_focus(&self.scope)
            .role(Role::ComboBox)
            .when(!self.is_disabled(), |d| {
                d.on_a11y_action(gpui::AccessibleAction::Click, {
                    let picker = cx.weak_entity();
                    move |_, window, cx| {
                        let _ = picker.update(cx, |this, cx| {
                            this.focus.focus(window, cx);
                            this.request_open_with_focus(
                                !this.open,
                                interaction(
                                    ChangeReason::TriggerPress,
                                    ChangeSource::Virtual,
                                    None,
                                ),
                                window,
                                cx,
                            );
                        });
                    }
                })
            })
            .aria_label(self.label.clone())
            .aria_value(title.clone())
            .aria_expanded(open)
            .when(self.is_disabled(), |d| {
                d.opacity(0.45).aria_description("Unavailable")
            })
            .when(self.read_only && !self.is_disabled(), |d| {
                d.aria_description("Read only")
            })
            .text_sm()
            .text_color(rgb(palette.text))
            .map(|view| Self::bind_keys(view, dialog.is_some(), cx))
            .child(
                div()
                    .id("trigger")
                    .debug_selector(|| "select-trigger".into())
                    .when(!self.is_disabled(), |trigger| {
                        if open && dialog.is_none() && self.input.is_none() {
                            trigger.track_focus(&self.focus.clone().tab_stop(false))
                        } else {
                            trigger.track_focus(&self.focus.clone().tab_stop(true))
                        }
                    })
                    .flex()
                    .items_center()
                    .justify_between()
                    .flex_1()
                    .min_w_0()
                    .h(px(38.))
                    .px_3()
                    .bg(rgb(palette.surface))
                    .border_1()
                    .rounded_md()
                    .border_color(rgb(
                        if self.scope.contains_focused(window, cx)
                            || self.panel_scope.contains_focused(window, cx)
                        {
                            palette.accent
                        } else {
                            palette.border
                        },
                    ))
                    .child(div().truncate().child(title))
                    .child(if open { "▴" } else { "▾" })
                    .when(!self.is_disabled(), |d| {
                        d.cursor_pointer()
                            .on_click(cx.listener(|this, event, window, cx| {
                                if matches!(event, gpui::ClickEvent::Keyboard(_)) {
                                    return;
                                }
                                this.focus.focus(window, cx);
                                this.request_open_with_focus(
                                    !this.open,
                                    interaction(
                                        ChangeReason::TriggerPress,
                                        click_source(event),
                                        Some(PickerInput::Click(event)),
                                    ),
                                    window,
                                    cx,
                                );
                            }))
                    }),
            )
            .when(
                self.clearable
                    && !self.is_disabled()
                    && !self.read_only
                    && !self.selected_indices().is_empty(),
                |d| {
                    let entity = cx.weak_entity();
                    d.child(
                        div()
                            .id("clear")
                            .debug_selector(|| "select-clear".into())
                            .role(Role::Button)
                            .aria_label("Clear selection")
                            .focusable()
                            .tab_stop(true)
                            .cursor_pointer()
                            .p_2()
                            .child("×")
                            .focus_visible(|d| d.bg(rgb(palette.highlight)))
                            .on_click(cx.listener(|this, event, window, cx| {
                                this.clear_from_ui(
                                    click_source(event),
                                    Some(PickerInput::Click(event)),
                                    window,
                                    cx,
                                )
                            }))
                            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                                if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                                    if !event.is_held {
                                        this.clear_from_ui(
                                            ChangeSource::Keyboard,
                                            Some(PickerInput::Key(event)),
                                            window,
                                            cx,
                                        );
                                    }
                                    cx.stop_propagation();
                                    window.prevent_default();
                                }
                            }))
                            .on_a11y_action(gpui::AccessibleAction::Click, move |_, window, cx| {
                                let _ = entity.update(cx, |this, cx| {
                                    this.clear_from_ui(ChangeSource::Virtual, None, window, cx)
                                });
                            }),
                    )
                },
            )
            .when(
                open && dialog.is_none() && self.input.is_none() && !self.show_select_all,
                |d| d.child(div().absolute().size_0().track_focus(&self.tab_origin)),
            )
            .when(open, |view| {
                let panel = div()
                    .id(("select-panel", id))
                    .occlude()
                    .w(bounds.size.width)
                    .bg(rgb(palette.surface))
                    .border_1()
                    .border_color(rgb(palette.border))
                    .rounded_md()
                    .shadow_lg()
                    .p_1()
                    .on_mouse_down_out(cx.listener(
                        move |this, event: &gpui::MouseDownEvent, _, cx| {
                            if !bounds.contains(&event.position) {
                                this.request_open(
                                    false,
                                    interaction(
                                        ChangeReason::OutsidePress,
                                        ChangeSource::Mouse,
                                        Some(PickerInput::OutsidePress(event)),
                                    ),
                                    cx,
                                );
                            }
                        },
                    ))
                    .children(self.input.clone())
                    .when_some(self.status.clone(), |panel, status| {
                        panel.child(
                            div()
                                .id("status")
                                .role(Role::Status)
                                .px_2()
                                .py_1()
                                .child(status),
                        )
                    })
                    .when(
                        multiple && self.show_select_all && !self.items.is_empty(),
                        |panel| {
                            panel.child(self.select_all_control(
                                usize::MAX,
                                "Select all".into(),
                                0..self.items.len(),
                                cx,
                            ))
                        },
                    );
                // Search is a sibling of the list, so its focused input cannot
                // report the highlighted row as an AccessKit active descendant.
                let search_highlight = active
                    .filter(|_| {
                        self.input
                            .as_ref()
                            .is_some_and(|input| input.focus_handle(cx).is_focused(window))
                    })
                    .map(|i| self.items[i].label.clone());
                let list = div()
                    .id("options")
                    .track_focus(&self.content_focus)
                    .role(Role::ListBox)
                    .aria_label(self.label.clone())
                    .a11y_synthetic_children(move |tree| {
                        if let Some(label) = search_highlight {
                            let mut status = gpui::accesskit::Node::new(Role::Status);
                            status.set_live(gpui::accesskit::Live::Polite);
                            status.set_label(label.as_str());
                            tree.push_child(tree.synthetic_node_id("search-highlight"), status);
                        }
                    })
                    .when(multiple, |d| d.aria_description("Multiple selection"))
                    .max_h(px(232.).min(window.viewport_size().height))
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .when(
                        self.has_more && !self.requested_more && !self.loading,
                        |list| {
                            list.on_scroll(cx.listener(|this, _, window, cx| {
                                if !this.items.is_empty() {
                                    cx.on_next_frame(window, |this, _, cx| {
                                        if -this.scroll.offset().y >= this.scroll.max_offset().y {
                                            this.request_more(cx);
                                        }
                                    });
                                }
                            }))
                        },
                    )
                    .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                    .when(self.listing.is_empty(), |d| {
                        d.child(
                            div()
                                .id("empty")
                                .role(Role::Status)
                                .px_2()
                                .py_1()
                                .child(self.empty.clone()),
                        )
                    })
                    .children(self.listing.iter().copied().enumerate().flat_map(
                        |(position, i)| {
                            let item = &self.items[i];
                            let group_index = self
                                .groups
                                .iter()
                                .position(|group| group.items.contains(&i));
                            let group = group_index
                                .filter(|index| Some(*index) != previous_group)
                                .map(|index| {
                                    let group = &self.groups[index];
                                    div()
                                        .id(("select-group", i))
                                        .role(Role::Heading)
                                        .aria_level(3)
                                        .when(!(multiple && self.show_select_all), |d| {
                                            d.px_2().py_1().child(group.label.clone())
                                        })
                                        .when(multiple && self.show_select_all, |d| {
                                            d.child(self.select_all_control(
                                                i,
                                                format!("Select all in {}", group.label).into(),
                                                group.items.clone(),
                                                cx,
                                            ))
                                        })
                                });
                            previous_group = group_index;
                            let selected = self.selection.is_selected(i);
                            let option = div()
                                .id(("option", i))
                                .debug_selector(move || format!("select-option-{i}"))
                                .role(Role::ListBoxOption)
                                .when_some(self.option_focus.get(i), |row, handle| {
                                    row.track_focus(handle)
                                })
                                .aria_label(item.label.clone())
                                .aria_selected(selected)
                                .aria_position_in_set(position + 1)
                                .aria_size_of_set(visible_count)
                                .flex()
                                .items_center()
                                .justify_between()
                                .rounded_sm()
                                .h(px(32.))
                                .px_2()
                                .when(active == Some(i), |d| {
                                    d.bg(rgb(palette.highlight))
                                        .when(virtual_focus, |row| row.aria_active_descendant())
                                })
                                .when(item.disabled, |d| {
                                    d.opacity(0.45).aria_description("Unavailable")
                                })
                                .when(!item.disabled, |d| {
                                    let picker = cx.weak_entity();
                                    d.cursor_pointer()
                                        .on_hover(cx.listener(
                                            move |this, hovered: &bool, _, cx| {
                                                if *hovered
                                                    && this.open
                                                    && this.highlighted != Some(i)
                                                {
                                                    this.highlighted = Some(i);
                                                    cx.notify();
                                                }
                                            },
                                        ))
                                        .on_click(cx.listener(move |this, event, window, cx| {
                                            if matches!(event, gpui::ClickEvent::Keyboard(_)) {
                                                return;
                                            }
                                            this.choose(
                                                i,
                                                interaction(
                                                    ChangeReason::ItemPress,
                                                    click_source(event),
                                                    Some(PickerInput::Click(event)),
                                                ),
                                                window,
                                                cx,
                                            )
                                        }))
                                        .on_a11y_action(
                                            gpui::AccessibleAction::Click,
                                            move |_, window, cx| {
                                                let _ = picker.update(cx, |this, cx| {
                                                    this.choose(
                                                        i,
                                                        interaction(
                                                            ChangeReason::ItemPress,
                                                            ChangeSource::Virtual,
                                                            None,
                                                        ),
                                                        window,
                                                        cx,
                                                    );
                                                });
                                            },
                                        )
                                })
                                .child(div().truncate().child(item.label.clone()))
                                .when(selected, |row| row.child("✓"));
                            let separator =
                                separator_before(&self.separators, &self.listing, position).then(
                                    || {
                                        div()
                                            .id(("select-separator", i))
                                            .debug_selector(move || format!("select-separator-{i}"))
                                            .h(px(1.))
                                            .bg(rgb(palette.border))
                                    },
                                );
                            separator
                                .into_iter()
                                .chain(group)
                                .chain(std::iter::once(option))
                        },
                    ));
                let panel = panel.child(list);
                if let Some(dialog) = dialog {
                    // A dialog panel is a sibling of the scrolling trigger, so
                    // keyboard events from its options no longer bubble to it.
                    // Sort after any dialog end stop. The scope marks the end
                    // of the controls even when the dialog doesn't trap Tab.
                    let scope = self
                        .panel_scope
                        .clone()
                        .tab_index(isize::MAX)
                        .tab_stop(true);
                    let panel = panel.tab_index(isize::MAX).tab_group().track_focus(&scope);
                    let panel = Self::bind_keys(panel, true, cx)
                        .text_sm()
                        .text_color(rgb(palette.text));
                    dialog.push(anchored_panel(
                        bounds,
                        PanelOwner::Layer(dialog.owner),
                        panel,
                    ));
                    view
                } else {
                    view.child(popup(bounds, panel))
                }
            })
    }
}

impl FormControl for Select {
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

    fn form_values(&self) -> Vec<FormValue> {
        if self.is_disabled() {
            return Vec::new();
        }
        if let Some(saved) = self.restored.values() {
            return saved;
        }
        self.selected_indices()
            .iter()
            .filter_map(|&index| {
                let item = &self.items[index];
                (!item.disabled).then(|| {
                    FormValue::Text(self.metadata.key(&self.items, index).to_owned().into())
                })
            })
            .collect()
    }

    fn violations(&self) -> Vec<Violation> {
        Vec::new()
    }

    fn reset(&mut self, cx: &mut Context<Self>) {
        if self.controlled_value && !self.has_default_value {
            return;
        }
        let initial = Self::resolve_selection(&self.items, &self.metadata, &self.initial);
        self.request_selection(
            interaction(ChangeReason::Reset, ChangeSource::Programmatic, None),
            cx,
            |selection, items| {
                selection.clear();
                for index in initial {
                    selection.toggle(items, index);
                }
            },
        );
    }
}

impl crate::agent::Control for Select {
    fn resolve_choice(&self, value: &serde_json::Value) -> Result<serde_json::Value, String> {
        self.metadata.resolve_choice(value)
    }
    fn name(&self) -> (&str, &str) {
        ("select", &self.label)
    }
    fn inspect(&self) -> crate::agent::State {
        let multiple = self.selection.mode() == SelectionMode::Multiple;
        let mut state = self
            .metadata
            .agent_state(&self.items, self.selected_indices(), !multiple);
        state.properties.insert("open".into(), self.open.into());
        state.properties.insert("multiple".into(), multiple.into());
        state
            .properties
            .insert("disabled".into(), self.is_disabled().into());
        state
            .properties
            .insert("readOnly".into(), self.read_only.into());
        if self.input.is_some() {
            state
                .properties
                .insert("query".into(), self.query.clone().into());
        }
        if self.is_disabled() || self.read_only {
            state.actions.clear();
        } else {
            state.actions.push("clear");
            if multiple {
                state.actions.push("selectAll");
            }
        }
        if !self.is_disabled() {
            state.actions.extend(["open", "close"]);
        }
        state
    }

    fn apply(
        &mut self,
        action: &str,
        args: &[serde_json::Value],
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if self.is_disabled() || (self.read_only && !matches!(action, "open" | "close")) {
            return Err("Select is unavailable for this action".into());
        }
        let why = interaction(ChangeReason::Imperative, ChangeSource::Agent, None);
        let accepted = match (action, args) {
            ("setValue", [serde_json::Value::Null]) | ("clear", []) => {
                self.request_selection(why, cx, |selection, _| selection.clear())
            }
            ("setValue", [value]) if self.selection.mode() == SelectionMode::Multiple => {
                let values = value
                    .as_array()
                    .map_or(std::slice::from_ref(value), Vec::as_slice);
                let indices = values
                    .iter()
                    .map(|item| self.metadata.agent_index(&self.items, item))
                    .collect::<Result<Vec<_>, _>>()?;
                self.request_selection(why, cx, |selection, items| {
                    selection.clear();
                    for index in indices {
                        if !selection.is_selected(index) {
                            selection.toggle(items, index);
                        }
                    }
                })
            }
            ("setValue", [value]) => {
                let value = match value.as_array().map(Vec::as_slice) {
                    Some([]) => return self.apply("clear", &[], cx),
                    Some([value]) => value,
                    Some(_) => return Err("Only one choice is allowed".into()),
                    None => value,
                };
                let index = self.metadata.agent_index(&self.items, value)?;
                self.request_selection(why.clone(), cx, |selection, items| {
                    selection.choose(items, index)
                }) && self.request_open(false, why, cx)
            }
            ("selectAll", []) if self.selection.mode() == SelectionMode::Multiple => {
                self.request_selection(why, cx, Selection::select_all)
            }
            ("open", []) => self.request_open(true, why, cx),
            ("close", []) => self.request_open(false, why, cx),
            _ => return Err("Invalid select action".into()),
        };
        accepted
            .then_some(())
            .ok_or_else(|| "Select change was canceled".into())
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "styled_select")))]
mod tests {
    use super::*;
    use gpui::{TestAppContext, VisualContext};

    #[gpui::test]
    fn agent_chooses_keyed_select_values_and_rejects_disabled_options(cx: &mut TestAppContext) {
        use crate::agent::{Access, Agent, Step};
        use serde_json::json;

        let standard = json!({"id": "standard", "name": "Standard"});
        let express = json!({"id": "express", "name": "Express"});
        let mut unavailable = PickerOption::new("unavailable", "Unavailable");
        unavailable.disabled = true;
        let options = vec![
            ValuedPickerOption::new(
                PickerOption::new("standard", "Standard delivery"),
                standard.clone(),
            ),
            ValuedPickerOption::new(
                PickerOption::new("express", "Express delivery"),
                express.clone(),
            ),
            ValuedPickerOption::new(unavailable, json!({"id": "unavailable"})),
        ];
        let (view, cx) = cx.add_window_view(|window, cx| {
            let mut select = Select::new("Shipping", vec![], None, window, cx);
            select.set_valued_options(options.clone(), cx);
            select
        });
        let agent = cx.update(|_, cx| cx.new(|_| Agent::new(8)));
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
        let step = |action: &str, value| Step {
            target: "Shipping".into(),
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
            view.read_with(cx, |select, _| {
                assert_eq!(select.option_value(select.selected().unwrap()), Some(value));
                assert!(!select.is_open());
            });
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
        view.update(cx, |select, cx| {
            let mut reordered = options;
            reordered.swap(0, 1);
            reordered[1].option.label = "Economy".into();
            reordered[1].value["name"] = json!("Economy");
            select.set_valued_options(reordered, cx);
            assert_eq!(select.selected(), Some(1));
            assert_eq!(select.option_value(1).unwrap()["name"], "Economy");
        });
    }

    #[gpui::test]
    fn agent_preserves_numeric_value_types_and_resolves_labels(cx: &mut TestAppContext) {
        use crate::agent::{Access, Agent, Step};
        use serde_json::json;

        let (view, cx) = cx.add_window_view(|window, cx| {
            let mut select = Select::new("Seats", vec![], None, window, cx);
            let mut sold_out = PickerOption::new("2", "Two seats, sold out");
            sold_out.disabled = true;
            select.set_valued_options(
                vec![
                    ValuedPickerOption::new(PickerOption::new("1", "One seat"), json!(1)),
                    ValuedPickerOption::new(PickerOption::new("02", "Two seats"), json!("02")),
                    ValuedPickerOption::new(sold_out, json!(2)),
                    ValuedPickerOption::new(PickerOption::new("-1", "Negative"), json!(-1)),
                    ValuedPickerOption::new(PickerOption::new("0.25", "Quarter"), json!(0.25)),
                ],
                cx,
            );
            select
        });
        let agent = cx.update(|_, cx| cx.new(|_| Agent::new(8)));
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
                            Step {
                                target: "Seats".into(),
                                action: "setValue".into(),
                                args: vec![json!(input)],
                            },
                            Step {
                                target: "Seats".into(),
                                action: "expect".into(),
                                args: vec![expected.clone()],
                            },
                        ],
                        cx,
                    )
                    .unwrap();
                let selected = view.read(cx).selected().unwrap();
                assert_eq!(view.read(cx).option_value(selected), Some(expected));
            }
        });
    }

    struct SelectWithFinalFocus {
        select: Entity<Select>,
        before: Option<FocusHandle>,
        after: FocusHandle,
    }

    impl Render for SelectWithFinalFocus {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .when_some(self.before.as_ref(), |root, before| {
                    root.child(div().track_focus(before).child("Before"))
                })
                .child(self.select.clone())
                .child(div().track_focus(&self.after).child("After"))
        }
    }

    #[gpui::test]
    fn initial_option_focus_chooses_its_value_and_returns_to_trigger(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|window, cx| {
            Select::new(
                "Fruit",
                ["Apple", "Banana"].map(Item::new).into(),
                Some(1),
                window,
                cx,
            )
            .with_popup_focus(SelectInitialFocus::Option(0), None)
        });
        cx.focus(&view);
        cx.simulate_keystrokes("enter");
        view.update_in(cx, |select, window, _| {
            assert!(select.is_open());
            assert_eq!(select.option_focus.focused(window), Some(0));
        });
        cx.simulate_keystrokes("enter");
        view.update_in(cx, |select, window, _| {
            assert!(!select.is_open());
            assert_eq!(select.selected(), Some(0));
            assert!(select.focus.is_focused(window));
        });
    }

    #[gpui::test]
    fn explicit_trigger_and_content_focus_and_escape(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|window, cx| {
            Select::new(
                "Fruit",
                ["Apple", "Banana"].map(Item::new).into(),
                Some(1),
                window,
                cx,
            )
            .with_popup_focus(SelectInitialFocus::Trigger, None)
        });
        cx.focus(&view);
        cx.simulate_keystrokes("enter");
        view.update_in(cx, |select, window, _| {
            assert!(select.is_open());
            assert!(select.focus.is_focused(window));
            select.initial_focus = SelectInitialFocus::Default;
        });
        cx.simulate_keystrokes("escape enter");
        view.update_in(cx, |select, window, _| {
            assert_eq!(select.option_focus.focused(window), Some(1));
            select.initial_focus = SelectInitialFocus::Content;
        });
        cx.simulate_keystrokes("escape enter");
        view.update_in(cx, |select, window, _| {
            assert!(select.content_focus.is_focused(window));
        });
        cx.simulate_keystrokes("escape");
        view.update_in(cx, |select, window, _| {
            assert!(!select.is_open());
            assert!(select.focus.is_focused(window));
        });
    }

    #[gpui::test]
    fn option_identity_survives_reorder_and_label_changes(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|window, cx| {
            let mut select = Select::new("Fruit", Vec::new(), None, window, cx);
            select.set_options(
                vec![
                    PickerOption::new("apple", "Fruit"),
                    PickerOption::new("banana", "Fruit"),
                ],
                cx,
            );
            assert!(select.restore_keys(&["banana".into()], cx));
            select
        });
        cx.focus(&view);
        cx.simulate_keystrokes("enter");
        view.update_in(cx, |select, window, cx| {
            assert_eq!(select.option_focus.focused(window), Some(1));
            select.set_options(
                vec![
                    PickerOption::new("banana", "Banana"),
                    PickerOption::new("apple", "Apple"),
                ],
                cx,
            );
        });
        cx.simulate_keystrokes("enter");
        view.read_with(cx, |select, _| {
            assert!(!select.is_open());
            assert_eq!(select.selected(), Some(0));
            assert_eq!(select.value().unwrap().label, "Banana");
            assert_eq!(select.form_values(), [FormValue::Text("banana".into())]);
        });
    }

    #[gpui::test]
    fn select_field_disable_preserves_owner_state(cx: &mut TestAppContext) {
        use crate::agent::Control;
        use crate::forms::{Field, FormControl, FormValue};

        let items = || ["Apple", "Banana"].map(Item::new).to_vec();
        let mut mounted_control = None;
        let (field, cx) = cx.add_window_view(|window, cx| {
            let control = cx.new(|cx| Select::new("Fruit", items(), Some(0), window, cx));
            mounted_control = Some(control.clone());
            Field::new("fruit", "Fruit", control, cx)
        });
        let control = mounted_control.unwrap();
        control.update(cx, |control, cx| {
            assert!(control.apply("open", &[], cx).is_ok());
        });
        cx.focus(&control);
        field.update(cx, |field, cx| field.set_disabled(true, cx));
        cx.simulate_keystrokes("enter down enter");
        control.update(cx, |control, cx| {
            assert!(control.form_values().is_empty());
            assert!(control.violations().is_empty());
            assert!(control.inspect().actions.is_empty());
            assert!(control.apply("setValue", &[1.into()], cx).is_err());
            assert!(!control.open);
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
    fn tab_closes_the_popup_and_moves_focus_past_the_trigger(cx: &mut TestAppContext) {
        let (fixture, cx) = cx.add_window_view(|window, cx| {
            let after = cx.focus_handle().tab_stop(true);
            let select =
                cx.new(|cx| Select::new("Fruit", vec![Item::new("Apple")], None, window, cx));
            let before = Some(cx.focus_handle().tab_stop(true));
            SelectWithFinalFocus {
                select,
                before,
                after,
            }
        });
        let select = fixture.read_with(cx, |fixture, _| fixture.select.clone());
        cx.focus(&select);
        cx.simulate_keystrokes("enter tab");
        cx.update(|window, app| {
            let fixture = fixture.read(app);
            assert!(!fixture.select.read(app).is_open());
            assert!(fixture.after.is_focused(window));
        });
        cx.focus(&select);
        cx.simulate_keystrokes("enter shift-tab");
        cx.update(|window, app| {
            let fixture = fixture.read(app);
            assert!(!fixture.select.read(app).is_open());
            assert!(fixture.before.as_ref().unwrap().is_focused(window));
        });
    }

    #[gpui::test]
    fn choosing_moves_focus_to_the_configured_final_target(cx: &mut TestAppContext) {
        let (fixture, cx) = cx.add_window_view(|window, cx| {
            let after = cx.focus_handle().tab_stop(true);
            let select = cx.new(|cx| {
                Select::new(
                    "Fruit",
                    ["Apple", "Banana"].map(Item::new).into(),
                    Some(1),
                    window,
                    cx,
                )
                .with_popup_focus(SelectInitialFocus::Default, Some(after.clone()))
            });
            SelectWithFinalFocus {
                select,
                before: None,
                after,
            }
        });
        let select = fixture.read_with(cx, |fixture, _| fixture.select.clone());
        cx.focus(&select);
        cx.simulate_keystrokes("down enter");
        cx.update(|window, app| {
            let fixture = fixture.read(app);
            assert!(fixture.after.is_focused(window));
            let select = fixture.select.read(app);
            assert!(!select.is_open());
            assert_eq!(select.selected(), Some(1));
        });
    }

    #[gpui::test]
    fn open_and_value_callbacks_run_in_interaction_order(cx: &mut TestAppContext) {
        use std::cell::RefCell;

        let calls = Rc::new(RefCell::new(Vec::new()));
        let opens = calls.clone();
        let values = calls.clone();
        let (view, cx) = cx.add_window_view(move |window, cx| {
            Select::new(
                "Fruit",
                ["Apple", "Banana"].map(Item::new).into(),
                Some(0),
                window,
                cx,
            )
            .with_open_change_handler(false, move |open, details, _| {
                assert_eq!(details.interaction.source, ChangeSource::Keyboard);
                opens
                    .borrow_mut()
                    .push((details.interaction.reason, vec![usize::from(*open)]));
            })
            .with_value_change_handler(false, move |next, details, _| {
                assert!(matches!(
                    details.interaction.event,
                    Some(PickerInput::Key(_))
                ));
                values
                    .borrow_mut()
                    .push((details.interaction.reason, next.clone()));
            })
        });
        cx.focus(&view);
        cx.simulate_keystrokes("down down");
        assert_eq!(*calls.borrow(), [(ChangeReason::TriggerPress, vec![1])]);
        view.read_with(cx, |select, _| assert_eq!(select.selected(), Some(0)));
        cx.simulate_keystrokes("enter");
        assert_eq!(
            *calls.borrow(),
            [
                (ChangeReason::TriggerPress, vec![1]),
                (ChangeReason::ItemPress, vec![1]),
                (ChangeReason::ItemPress, vec![0]),
            ]
        );
        view.read_with(cx, |select, _| {
            assert_eq!(
                select.value().map(|item| item.label.as_str()),
                Some("Banana")
            );
            assert!(!select.is_open());
        });
    }

    #[cfg(debug_assertions)]
    #[gpui::test]
    fn canceled_clear_and_agent_actions_keep_value_and_popup(cx: &mut TestAppContext) {
        use crate::agent::Control;
        use std::cell::RefCell;

        let requests = Rc::new(RefCell::new(Vec::new()));
        let recorded = requests.clone();
        let (view, cx) = cx.add_window_view(move |window, cx| {
            let mut select = Select::new(
                "Fruit",
                ["Apple", "Banana"].map(Item::new).into(),
                Some(1),
                window,
                cx,
            )
            .with_value_change_handler(false, move |value, details, _| {
                recorded.borrow_mut().push((
                    value.clone(),
                    details.interaction.reason,
                    details.interaction.source,
                ));
                details.cancel();
            })
            .with_open_change_handler(false, |_, details, _| details.cancel());
            select.set_clearable(true, cx);
            select
        });
        let clear = cx.debug_bounds("select-clear").unwrap().center();
        cx.simulate_click(clear, gpui::Modifiers::default());
        view.update(cx, |select, cx| {
            assert_eq!(select.selected(), Some(1));
            assert!(select.apply("open", &[], cx).is_err());
            assert!(!select.is_open());
            assert!(select.apply("clear", &[], cx).is_err());
            assert_eq!(select.selected(), Some(1));
        });
        assert_eq!(
            *requests.borrow(),
            [
                (Vec::new(), ChangeReason::ClearPress, ChangeSource::Mouse),
                (Vec::new(), ChangeReason::Imperative, ChangeSource::Agent),
            ]
        );
    }

    #[gpui::test]
    fn immediate_open_prefers_explicit_focus_over_end(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|window, cx| {
            Select::new(
                "Fruit",
                ["Apple", "Banana", "Orange"].map(Item::new).into(),
                Some(1),
                window,
                cx,
            )
            .with_popup_focus(SelectInitialFocus::Option(0), None)
        });
        cx.focus(&view);
        cx.simulate_keystrokes("end");
        assert_eq!(view.read_with(cx, |v, _| v.highlighted()), Some(0));
        cx.simulate_keystrokes("enter");
        assert_eq!(view.read_with(cx, |v, _| v.selected()), Some(0));
    }

    #[gpui::test]
    fn acknowledged_select_preserves_navigation_and_touch_focus(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|window, cx| {
            let mut view = Select::new(
                "Fruit",
                ["Apple", "Banana", "Orange"].map(Item::new).into(),
                Some(1),
                window,
                cx,
            )
            .with_open_change_handler(true, |_, _, _| {});
            view.enable_search("Search", true, window, cx);
            view
        });
        cx.focus(&view);
        cx.simulate_keystrokes("end");
        view.update_in(cx, |view, window, cx| {
            view.set_open(true, window, cx);
            assert_eq!(view.highlighted(), Some(2));
            view.set_open(false, window, cx);
            view.request_open_with_focus(
                true,
                interaction(ChangeReason::TriggerPress, ChangeSource::Touch, None),
                window,
                cx,
            );
            view.set_open(true, window, cx);
            assert!(view.content_focus.is_focused(window));
            view.set_open(false, window, cx);
            view.initial_focus = SelectInitialFocus::Search;
            view.request_open_with_focus(
                true,
                interaction(ChangeReason::TriggerPress, ChangeSource::Touch, None),
                window,
                cx,
            );
            view.set_open(true, window, cx);
            assert!(
                view.input
                    .as_ref()
                    .unwrap()
                    .focus_handle(cx)
                    .is_focused(window)
            );
        });
    }

    #[gpui::test]
    fn controlled_select_waits_for_owner_and_focuses_acknowledged_popup(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|window, cx| {
            let mut select = Select::new(
                "Fruit",
                ["Apple", "Banana"].map(Item::new).into(),
                Some(1),
                window,
                cx,
            )
            .with_popup_focus(SelectInitialFocus::Option(0), None)
            .with_open_change_handler(true, |_, _, _| {})
            .with_value_change_handler(true, |_, _, _| {});
            select.enable_search("Find fruit", true, window, cx);
            select
        });
        cx.focus(&view);
        cx.simulate_keystrokes("end");
        cx.update(|window, app| {
            view.update(app, |select, cx| {
                assert!(!select.is_open());
                assert!(select.focus.is_focused(window));
                select.set_open(true, window, cx);
                assert_eq!(select.highlighted(), Some(0));
                assert_eq!(select.option_focus.focused(window), Some(0));
            })
        });
        cx.simulate_keystrokes("enter");
        cx.update(|window, app| {
            view.update(app, |select, cx| {
                assert!(select.is_open());
                assert_eq!(select.selected(), Some(1));
                select.set_selected_indices(&[0], cx);
                select.set_open(false, window, cx);
                assert_eq!(select.selected(), Some(0));
                assert!(!select.is_open());
                assert!(select.focus.is_focused(window));
            })
        });
    }

    #[gpui::test]
    fn multiple_keyboard_selection_keeps_the_popup_open(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|window, cx| {
            let items = ["Japan", "Germany", "Sweden"].map(Item::new);
            Select::multiple("Countries", items.into(), &[0], window, cx)
        });
        cx.focus(&view);
        cx.simulate_keystrokes("enter down enter");
        view.read_with(cx, |select, _| {
            assert!(select.open);
            assert_eq!(select.selected_indices(), &[0, 1]);
        });
        cx.simulate_keystrokes("enter escape");
        view.read_with(cx, |select, _| {
            assert!(!select.open);
            assert_eq!(select.selected_indices(), &[0]);
        });
    }

    #[gpui::test]
    fn accessibility_reports_popup_focus_and_checkbox_state(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|window, cx| {
            let items = ["Japan", "Germany", "Sweden"].map(Item::new);
            let mut select = Select::multiple("Countries", items.into(), &[0], window, cx);
            select.show_select_all(true, cx);
            select
        });
        cx.focus(&view);
        cx.simulate_accessibility_activation();
        cx.simulate_keystrokes("enter down");
        let tree = cx.update(|window, _| window.debug_a11y_tree_json().unwrap());
        let focused = tree
            .split_once("\"gpui_focus\": \"")
            .unwrap_or_else(|| panic!("{tree}"))
            .1
            .split('"')
            .next()
            .unwrap();
        let row = tree.split_once(&format!("\"{focused}\": {{")).unwrap().1;
        assert!(
            row.split_once('}')
                .unwrap()
                .0
                .contains("\"label\": \"Germany\""),
            "{tree}"
        );
        assert!(tree.contains("\"toggled\": \"Mixed\""), "{tree}");
    }

    #[gpui::test]
    fn filtered_rows_report_the_size_and_position_of_the_visible_set(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|window, cx| {
            let items = ["Apple", "Banana", "Cherry"].map(Item::new);
            let mut select = Select::new("Fruit", items.into(), None, window, cx);
            select.enable_search("Search fruit", true, window, cx);
            select
        });
        cx.focus(&view);
        cx.simulate_accessibility_activation();
        cx.simulate_keystrokes("enter b");
        let tree = cx.update(|window, _| window.debug_a11y_tree_json().unwrap());
        assert!(!tree.contains("\"label\": \"Apple\""), "{tree}");
        let banana = tree.split_once("\"label\": \"Banana\"").unwrap().1;
        let row = banana.split_once('}').unwrap().0;
        assert!(row.contains("\"position_in_set\": 1"), "{tree}");
        assert!(row.contains("\"size_of_set\": 1"), "{tree}");
    }

    #[gpui::test]
    fn select_all_is_mixed_and_unavailable_when_over_the_limit(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|window, cx| {
            let items = ["Apple", "Banana", "Cherry"].map(Item::new);
            let mut select = Select::multiple("Fruit", items.into(), &[1], window, cx);
            select.show_select_all(true, cx);
            select.set_max_selected(Some(2), cx);
            select
        });
        cx.focus(&view);
        cx.simulate_accessibility_activation();
        cx.simulate_keystrokes("enter");
        let tree = cx.update(|window, _| window.debug_a11y_tree_json().unwrap());
        let checkbox = tree.split_once("\"label\": \"Select all\"").unwrap().1;
        assert!(
            checkbox
                .split_once('}')
                .unwrap()
                .0
                .contains("\"toggled\": \"Mixed\""),
            "{tree}"
        );
        assert!(
            !checkbox
                .split_once('}')
                .unwrap()
                .0
                .contains("\"on_action\""),
            "{tree}"
        );
        cx.simulate_keystrokes("ctrl-a");
        view.read_with(cx, |select, _| assert_eq!(select.selected_indices(), &[1]));
        view.update(cx, |select, cx| select.set_max_selected(Some(3), cx));
        cx.simulate_keystrokes("ctrl-a");
        view.read_with(cx, |select, _| {
            assert_eq!(select.selected_indices(), &[1, 0, 2])
        });
    }

    #[gpui::test]
    fn filter_changes_rehighlight_the_first_enabled_match(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|window, cx| {
            let mut items = ["Apricot", "Apple", "Banana", "Grape"].map(Item::new);
            items[0].disabled = true;
            let mut select = Select::new("Fruit", items.into(), Some(3), window, cx);
            select.enable_search("Search fruit", true, window, cx);
            select
        });
        cx.focus(&view);
        cx.simulate_keystrokes("enter a");
        view.read_with(cx, |select, _| {
            assert_eq!(select.visible_indices(), [0, 1, 2, 3]);
            assert_eq!(select.highlighted(), Some(1));
            assert_eq!(select.selected(), Some(3));
        });
        cx.simulate_keystrokes("n");
        view.read_with(cx, |select, _| {
            assert_eq!(select.visible_indices(), [2]);
            assert_eq!(select.highlighted(), Some(2));
        });
        cx.simulate_keystrokes("backspace backspace p");
        view.read_with(cx, |select, _| {
            assert_eq!(select.visible_indices(), [0, 1, 3]);
            assert_eq!(select.highlighted(), Some(1));
        });
    }

    #[gpui::test]
    fn searchable_select_keeps_focus_and_commits_only_on_enter(cx: &mut TestAppContext) {
        let mut disabled = PickerOption::new("mills", "New York Mills");
        disabled.disabled = true;
        let mut options = vec![
            PickerOption::new("paris", "Paris"),
            disabled,
            PickerOption::new("city", "New York City"),
            PickerOption::new("harbor", "New York Harbor"),
            PickerOption::new("state", "New York State"),
        ];
        let (view, cx) = cx.add_window_view(|window, cx| {
            let mut select = Select::new("Destination", Vec::new(), None, window, cx);
            select.set_options(options.clone(), cx);
            select.set_selected(Some(0), cx);
            select.enable_search("Search destinations", true, window, cx);
            select
        });
        let mut changes = cx.events::<SelectionChanged, _>(&view);
        let assert_search = |cx: &mut gpui::VisualTestContext,
                             query: &str,
                             visible: &[usize],
                             highlight: Option<&str>,
                             choice: &str| {
            cx.update(|window, app| {
                let select = view.read(app);
                let input = select.input.as_ref().unwrap();
                let key = |i| select.option_key(i).unwrap();
                assert!(select.is_open());
                assert!(input.focus_handle(app).is_focused(window));
                assert_eq!(select.query(), query);
                assert_eq!(select.visible_indices(), visible);
                assert_eq!(select.highlighted().map(key), highlight);
                assert_eq!(select.selected().map(key), Some(choice));
            });
        };
        cx.focus(&view);
        cx.simulate_keystrokes("enter n e w space y o r k");
        assert_search(cx, "new york", &[1, 2, 3, 4], Some("city"), "paris");
        cx.simulate_keystrokes("z");
        assert_search(cx, "new yorkz", &[], None, "paris");
        cx.simulate_keystrokes("backspace");
        assert_search(cx, "new york", &[1, 2, 3, 4], Some("city"), "paris");
        assert!(changes.try_recv().is_err());

        options.swap(2, 3);
        options[3].label = "New York City Center".into();
        view.update_in(cx, |select, _, cx| select.set_options(options.clone(), cx));
        assert_search(cx, "new york", &[1, 2, 3, 4], Some("city"), "paris");
        view.read_with(cx, |select, _| {
            assert_eq!(select.highlighted(), Some(3));
            assert_eq!(select.option_label("city"), Some("New York City Center"));
        });

        options.remove(3);
        view.update_in(cx, |select, _, cx| select.set_options(options, cx));
        assert_search(cx, "new york", &[1, 2, 3], Some("harbor"), "paris");
        view.read_with(cx, |select, _| {
            assert_eq!(select.option_key(3), Some("state"));
        });
        assert!(changes.try_recv().is_err());

        let assert_closed = |cx: &mut gpui::VisualTestContext| {
            cx.update(|window, app| {
                let select = view.read(app);
                assert!(!select.is_open());
                assert!(select.focus_handle(app).is_focused(window));
                assert_eq!(select.highlighted(), None);
                assert_eq!(
                    select.selected().and_then(|i| select.option_key(i)),
                    Some("harbor")
                );
            });
        };
        cx.simulate_keystrokes("enter");
        assert_closed(cx);
        assert_eq!(changes.try_recv().unwrap(), SelectionChanged(Some(2)));
        assert!(changes.try_recv().is_err());

        cx.simulate_keystrokes("enter up");
        assert_search(cx, "", &[0, 1, 2, 3], Some("paris"), "harbor");
        cx.simulate_keystrokes("escape");
        assert_closed(cx);
        assert!(changes.try_recv().is_err());
    }

    #[gpui::test]
    fn search_keeps_input_focus_and_handles_empty_results(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|window, cx| {
            let items = ["Japan", "Germany", "Sweden"].map(Item::new);
            let mut select = Select::new("Country", items.into(), None, window, cx);
            select.enable_search("Search countries", true, window, cx);
            select
        });
        cx.focus(&view);
        cx.simulate_keystrokes("enter z");
        view.read_with(cx, |select, _| {
            assert!(select.open);
            assert_eq!(select.query(), "z");
            assert_eq!(select.highlighted(), None);
        });
        cx.simulate_keystrokes("backspace s down enter");
        view.read_with(cx, |select, _| {
            assert!(!select.open);
            assert_eq!(select.query(), "");
            assert_eq!(select.selected(), Some(2));
        });
    }

    #[gpui::test]
    fn group_select_all_and_replacement_preserve_enabled_choices(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|window, cx| {
            let mut items = ["Ada", "Grace", "Lin"].map(Item::new);
            items[1].disabled = true;
            Select::multiple("People", items.into(), &[2], window, cx)
        });
        cx.update(|_, cx| {
            view.update(cx, |select, cx| {
                select.toggle_all(0..2, cx);
                assert_eq!(select.selected_indices(), &[2, 0]);
                select.toggle_all(0..2, cx);
                assert_eq!(select.selected_indices(), &[2]);
                select.set_items(["Lin", "Ada"].map(Item::new).into(), cx);
                assert_eq!(select.selected_indices(), &[0]);
                select.set_read_only(true, cx);
                select.toggle_all(0..2, cx);
                assert_eq!(select.selected_indices(), &[0]);
            })
        });
    }

    #[cfg(debug_assertions)]
    #[gpui::test]
    fn group_toggle_limits_changes_to_enabled_search_matches(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|window, cx| {
            let mut items = ["Apple", "Banana", "Orange", "Mango", "Berry"].map(Item::new);
            items[3].disabled = true;
            let mut select = Select::multiple("Fruit", items.into(), &[0], window, cx);
            select.enable_search("Search fruit", true, window, cx);
            select.show_select_all(true, cx);
            select.set_groups(
                vec![
                    OptionGroup {
                        label: "Tropical".into(),
                        items: 1..4,
                    },
                    OptionGroup {
                        label: "Berries".into(),
                        items: 4..5,
                    },
                ],
                cx,
            );
            select
        });
        cx.focus(&view);
        cx.simulate_keystrokes("enter a n");
        assert!(cx.debug_bounds("select-all-4").is_none());
        assert!(cx.debug_bounds("select-option-0").is_none());
        let group = cx.debug_bounds("select-all-1").unwrap().center();
        cx.simulate_click(group, gpui::Modifiers::default());
        view.read_with(cx, |select, _| {
            assert_eq!(select.selected_indices(), &[0, 1, 2])
        });
        cx.simulate_click(group, gpui::Modifiers::default());
        view.read_with(cx, |select, _| assert_eq!(select.selected_indices(), &[0]));
    }

    #[gpui::test]
    fn keyboard_open_and_navigation_commit_only_on_enter(cx: &mut TestAppContext) {
        use std::{cell::RefCell, rc::Rc};

        let (view, cx) = cx.add_window_view(|window, cx| {
            let mut items = ["Alpha", "Beta", "Gamma", "Delta"].map(Item::new);
            items[1].disabled = true;
            Select::new("Letters", items.into(), Some(0), window, cx)
        });
        let changes = Rc::new(RefCell::new(Vec::new()));
        let recorded = changes.clone();
        cx.update(|_, app| {
            app.subscribe(&view, move |_, event: &SelectValuesChanged, _| {
                recorded.borrow_mut().push(event.0.clone());
            })
            .detach();
        });
        cx.focus(&view);
        cx.simulate_keystrokes("down");
        view.read_with(cx, |select, _| assert_eq!(select.highlighted(), Some(0)));
        cx.simulate_keystrokes("down");
        cx.update(|window, app| {
            let select = view.read(app);
            assert_eq!(select.highlighted(), Some(2));
            assert_eq!(select.option_focus.focused(window), Some(2));
        });
        cx.simulate_keystrokes("end home g");
        view.read_with(cx, |select, _| assert_eq!(select.highlighted(), Some(2)));
        cx.simulate_keystrokes("escape");
        view.read_with(cx, |select, _| {
            assert!(!select.open);
            assert_eq!(select.selected(), Some(0));
        });
        assert!(changes.borrow().is_empty());
        cx.simulate_keystrokes("down down enter");
        cx.update(|window, app| {
            let select = view.read(app);
            assert!(!select.open);
            assert_eq!(select.highlighted(), None);
            assert_eq!(select.selected(), Some(2));
            assert!(select.focus.is_focused(window));
        });
        assert_eq!(*changes.borrow(), [vec![2]]);
    }

    #[gpui::test]
    fn page_keys_move_to_the_first_and_last_enabled_options(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|window, cx| {
            let mut items: Vec<_> = (0..30).map(|i| Item::new(i.to_string())).collect();
            items[29].disabled = true;
            Select::new("Numbers", items, Some(0), window, cx)
        });
        cx.focus(&view);
        for (keys, expected) in [
            ("down pagedown", 28),
            ("pagedown", 28),
            ("pageup", 0),
            ("pageup", 0),
        ] {
            cx.simulate_keystrokes(keys);
            view.read_with(cx, |select, _| {
                assert_eq!(select.highlighted(), Some(expected))
            });
        }
    }

    #[gpui::test]
    fn command_arrows_move_to_the_edges_and_request_one_page(cx: &mut TestAppContext) {
        use std::{cell::RefCell, rc::Rc};

        let (view, cx) = cx.add_window_view(|window, cx| {
            let items = ["Apple", "Banana", "Cherry", "Date"].map(Item::new);
            let mut select = Select::new("Fruit", items.into(), None, window, cx);
            select.set_has_more(true, cx);
            select
        });
        let requests = Rc::new(RefCell::new(Vec::new()));
        let recorded = requests.clone();
        cx.update(|_, app| {
            app.subscribe(&view, move |_, event: &SelectLoadMore, _| {
                recorded.borrow_mut().push(event.0.clone());
            })
            .detach();
        });
        cx.focus(&view);
        cx.simulate_keystrokes("down");
        view.read_with(cx, |select, _| assert_eq!(select.highlighted(), Some(0)));
        assert!(requests.borrow().is_empty());
        cx.simulate_keystrokes("cmd-down cmd-down");
        view.read_with(cx, |select, _| assert_eq!(select.highlighted(), Some(3)));
        assert_eq!(*requests.borrow(), [String::new()]);
        cx.simulate_keystrokes("cmd-up");
        view.read_with(cx, |select, _| assert_eq!(select.highlighted(), Some(0)));
    }

    #[gpui::test]
    fn accent_insensitive_search_highlights_late_enabled_items(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|window, cx| {
            let mut select = Select::new("Fruit", Vec::new(), None, window, cx);
            select.enable_search("Search fruit", true, window, cx);
            select
        });
        cx.focus(&view);
        cx.simulate_keystrokes("enter e c l a i r enter");
        view.read_with(cx, |select, _| {
            assert_eq!(select.query(), "eclair");
            assert_eq!(select.highlighted(), None);
            assert_eq!(select.selected(), None);
        });
        cx.update(|_, app| {
            view.update(app, |select, cx| {
                let mut items = ["Apple", "Éclair", "Éclair tart"].map(Item::new);
                items[1].disabled = true;
                select.set_items(items.into(), cx);
            });
        });
        view.read_with(cx, |select, _| {
            assert_eq!(select.highlighted(), Some(2));
            assert_eq!(select.selected(), None);
        });
        cx.simulate_keystrokes("enter");
        view.read_with(cx, |select, _| assert_eq!(select.selected(), Some(2)));
    }

    #[gpui::test]
    fn end_requests_each_page_once_and_retries_failed_loads(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|window, cx| {
            let mut items = ["Apple", "Unavailable"].map(Item::new);
            items[1].disabled = true;
            let mut select = Select::new("Fruit", items.into(), None, window, cx);
            select.set_has_more(true, cx);
            select
        });
        let requests = Rc::new(Cell::new(0));
        let seen = requests.clone();
        cx.update(|_, app| {
            app.subscribe(&view, move |_, _: &SelectLoadMore, _| {
                seen.set(seen.get() + 1)
            })
            .detach();
        });
        cx.focus(&view);
        cx.simulate_keystrokes("enter end end");
        view.read_with(cx, |select, _| assert_eq!(select.highlighted(), Some(0)));
        assert_eq!(requests.get(), 1);
        view.update(cx, |select, cx| {
            select.set_loading(true, cx);
            let mut items = ["Apple", "Banana", "Unavailable"].map(Item::new);
            items[2].disabled = true;
            select.set_items(items.into(), cx);
        });
        cx.simulate_keystrokes("end");
        assert_eq!(requests.get(), 1);
        view.update(cx, |select, cx| select.set_loading(false, cx));
        cx.simulate_keystrokes("end end");
        assert_eq!(requests.get(), 2);
        view.update(cx, |select, cx| select.load_more_failed(cx));
        cx.simulate_keystrokes("end");
        assert_eq!(requests.get(), 3);
    }

    #[gpui::test]
    fn restored_keys_reserve_selection_capacity_until_they_load(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|window, cx| {
            Select::multiple("Fruit", vec![Item::new("Apple")], &[], window, cx)
        });
        view.update(cx, |s, cx| {
            s.set_max_selected(Some(1), cx);
            s.show_select_all(true, cx);
            assert!(s.restore_keys(&["Banana".into()], cx));
        });
        cx.focus(&view);
        cx.simulate_keystrokes("enter home enter ctrl-a");
        view.update(cx, |s, cx| {
            assert_eq!(s.form_values(), [FormValue::Text("Banana".into())]);
            s.set_items(["Apple", "Banana"].map(Item::new).into(), cx);
            assert_eq!(s.selected_indices(), &[1]);
        });
    }

    #[gpui::test]
    fn late_select_restore_uses_first_key_and_reset_clears_pending_keys(cx: &mut TestAppContext) {
        let (view, cx) =
            cx.add_window_view(|window, cx| Select::new("Fruit", Vec::new(), None, window, cx));
        view.update(cx, |select, cx| {
            assert!(select.restore_keys(&["Banana".into(), "Apple".into()], cx));
            assert_eq!(select.form_values(), [FormValue::Text("Banana".into())]);
            select.set_items(vec![Item::new("Apple")], cx);
            assert_eq!(select.selected(), None);
            select.set_items(["Apple", "Banana"].map(Item::new).into(), cx);
            assert_eq!(select.value().unwrap().label, "Banana");
            assert!(select.restore_keys(&["Cherry".into()], cx));
            select.reset(cx);
            select.set_items(vec![Item::new("Cherry")], cx);
            assert!(select.form_values().is_empty());
        });
    }

    #[gpui::test]
    fn canceled_restore_does_not_select_a_late_item(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|window, cx| {
            Select::new("Fruit", Vec::new(), None, window, cx).with_value_change_handler(
                false,
                |_, details, _| {
                    assert_eq!(details.interaction.reason, ChangeReason::Restore);
                    details.cancel();
                },
            )
        });
        view.update(cx, |select, cx| {
            assert!(!select.restore_keys(&["Cherry".into()], cx));
            select.set_items(vec![Item::new("Cherry")], cx);
            assert!(select.form_values().is_empty());
            assert_eq!(select.selected(), None);
        });
    }

    #[test]
    fn emacs_arrows_map_only_on_macos_with_control_alone() {
        let control = gpui::Modifiers {
            control: true,
            ..Default::default()
        };
        assert_eq!(list_arrow("n", control, true), ("down", true));
        assert_eq!(list_arrow("p", control, true), ("up", true));
        assert_eq!(list_arrow("n", control, false), ("n", false));
        assert_eq!(
            list_arrow("n", gpui::Modifiers::default(), true),
            ("n", false)
        );
        assert_eq!(
            list_arrow(
                "n",
                gpui::Modifiers {
                    shift: true,
                    ..control
                },
                true
            ),
            ("n", false)
        );
        assert_eq!(
            list_arrow(
                "n",
                gpui::Modifiers {
                    alt: true,
                    ..control
                },
                true
            ),
            ("n", false)
        );
    }

    #[gpui::test]
    fn apple_control_arrows_only_navigate_with_control_alone(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|window, cx| {
            let items = ["Apple", "Banana", "Cherry"].map(Item::new);
            Select::new("Fruit", items.into(), None, window, cx)
        });
        cx.focus(&view);
        cx.simulate_keystrokes("ctrl-shift-n ctrl-alt-n ctrl-cmd-n n");
        view.read_with(cx, |select, _| assert!(!select.is_open()));
        cx.simulate_keystrokes("ctrl-n");
        let mac = view.read_with(cx, |select, app| {
            let mac = app.platform_info().is_mac();
            assert_eq!(select.is_open(), mac);
            mac
        });
        if mac {
            cx.simulate_keystrokes("ctrl-n");
            view.read_with(cx, |select, _| assert_eq!(select.highlighted(), Some(1)));
            cx.simulate_keystrokes("ctrl-p");
            view.read_with(cx, |select, _| assert_eq!(select.highlighted(), Some(0)));
        }
    }

    #[gpui::test]
    fn form_reset_restores_default_after_reorder_and_disable(cx: &mut TestAppContext) {
        use crate::agent::Control;
        let (view, cx) = cx.add_window_view(|window, cx| {
            Select::new(
                "Choice",
                ["A", "B"].map(Item::new).into(),
                Some(1),
                window,
                cx,
            )
        });
        view.update(cx, |view, cx| {
            view.set_items(["B", "A"].map(Item::new).into(), cx);
            view.apply("setValue", &[1.into()], cx).unwrap();
            view.set_read_only(true, cx);
            assert_eq!(view.form_values(), [FormValue::Text("A".into())]);
            assert!(view.apply("clear", &[], cx).is_err());
            view.set_disabled(true, cx);
            assert!(view.inspect().actions.is_empty());
            assert!(view.form_values().is_empty());
            view.reset(cx);
            view.set_disabled(false, cx);
            assert_eq!(view.form_values(), [FormValue::Text("B".into())]);
            view.set_read_only(false, cx);
            assert!(view.inspect().actions.contains(&"setValue"));
        });
    }
}
