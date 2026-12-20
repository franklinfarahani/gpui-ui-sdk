//! Upstream: `listbox` in `@ui-sdk/core`,
//! `packages/core/src/components/listbox/listbox-root.ts`.
//!
//! Not ported yet. [`ListBox`] is an older GPUI view, not upstream's parts.
//! It selects by item index, where upstream's value is an item's value, or a
//! list of them with `multiple`.
//!
//! ```
//! # use gpui::AppContext as _;
//! # use gpui_ui_sdk::{ListBox, navigation::{Item, SelectionMode}};
//! # let mut cx = gpui::TestAppContext::single();
//! # let items = vec![Item::new("Apple"), Item::new("Pear")];
//! let fruit = cx.new(|cx| ListBox::new("Fruit", items, SelectionMode::Single, cx));
//! ```
//!
//! Scrollable listbox with roving focus and selection by item index.

use crate::forms::{FormControl, FormValue, Violation};
use crate::kernel::{ChangeDetails, ChangeReason, ChangeSource};
use crate::navigation::{GridNavigation, Item, NavigationKey, Selection, SelectionMode};
use crate::styled_select::{
    OptionFocus, OptionGroup, OptionMetadata, PickerChangeHandler, PickerFilter, PickerInput,
    PickerInteraction, RestoredKeys, Select, approved, click_source, interaction, list_arrow,
    list_destination, separator_before, valid_groups,
};
use crate::text::Typeahead;
use gpui::{
    AccessibleAction, App, Context, EventEmitter, FocusHandle, Focusable, KeyDownEvent, Modifiers,
    Role, ScrollHandle, SharedString, Window, div, prelude::*, px, rgb,
};
use web_time::Instant;

/// The selected indices, in selection order, after a change.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ListChanged(pub Vec<usize>);

/// A scrollable list with independent focus and selection.
pub struct ListBox {
    label: SharedString,
    items: Vec<Item>,
    metadata: OptionMetadata,
    listing: Vec<usize>,
    filter: PickerFilter,
    query: String,
    selection: Selection,
    initial: Vec<(String, usize)>,
    restored: RestoredKeys,
    has_default_value: bool,
    controlled_value: bool,
    pending_selection: Option<Selection>,
    on_value_change: Option<PickerChangeHandler<Vec<usize>>>,
    current: Option<usize>,
    automatic: bool,
    arrow_wrap: bool,
    deselectable: bool,
    owner_disabled: bool,
    field_disabled: bool,
    read_only: bool,
    groups: Vec<OptionGroup>,
    separators: Vec<usize>,
    skip_disabled: bool,
    empty: SharedString,
    search: Typeahead,
    epoch: Instant,
    focus: FocusHandle,
    option_focus: OptionFocus,
    virtual_focus: bool,
    scroll: ScrollHandle,
}

impl std::fmt::Debug for ListBox {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ListBox")
            .field("label", &self.label)
            .field("items", &self.items)
            .field("metadata", &self.metadata)
            .field("listing", &self.listing)
            .field("filter", &self.filter)
            .field("query", &self.query)
            .field("selection", &self.selection)
            .field("initial", &self.initial)
            .field("restored", &self.restored)
            .field("has_default_value", &self.has_default_value)
            .field("controlled_value", &self.controlled_value)
            .field("pending_selection", &self.pending_selection)
            .field("current", &self.current)
            .field("automatic", &self.automatic)
            .field("arrow_wrap", &self.arrow_wrap)
            .field("deselectable", &self.deselectable)
            .field("owner_disabled", &self.owner_disabled)
            .field("field_disabled", &self.field_disabled)
            .field("read_only", &self.read_only)
            .field("groups", &self.groups)
            .field("separators", &self.separators)
            .field("skip_disabled", &self.skip_disabled)
            .field("empty", &self.empty)
            .field("search", &self.search)
            .field("epoch", &self.epoch)
            .field("focus", &self.focus)
            .field("option_focus", &self.option_focus)
            .field("virtual_focus", &self.virtual_focus)
            .field("scroll", &self.scroll)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<ListChanged> for ListBox {}

impl Focusable for ListBox {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl ListBox {
    /// Starts with no selection and the first enabled row focused.
    pub fn new(
        label: impl Into<SharedString>,
        items: Vec<Item>,
        mode: SelectionMode,
        cx: &mut Context<Self>,
    ) -> Self {
        let current = GridNavigation::new(1).tab_stop(&items, None);
        Self {
            label: label.into(),
            listing: (0..items.len()).collect(),
            items,
            metadata: OptionMetadata::default(),
            filter: PickerFilter::Contains,
            query: String::new(),
            selection: Selection::new(mode),
            initial: Vec::new(),
            restored: RestoredKeys::default(),
            has_default_value: false,
            controlled_value: false,
            pending_selection: None,
            on_value_change: None,
            current,
            automatic: mode == SelectionMode::Single,
            arrow_wrap: true,
            deselectable: false,
            owner_disabled: false,
            field_disabled: false,
            read_only: false,
            groups: Vec::new(),
            separators: Vec::new(),
            skip_disabled: true,
            empty: "No options".into(),
            search: Typeahead::default(),
            epoch: Instant::now(),
            focus: cx.focus_handle().tab_stop(true),
            option_focus: OptionFocus::default(),
            virtual_focus: false,
            scroll: ScrollHandle::new(),
        }
    }

    /// Starts with the supplied enabled choices and restores them on form reset.
    #[must_use]
    pub fn with_default_selection(mut self, indices: &[usize]) -> Self {
        for &index in indices {
            if !self.selection.is_selected(index) {
                self.selection.toggle(&self.items, index);
            }
        }
        self.has_default_value = true;
        self.initial = Select::selection_identity(&self.items, &self.metadata, self.selected());
        self.current =
            GridNavigation::new(1).tab_stop(&self.items, self.selected().first().copied());
        self
    }

    /// Intercepts proposed changes. In controlled mode, the owner applies accepted values.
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

    /// Applies the owner's selected indices without submitting a change request.
    pub fn set_selected_indices(&mut self, indices: &[usize], cx: &mut Context<Self>) {
        self.restored = RestoredKeys::default();
        let mut next = self.selection.clone();
        Self::replace_selection(&mut next, &self.items, indices);
        if let Some(proposal) = self.pending_selection.take()
            && proposal.selected() == next.selected()
        {
            next = proposal;
        }
        self.apply_selection(next, cx);
    }

    fn replace_selection(selection: &mut Selection, items: &[Item], indices: &[usize]) {
        selection.clear();
        for &index in indices {
            if !selection.is_selected(index) {
                selection.toggle(items, index);
            }
        }
    }

    /// Returns selected indices in selection order.
    #[must_use]
    pub fn selected(&self) -> &[usize] {
        self.selection.selected()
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
            self.pending_selection = None;
            self.restored = restored;
            self.apply_selection(next, cx);
        }
        true
    }

    /// Replaces options, preserving enabled selections and focus by label occurrence.
    /// Group ranges are cleared because they index the previous collection.
    pub fn set_items(&mut self, items: Vec<Item>, cx: &mut Context<Self>) {
        self.replace_items(items, OptionMetadata::default(), cx);
    }

    /// Replaces options, retaining selections by key even if their labels change.
    pub fn set_options(
        &mut self,
        options: Vec<crate::styled_select::PickerOption>,
        cx: &mut Context<Self>,
    ) {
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

    /// Returns the focus handle for a visible, enabled option in real focus mode.
    #[must_use]
    pub fn option_focus_handle(&self, index: usize) -> Option<&FocusHandle> {
        if self.virtual_focus || self.is_disabled() || !self.listing.contains(&index) {
            return None;
        }
        self.option_focus.get(index)
    }

    /// Returns the key at an original option index.
    #[must_use]
    pub fn option_key(&self, index: usize) -> Option<&str> {
        self.items
            .get(index)
            .map(|_| self.metadata.key(&self.items, index))
    }

    /// Keeps keyboard focus on the list while moving the active descendant.
    pub fn set_virtual_focus(&mut self, virtual_focus: bool, cx: &mut Context<Self>) {
        self.virtual_focus = virtual_focus;
        cx.notify();
    }

    /// Configures matching and ranking.
    pub fn set_filter(&mut self, filter: PickerFilter, cx: &mut Context<Self>) {
        self.filter = filter;
        self.refresh_listing();
        cx.notify();
    }

    /// Filters options using the supplied text.
    pub fn set_query(&mut self, query: impl Into<String>, cx: &mut Context<Self>) {
        self.query = query.into();
        self.search.reset();
        self.refresh_listing();
        cx.notify();
    }

    /// Original indices of the visible options, in display order.
    #[must_use]
    pub fn visible_indices(&self) -> &[usize] {
        &self.listing
    }

    fn refresh_listing(&mut self) {
        self.listing = self
            .metadata
            .listing(&self.items, &self.groups, &self.query, &self.filter);
        self.current = self.current.filter(|i| {
            self.listing.contains(i) && (!self.skip_disabled || !self.items[*i].disabled)
        });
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
        let chosen: Vec<_> = self.selected().iter().filter_map(|&i| remap[i]).collect();
        let current = self.current.and_then(|i| remap[i]);
        self.items = items;
        self.pending_selection = None;
        self.groups.clear();
        self.search.reset();
        self.current = current;
        self.refresh_listing();
        self.current = self.current.or_else(|| {
            self.listing
                .iter()
                .copied()
                .find(|&i| !self.skip_disabled || !self.items[i].disabled)
        });
        if self.restored.is_pending() {
            let next = self
                .restored
                .reconcile(&self.items, &self.metadata, self.selection.mode());
            self.apply_selection(next, cx);
        } else {
            self.set_selected_indices(&chosen, cx);
        }
        if let Some(index) = self.current {
            self.scroll.scroll_to_item(index);
        }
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
        self.search.reset();
        cx.notify();
    }

    /// Sets the message shown when the collection is empty.
    pub fn set_empty_message(&mut self, message: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.empty = message.into();
        cx.notify();
    }

    /// Removes the list from keyboard navigation and disables user and agent actions.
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
        self.search.reset();
        self.focus = self.focus.clone().tab_stop(!disabled);
        cx.notify();
    }

    /// Allows navigation while preventing user and agent value changes.
    pub fn set_read_only(&mut self, read_only: bool, cx: &mut Context<Self>) {
        self.read_only = read_only;
        cx.notify();
    }

    /// Controls whether keyboard navigation commits the highlighted option.
    pub fn set_automatic_activation(&mut self, automatic: bool) {
        self.automatic = automatic;
    }

    /// Enables arrow wrapping. Shift ranges and page keys stop at the ends.
    pub fn set_arrow_wrap(&mut self, wrap: bool) {
        self.arrow_wrap = wrap;
    }

    /// Allows pressing the selected option to clear a single selection.
    pub fn set_deselectable(&mut self, deselectable: bool) {
        self.deselectable = deselectable;
    }

    /// Selects all enabled choices in multiple mode.
    pub fn select_all(&mut self, cx: &mut Context<Self>) {
        self.request_selection(
            interaction(ChangeReason::Imperative, ChangeSource::Programmatic, None),
            cx,
            Selection::select_all,
        );
    }

    /// Clears the committed selection without moving virtual focus.
    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.request_selection(
            interaction(ChangeReason::Imperative, ChangeSource::Programmatic, None),
            cx,
            |selection, _| selection.clear(),
        );
    }

    fn move_focus(&mut self, index: usize, cx: &mut Context<Self>) {
        if self.current != Some(index) {
            self.current = Some(index);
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
    }

    fn request_selection(
        &mut self,
        why: PickerInteraction<'_>,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut Selection, &[Item]),
    ) -> bool {
        if why.reason != ChangeReason::Reset && (self.is_disabled() || self.read_only) {
            return false;
        }
        let reason = why.reason;
        let mut next = self.selection.clone();
        change(&mut next, &self.items);
        let changed = next.selected() != self.selected();
        if changed
            && !approved(
                self.on_value_change.as_ref(),
                &next.selected().to_vec(),
                why,
                cx,
            )
        {
            return false;
        }
        if self.controlled_value && changed {
            self.pending_selection = Some(next);
        } else {
            self.restored
                .update(&self.items, &self.metadata, &next, reason);
            self.apply_selection(next, cx);
        }
        true
    }

    fn apply_selection(&mut self, next: Selection, cx: &mut Context<Self>) {
        let changed = self.selected() != next.selected();
        self.selection = next;
        if changed {
            cx.emit(ListChanged(self.selected().to_vec()));
            cx.notify();
        }
    }

    fn activate(
        &mut self,
        index: usize,
        modifiers: Modifiers,
        range_start: Option<usize>,
        why: PickerInteraction<'_>,
        cx: &mut Context<Self>,
    ) {
        if self.is_disabled() || self.items.get(index).is_none_or(|item| item.disabled) {
            return;
        }
        let shortcut = modifiers.control || modifiers.platform;
        self.search.reset();
        self.move_focus(index, cx);
        if self.read_only {
            return;
        }
        let (automatic, deselectable) = (self.automatic, self.deselectable);
        let direct_press = matches!(why.source, ChangeSource::Touch | ChangeSource::Virtual);
        let order = modifiers.shift.then(|| self.listing.clone());
        self.request_selection(why, cx, |selection, items| {
            if selection.mode() == SelectionMode::Single {
                if deselectable && selection.is_selected(index) {
                    selection.clear();
                } else {
                    selection.choose(items, index);
                }
            } else if let Some(order) = order {
                selection.extend_visible(items, &order, index, range_start, !automatic || shortcut);
            } else if !automatic || shortcut || direct_press {
                selection.toggle(items, index);
            } else {
                selection.choose(items, index);
            }
        });
    }

    fn focus_option(&self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let target = if self.virtual_focus {
            None
        } else {
            self.option_focus.get(index)
        };
        target.unwrap_or(&self.focus).focus(window, cx);
    }

    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let stroke = &event.keystroke;
        let modifiers = stroke.modifiers;
        let (key, emacs_arrow) = list_arrow(&stroke.key, modifiers, crate::platform::is_apple(cx));
        let shortcut = (modifiers.control || modifiers.platform) && !emacs_arrow;
        if self.is_disabled()
            || !(self.focus.is_focused(window) || self.option_focus.focused(window).is_some())
            || modifiers.alt
        {
            return;
        }
        let now = self.epoch.elapsed();
        let from = self.current;
        let why = |reason| {
            interaction(
                reason,
                ChangeSource::Keyboard,
                Some(PickerInput::Key(event)),
            )
        };
        let navigation = match key {
            "up" => Some(NavigationKey::Up),
            "down" => Some(NavigationKey::Down),
            "home" => Some(NavigationKey::Home),
            "end" => Some(NavigationKey::End),
            "pageup" => Some(NavigationKey::PageUp),
            "pagedown" => Some(NavigationKey::PageDown),
            _ => None,
        };

        if let Some(nav) = navigation {
            self.search.reset();
            let wrap = self.arrow_wrap
                && !(modifiers.shift && self.selection.mode() == SelectionMode::Multiple);
            if let Some(index) = list_destination(
                &self.listing,
                &self.items,
                from,
                nav,
                self.skip_disabled,
                wrap,
            ) {
                self.move_focus(index, cx);
                self.focus_option(index, window, cx);
                if !self.read_only && !self.items[index].disabled {
                    if modifiers.shift && self.selection.mode() == SelectionMode::Multiple {
                        let additive = !self.automatic || shortcut;
                        let order = self.listing.clone();
                        self.request_selection(
                            why(ChangeReason::ListNavigation),
                            cx,
                            |selection, items| {
                                selection.extend_visible(items, &order, index, from, additive);
                            },
                        );
                    } else if self.automatic && !shortcut {
                        self.request_selection(
                            why(ChangeReason::ListNavigation),
                            cx,
                            |selection, items| selection.choose(items, index),
                        );
                    }
                }
            }
        } else {
            match key {
                "a" if shortcut
                    && !modifiers.shift
                    && self.selection.mode() == SelectionMode::Multiple =>
                {
                    self.search.reset();
                    if !event.is_held && !self.read_only {
                        let order = self.listing.clone();
                        self.request_selection(
                            why(ChangeReason::Shortcut),
                            cx,
                            |selection, items| {
                                selection.toggle_visible(items, &order);
                                selection.set_anchor(from);
                            },
                        );
                    }
                }
                "enter" | "space" if key == "enter" || shortcut || modifiers.shift => {
                    if let Some(index) = from.filter(|_| !event.is_held) {
                        self.activate(index, modifiers, from, why(ChangeReason::ItemPress), cx);
                    }
                }
                _ if shortcut => return,
                _ => {
                    let Some(ch) = crate::printable_key(stroke) else {
                        return;
                    };
                    let position =
                        from.and_then(|index| self.listing.iter().position(|&i| i == index));
                    let items: Vec<_> = self
                        .listing
                        .iter()
                        .map(|&i| self.items[i].clone())
                        .collect();
                    if let Some(i) = self.search.search_enabled(&items, position, ch, now) {
                        let index = self.listing[i];
                        self.move_focus(index, cx);
                        self.focus_option(index, window, cx);
                        if self.automatic && !self.read_only && !self.items[index].disabled {
                            self.request_selection(
                                why(ChangeReason::ListNavigation),
                                cx,
                                |selection, items| selection.choose(items, index),
                            );
                        }
                    } else if ch == ' '
                        && !event.is_held
                        && let Some(index) = from
                    {
                        self.activate(index, modifiers, from, why(ChangeReason::ItemPress), cx);
                    } else {
                        return;
                    }
                }
            }
        }
        cx.stop_propagation();
        window.prevent_default();
    }
}

impl Render for ListBox {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = crate::theme::Palette::get(cx);
        if !self.virtual_focus && !self.is_disabled() {
            self.option_focus.sync(&self.items, self.skip_disabled, cx);
        }
        self.option_focus.recover(window, cx, &self.focus, |i| {
            self.virtual_focus
                || !self.listing.contains(&i)
                || self.owner_disabled
                || self.field_disabled
        });
        if let Some(index) = self.option_focus.newly_focused(window) {
            self.move_focus(index, cx);
        }
        let focused = !self.is_disabled() && self.focus.contains_focused(window, cx);
        let mut previous_group = None;
        div()
            .id("listbox")
            .when(!self.is_disabled(), |list| list.track_focus(&self.focus))
            .role(Role::ListBox)
            .aria_orientation(gpui::Orientation::Vertical)
            .aria_label(self.label.clone())
            .when(self.selection.mode() == SelectionMode::Multiple, |list| {
                list.aria_description("Multiple selection")
            })
            .when(self.is_disabled(), |list| {
                list.opacity(0.45).aria_description("Unavailable")
            })
            .when(self.read_only && !self.is_disabled(), |list| {
                list.aria_description(if self.selection.mode() == SelectionMode::Multiple {
                    "Read only, multiple selection"
                } else {
                    "Read only"
                })
            })
            .w_full()
            .max_h(px(232.).min(window.viewport_size().height))
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .rounded_md()
            .border_1()
            .border_color(rgb(palette.border))
            .bg(rgb(palette.surface))
            .p_1()
            .text_sm()
            .text_color(rgb(palette.text))
            .on_key_down(cx.listener(Self::key_down))
            .when(self.listing.is_empty(), |list| {
                list.child(
                    div()
                        .id("empty")
                        .role(Role::Status)
                        .px_2()
                        .py_1()
                        .child(self.empty.clone()),
                )
            })
            .children(
                self.listing
                    .iter()
                    .copied()
                    .enumerate()
                    .flat_map(|(position, index)| {
                        let item = &self.items[index];
                        let group = self
                            .groups
                            .iter()
                            .position(|group| group.items.contains(&index));
                        let heading = group.filter(|i| Some(*i) != previous_group).map(|i| {
                            let group = &self.groups[i];
                            div()
                                .id(("listbox-group", index))
                                .role(Role::Heading)
                                .aria_level(3)
                                .px_2()
                                .py_1()
                                .child(group.label.clone())
                        });
                        previous_group = group;
                        let selected = self.selection.is_selected(index);
                        let row = div()
                            .id(("listbox-option", index))
                            .debug_selector(move || format!("listbox-option-{index}"))
                            .role(Role::ListBoxOption)
                            .when(!self.virtual_focus && !self.is_disabled(), |row| {
                                row.when_some(self.option_focus.get(index), |row, handle| {
                                    row.track_focus(handle)
                                })
                            })
                            .aria_label(item.label.clone())
                            .aria_selected(selected)
                            .aria_position_in_set(position + 1)
                            .aria_size_of_set(self.listing.len())
                            .h(px(32.))
                            .px_2()
                            .flex()
                            .items_center()
                            .justify_between()
                            .rounded_sm()
                            .border_1()
                            .border_color(rgb(palette.surface))
                            .when(selected, |row| row.bg(rgb(palette.highlight)))
                            .when(focused && self.current == Some(index), |row| {
                                row.when(self.focus.is_focused(window), |row| {
                                    row.aria_active_descendant()
                                })
                                .border_color(rgb(palette.accent))
                            })
                            .when(item.disabled, |row| {
                                row.opacity(0.45).aria_description("Unavailable")
                            })
                            .when(!item.disabled && !self.is_disabled(), |row| {
                                let entity = cx.entity().downgrade();
                                let activate = entity.clone();
                                row.cursor_pointer()
                                    .on_hover(cx.listener(
                                        move |this, hovered: &bool, window, cx| {
                                            if *hovered
                                                && (this.focus.is_focused(window)
                                                    || this.option_focus.focused(window).is_some())
                                                && this.current != Some(index)
                                            {
                                                this.current = Some(index);
                                                cx.notify();
                                            }
                                        },
                                    ))
                                    .on_click(cx.listener(
                                        move |this, event: &gpui::ClickEvent, window, cx| {
                                            if matches!(event, gpui::ClickEvent::Keyboard(_)) {
                                                return;
                                            }
                                            this.focus_option(index, window, cx);
                                            this.activate(
                                                index,
                                                event.modifiers(),
                                                None,
                                                interaction(
                                                    ChangeReason::ItemPress,
                                                    click_source(event),
                                                    Some(PickerInput::Click(event)),
                                                ),
                                                cx,
                                            );
                                        },
                                    ))
                                    .on_a11y_action(
                                        AccessibleAction::Click,
                                        move |_, window, cx| {
                                            let _ = activate.update(cx, |this, cx| {
                                                this.focus_option(index, window, cx);
                                                this.activate(
                                                    index,
                                                    Modifiers::default(),
                                                    None,
                                                    interaction(
                                                        ChangeReason::ItemPress,
                                                        ChangeSource::Virtual,
                                                        None,
                                                    ),
                                                    cx,
                                                );
                                            });
                                        },
                                    )
                                    .on_a11y_action(
                                        AccessibleAction::Focus,
                                        move |_, window, cx| {
                                            entity
                                                .update(cx, |this, cx| {
                                                    this.focus_option(index, window, cx);
                                                    this.move_focus(index, cx);
                                                })
                                                .ok();
                                        },
                                    )
                            })
                            .child(div().truncate().child(item.label.clone()))
                            .when(selected, |row| row.child("✓"));
                        let separator = separator_before(&self.separators, &self.listing, position)
                            .then(|| {
                                div()
                                    .id(("listbox-separator", index))
                                    .debug_selector(move || format!("listbox-separator-{index}"))
                                    .h(px(1.))
                                    .bg(rgb(palette.border))
                            });
                        separator
                            .into_iter()
                            .chain(heading)
                            .chain(std::iter::once(row))
                    }),
            )
    }
}

impl FormControl for ListBox {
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
        self.selected()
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
        self.search.reset();
        let initial = Select::resolve_selection(&self.items, &self.metadata, &self.initial);
        self.request_selection(
            interaction(ChangeReason::Reset, ChangeSource::Programmatic, None),
            cx,
            |selection, items| Self::replace_selection(selection, items, &initial),
        );
    }
}

impl crate::agent::Control for ListBox {
    fn resolve_choice(&self, value: &serde_json::Value) -> Result<serde_json::Value, String> {
        self.metadata.resolve_choice(value)
    }
    fn name(&self) -> (&str, &str) {
        ("listbox", &self.label)
    }
    fn inspect(&self) -> crate::agent::State {
        let mut state = self
            .metadata
            .agent_state(&self.items, self.selected(), false);
        state.properties.insert(
            "multiple".into(),
            (self.selection.mode() == SelectionMode::Multiple).into(),
        );
        state
            .properties
            .insert("disabled".into(), self.is_disabled().into());
        state
            .properties
            .insert("readOnly".into(), self.read_only.into());
        if self.is_disabled() || self.read_only {
            state.actions.clear();
        } else {
            state.actions.push("clear");
            if self.selection.mode() == SelectionMode::Multiple {
                state.actions.push("selectAll");
            }
        }
        state
    }
    fn apply(
        &mut self,
        action: &str,
        args: &[serde_json::Value],
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if self.is_disabled() || self.read_only {
            return Err("Listbox is unavailable for this action".into());
        }
        let why = interaction(ChangeReason::Imperative, ChangeSource::Agent, None);
        let accepted = match (action, args) {
            ("clear", []) | ("setValue", [serde_json::Value::Null]) => {
                self.request_selection(why, cx, |selection, _| selection.clear())
            }
            ("selectAll", []) if self.selection.mode() == SelectionMode::Multiple => {
                self.request_selection(why, cx, Selection::select_all)
            }
            ("setValue", [arg]) => {
                let values = arg
                    .as_array()
                    .map_or(std::slice::from_ref(arg), Vec::as_slice);
                if self.selection.mode() == SelectionMode::Single && values.len() > 1 {
                    return Err("Only one choice is allowed".into());
                }
                let indices = values
                    .iter()
                    .map(|value| self.metadata.agent_index(&self.items, value))
                    .collect::<Result<Vec<_>, _>>()?;
                self.request_selection(why, cx, |selection, items| {
                    Self::replace_selection(selection, items, &indices);
                })
            }
            _ => return Err("Expected a selection".into()),
        };
        accepted
            .then_some(())
            .ok_or_else(|| "Listbox change was canceled".into())
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "listbox")))]
mod tests {
    use super::*;
    use gpui::{Entity, TestAppContext, VisualContext, VisualTestContext};
    use std::{cell::RefCell, rc::Rc};

    #[test]
    fn ten_thousand_rows_move_and_filter_within_the_list_budget() {
        let (items, metadata) = OptionMetadata::split(
            (0..10_000)
                .map(|i| crate::PickerOption::new(format!("item-{i}"), format!("Item {i}")))
                .collect(),
        );
        let filter = PickerFilter::Contains;
        let rows = metadata.listing(&items, &[], "", &filter);
        let start = Instant::now();
        let mut active = None;
        for _ in 0..100 {
            active = list_destination(&rows, &items, active, NavigationKey::Down, true, true);
        }
        let movement = start.elapsed() / 100;
        assert_eq!(active, Some(99));
        let start = Instant::now();
        let filtered = metadata.listing(&items, &[], "99", &filter);
        let filtering = start.elapsed();
        assert_eq!(filtered.len(), 280);
        assert!(
            movement < std::time::Duration::from_millis(4),
            "{movement:?}"
        );
        assert!(
            filtering < std::time::Duration::from_millis(50),
            "{filtering:?}"
        );
    }

    #[gpui::test]
    fn listbox_keeps_new_values_and_revises_searchable_labels_only(cx: &mut TestAppContext) {
        use crate::styled_select::{PickerOption, ValuedPickerOption};
        let view = cx.new(|cx| ListBox::new("Places", vec![], SelectionMode::Single, cx));
        view.update(cx, |list, cx| {
            list.set_items(vec![Item::new("Rome")], cx);
            let initial = list.labels_version();
            list.set_options(vec![PickerOption::new("Rome", "Rome")], cx);
            assert_eq!(list.labels_version(), initial);
            let option = |label, keyword: &str, version| {
                let mut option = PickerOption::new("missing", label);
                option.keywords.push(keyword.to_owned());
                ValuedPickerOption::new(
                    option,
                    serde_json::json!({"id":"missing", "version":version}),
                )
            };
            list.set_valued_options(vec![option("Gone", "away", 1)], cx);
            let version = list.labels_version();
            list.set_valued_options(vec![option("Gone", "away", 2)], cx);
            assert_eq!(list.labels_version(), version);
            assert_eq!(list.option_value(0).unwrap()["version"], 2);
            list.set_query("elsewhere", cx);
            assert!(list.visible_indices().is_empty());
            list.set_valued_options(vec![option("Gone", "elsewhere", 2)], cx);
            assert_eq!(list.labels_version(), version + 1);
            assert_eq!(list.visible_indices(), [0]);
            list.set_valued_options(vec![option("Lost", "elsewhere", 2)], cx);
            assert_eq!(list.labels_version(), version + 2);
            assert_eq!(list.items[0].label, "Lost");
        });
    }

    fn setup(
        cx: &mut TestAppContext,
        mode: SelectionMode,
    ) -> (Entity<ListBox>, &mut VisualTestContext) {
        let (view, cx) = cx.add_window_view(|_, cx| {
            let mut items = ["Ada", "Grace", "Giorgio", "Émilie", "Lin"].map(Item::new);
            items[1].disabled = true;
            ListBox::new("Assignees", items.into(), mode, cx)
        });
        cx.focus(&view);
        (view, cx)
    }

    #[gpui::test]
    fn native_option_focus_follows_navigation_and_recovers_on_filter(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| {
            ListBox::new(
                "Fruit",
                ["Apple", "Banana", "Cherry", "Date"].map(Item::new).into(),
                SelectionMode::Single,
                cx,
            )
        });
        cx.focus(&view);
        view.update_in(cx, |list, window, cx| list.focus_option(0, window, cx));
        for (key, expected) in [("down", 1), ("end", 3), ("home", 0), ("d", 3)] {
            cx.simulate_keystrokes(key);
            view.update_in(cx, |list, window, _| {
                assert_eq!(list.option_focus.focused(window), Some(expected));
                assert_eq!(list.current, Some(expected));
            });
        }
        view.update_in(cx, |list, _, cx| list.set_query("an", cx));
        cx.simulate_keystrokes("shift");
        view.update_in(cx, |list, window, _| {
            assert!(list.focus.is_focused(window));
            assert_eq!(list.visible_indices(), [1]);
            assert_eq!(list.current, None);
        });
        cx.simulate_keystrokes("down");
        view.update_in(cx, |list, window, _| {
            assert_eq!(list.option_focus.focused(window), Some(1));
        });
    }

    #[cfg(debug_assertions)]
    #[gpui::test]
    fn mounted_keyed_list_recovers_focus_and_routes_input_to_reordered_rows(
        cx: &mut TestAppContext,
    ) {
        use crate::styled_select::PickerOption;

        let gone = PickerOption::new("gone", "Archived");
        let next = PickerOption::new("next", "Team North");
        let mut blocked = PickerOption::new("blocked", "Team Unavailable");
        blocked.disabled = true;
        let keep = PickerOption::new("keep", "Team South");
        let hidden = PickerOption::new("hidden", "Other");
        let (view, cx) = cx.add_window_view(|_, cx| {
            let mut list = ListBox::new("Teams", vec![], SelectionMode::Multiple, cx);
            list.set_options(
                vec![
                    next.clone(),
                    blocked.clone(),
                    gone,
                    keep.clone(),
                    hidden.clone(),
                ],
                cx,
            );
            list.set_selected_indices(&[0, 2], cx);
            list
        });
        let selected_keys = |list: &ListBox| {
            list.selected()
                .iter()
                .map(|&index| list.option_key(index).unwrap().to_owned())
                .collect::<Vec<_>>()
        };
        cx.simulate_accessibility_activation();
        cx.focus(&view);
        cx.simulate_keystrokes("home down");
        view.update_in(cx, |list, window, cx| {
            assert!(list.option_focus_handle(2).unwrap().is_focused(window));
            list.set_query("Team", cx);
        });
        cx.simulate_keystrokes("shift");
        view.update_in(cx, |list, window, cx| {
            assert!(list.focus_handle(cx).is_focused(window));
            assert_eq!(selected_keys(list), ["next", "gone"]);
            list.set_options(
                vec![next.clone(), blocked.clone(), keep.clone(), hidden.clone()],
                cx,
            );
        });
        cx.simulate_keystrokes("shift");
        view.update_in(cx, |list, window, cx| {
            assert!(list.focus_handle(cx).is_focused(window));
            assert_eq!(selected_keys(list), ["next"]);
        });
        cx.simulate_keystrokes("down");
        view.update_in(cx, |list, window, cx| {
            assert!(list.option_focus_handle(2).unwrap().is_focused(window));
            assert_eq!(selected_keys(list), ["next"]);
            list.set_query("no match", cx);
        });
        cx.simulate_keystrokes("shift");
        view.update_in(cx, |list, window, cx| {
            assert!(list.focus_handle(cx).is_focused(window));
            assert!(list.visible_indices().is_empty());
            list.set_options(vec![keep, blocked, next, hidden], cx);
            list.set_query("Team", cx);
        });
        view.read_with(cx, |list, _| assert_eq!(selected_keys(list), ["next"]));

        let debug = cx.update(|window, _| window.debug_a11y_tree_json().unwrap());
        let tree: serde_json::Value = serde_json::from_str(&debug).unwrap();
        let rows = tree["nodes"].as_object().unwrap();
        for (label, position, selected) in [
            ("Team South", 1, false),
            ("Team Unavailable", 2, false),
            ("Team North", 3, true),
        ] {
            let row = rows
                .values()
                .map(|node| &node["aria"])
                .find(|aria| aria["label"] == label)
                .unwrap();
            assert_eq!(row["position_in_set"], position, "{debug}");
            assert_eq!(row["size_of_set"], 3, "{debug}");
            assert_eq!(row["selected"], selected, "{debug}");
        }
        assert!(rows.values().all(|node| node["aria"]["label"] != "Other"));

        let position = cx.debug_bounds("listbox-option-0").unwrap().center();
        crate::testing::tap(cx, position);
        view.update_in(cx, |list, window, _| {
            assert!(list.option_focus_handle(0).unwrap().is_focused(window));
            assert_eq!(selected_keys(list), ["next", "keep"]);
        });
        cx.simulate_keystrokes("down");
        view.update_in(cx, |list, window, _| {
            assert!(list.option_focus_handle(2).unwrap().is_focused(window));
            assert_eq!(selected_keys(list), ["next", "keep"]);
        });
    }

    #[gpui::test]
    fn external_option_focus_moves_the_highlight(cx: &mut TestAppContext) {
        let (view, cx) = setup(cx, SelectionMode::Multiple);
        view.update_in(cx, |list, window, cx| {
            list.option_focus.get(2).unwrap().focus(window, cx)
        });
        cx.simulate_keystrokes("shift");
        view.update_in(cx, |list, window, _| {
            assert_eq!(list.option_focus.focused(window), Some(2));
            assert_eq!(list.current, Some(2));
            assert!(list.selected().is_empty());
        });
    }

    #[gpui::test]
    fn listbox_field_disable_preserves_owner_state(cx: &mut TestAppContext) {
        use crate::agent::Control;
        use crate::forms::{Field, FormControl, FormValue};

        let items = || ["Apple", "Banana"].map(Item::new).to_vec();
        let mut mounted_control = None;
        let (field, cx) = cx.add_window_view(|_, cx| {
            let control = cx.new(|cx| ListBox::new("Fruit", items(), SelectionMode::Single, cx));
            mounted_control = Some(control.clone());
            Field::new("fruit", "Fruit", control, cx)
        });
        let control = mounted_control.unwrap();
        control.update(cx, |control, cx| control.set_selected_indices(&[0], cx));
        cx.focus(&control);
        field.update(cx, |field, cx| field.set_disabled(true, cx));
        cx.simulate_keystrokes("down enter");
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
    fn canceled_listbox_press_moves_focus_without_changing_value(cx: &mut TestAppContext) {
        use crate::agent::Control;

        let requests = Rc::new(RefCell::new(Vec::new()));
        let recorded = requests.clone();
        let (view, cx) = cx.add_window_view(move |_, cx| {
            ListBox::new(
                "Fruit",
                ["Apple", "Banana"].map(Item::new).into(),
                SelectionMode::Single,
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
        });
        cx.focus(&view);
        cx.simulate_keystrokes("down enter");
        view.update(cx, |list, cx| {
            assert_eq!(list.current, Some(1));
            assert!(list.selected().is_empty());
            assert!(list.apply("setValue", &[0.into()], cx).is_err());
            assert!(list.selected().is_empty());
        });
        assert_eq!(
            *requests.borrow(),
            [
                (
                    vec![1],
                    ChangeReason::ListNavigation,
                    ChangeSource::Keyboard
                ),
                (vec![1], ChangeReason::ItemPress, ChangeSource::Keyboard),
                (vec![0], ChangeReason::Imperative, ChangeSource::Agent),
            ]
        );
    }

    #[gpui::test]
    fn acknowledged_ranges_shrink_back_to_their_original_anchor(cx: &mut TestAppContext) {
        let requested = Rc::new(RefCell::new(Vec::new()));
        let recorded = requested.clone();
        let (view, cx) = cx.add_window_view(move |_, cx| {
            ListBox::new(
                "Fruit",
                ["Apple", "Banana", "Cherry"].map(Item::new).into(),
                SelectionMode::Multiple,
                cx,
            )
            .with_default_selection(&[0])
            .with_value_change_handler(true, move |value, _, _| {
                recorded.replace(value.clone());
            })
        });
        cx.focus(&view);
        for (keys, expected) in [("shift-end", &[0, 1, 2][..]), ("shift-up", &[0, 1])] {
            cx.simulate_keystrokes(keys);
            assert_eq!(*requested.borrow(), expected);
            view.update(cx, |list, cx| list.set_selected_indices(expected, cx));
        }
        view.read_with(cx, |list, _| assert_eq!(list.selected(), &[0, 1]));
    }

    #[gpui::test]
    fn controlled_listbox_requests_value_before_owner_acknowledges(cx: &mut TestAppContext) {
        let requests = Rc::new(RefCell::new(Vec::new()));
        let recorded = requests.clone();
        let (view, cx) = cx.add_window_view(move |_, cx| {
            ListBox::new(
                "Fruit",
                ["Apple", "Banana"].map(Item::new).into(),
                SelectionMode::Single,
                cx,
            )
            .with_default_selection(&[0])
            .with_value_change_handler(true, move |next, details, _| {
                recorded
                    .borrow_mut()
                    .push((next.clone(), details.interaction.reason));
            })
        });
        let commits = Rc::new(RefCell::new(Vec::new()));
        let committed = commits.clone();
        cx.update(|_, app| {
            app.subscribe(&view, move |_, event: &ListChanged, _| {
                committed.borrow_mut().push(event.0.clone());
            })
            .detach()
        });
        cx.focus(&view);
        cx.simulate_keystrokes("down");
        assert_eq!(
            *requests.borrow(),
            [(vec![1], ChangeReason::ListNavigation)]
        );
        assert!(commits.borrow().is_empty());
        view.update(cx, |list, cx| {
            assert_eq!(list.selected(), &[0]);
            list.set_selected_indices(&[1], cx);
            list.reset(cx);
            assert_eq!(list.selected(), &[1]);
        });
        assert_eq!(
            *requests.borrow(),
            [
                (vec![1], ChangeReason::ListNavigation),
                (vec![0], ChangeReason::Reset)
            ]
        );
        assert_eq!(*commits.borrow(), [vec![1]]);
    }

    #[gpui::test]
    fn read_only_browsing_and_replacement_preserve_selection(cx: &mut TestAppContext) {
        let (view, cx) = setup(cx, SelectionMode::Multiple);
        cx.simulate_keystrokes("space");
        cx.update(|_, cx| view.update(cx, |list, cx| list.set_read_only(true, cx)));
        cx.simulate_keystrokes("down shift-end space ctrl-a");
        view.read_with(cx, |list, _| {
            assert_eq!(list.current, Some(4));
            assert_eq!(list.selected(), &[0]);
        });
        cx.update(|_, cx| {
            view.update(cx, |list, cx| {
                list.set_items(["Lin", "Ada"].map(Item::new).into(), cx);
                assert_eq!(list.current, Some(0));
                assert_eq!(list.selected(), &[1]);
            })
        });
    }

    #[gpui::test]
    fn single_selection_follows_keyboard_navigation_and_typeahead(cx: &mut TestAppContext) {
        let (view, cx) = setup(cx, SelectionMode::Single);
        cx.simulate_keystrokes("down space end cmd-a");
        view.read_with(cx, |list, _| {
            assert_eq!(list.current, Some(4));
            assert_eq!(list.selected(), &[4]);
        });
        cx.simulate_keystrokes("home g");
        view.read_with(cx, |list, _| {
            assert_eq!(list.current, Some(2));
            assert_eq!(list.selected(), &[2]);
        });
        cx.simulate_keystrokes("cmd-space");
        view.read_with(cx, |list, _| assert_eq!(list.selected(), &[2]));
        view.update(cx, |list, _| list.set_deselectable(true));
        cx.simulate_keystrokes("space");
        view.read_with(cx, |list, _| assert!(list.selected().is_empty()));
    }

    #[gpui::test]
    fn space_accepts_a_prefix_and_enter_chooses_the_current_row(cx: &mut TestAppContext) {
        let (view, cx) = setup(cx, SelectionMode::Single);
        cx.simulate_keystrokes("g space");
        view.read_with(cx, |list, _| assert_eq!(list.selected(), &[2]));
        cx.simulate_keystrokes("end enter");
        view.read_with(cx, |list, _| assert_eq!(list.selected(), &[4]));
    }

    #[gpui::test]
    fn filtered_keyboard_ranges_and_bulk_selection_skip_hidden_rows(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| {
            ListBox::new(
                "Fruit",
                ["Apple", "Banana", "Apricot"].map(Item::new).into(),
                SelectionMode::Multiple,
                cx,
            )
            .with_default_selection(&[0])
        });
        view.update(cx, |v, cx| v.set_query("Ap", cx));
        cx.focus(&view);
        cx.simulate_keystrokes("shift-down");
        view.read_with(cx, |list, _| assert_eq!(list.selected(), &[0, 2]));
        cx.simulate_keystrokes("ctrl-a");
        view.read_with(cx, |list, _| assert!(list.selected().is_empty()));
        cx.simulate_keystrokes("ctrl-a");
        view.read_with(cx, |list, _| assert_eq!(list.selected(), &[0, 2]));
    }

    #[gpui::test]
    fn keyboard_ranges_toggle_all_and_emit_changes(cx: &mut TestAppContext) {
        let (view, cx) = setup(cx, SelectionMode::Multiple);
        let changes = Rc::new(RefCell::new(Vec::new()));
        let recorded = changes.clone();
        cx.update(|_, app| {
            app.subscribe(&view, move |_, event: &ListChanged, _| {
                recorded.borrow_mut().push(event.0.clone());
            })
            .detach();
        });
        cx.simulate_keystrokes("space space shift-end shift-up ctrl-a cmd-a");
        assert_eq!(
            *changes.borrow(),
            [
                vec![0],
                vec![],
                vec![0, 2, 3, 4],
                vec![0, 2, 3],
                vec![0, 2, 3, 4],
                vec![]
            ]
        );
        view.read_with(cx, |list, _| assert!(list.selected().is_empty()));
    }

    #[gpui::test]
    fn arrows_wrap_enabled_rows_unless_looping_is_off_or_extending(cx: &mut TestAppContext) {
        let (view, cx) = setup(cx, SelectionMode::Multiple);
        for (keys, expected) in [("up", 4), ("down", 0), ("down", 2)] {
            cx.simulate_keystrokes(keys);
            view.read_with(cx, |list, _| assert_eq!(list.current, Some(expected)));
        }
        cx.simulate_keystrokes("home shift-up");
        view.read_with(cx, |list, _| {
            assert_eq!(list.current, Some(0));
            assert_eq!(list.selected(), &[0]);
        });
        view.update(cx, |list, _| list.set_arrow_wrap(false));
        cx.simulate_keystrokes("up");
        view.read_with(cx, |list, _| assert_eq!(list.current, Some(0)));
    }

    #[gpui::test]
    fn pending_listbox_restore_retains_unloaded_keys_after_native_toggle(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| {
            ListBox::new(
                "Fruit",
                ["Apple", "Cherry"].map(Item::new).into(),
                SelectionMode::Multiple,
                cx,
            )
        });
        view.update(cx, |list, cx| {
            assert!(list.restore_keys(&["Banana".into(), "Apple".into()], cx));
            assert_eq!(list.selected(), &[0]);
        });
        cx.focus(&view);
        cx.simulate_keystrokes("end enter");
        view.update(cx, |list, cx| {
            assert_eq!(list.selected(), &[0, 1]);
            assert_eq!(
                list.form_values(),
                ["Banana", "Apple", "Cherry"].map(|key| FormValue::Text(key.into()))
            );
            list.set_items(["Apple", "Cherry", "Banana"].map(Item::new).into(), cx);
            assert_eq!(list.selected(), &[2, 0, 1]);
        });
    }

    #[gpui::test]
    fn pending_listbox_restore_submits_keys_and_yields_to_an_owner_write(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| {
            ListBox::new("Fruit", Vec::new(), SelectionMode::Multiple, cx)
        });
        view.update(cx, |list, cx| {
            let keys = ["Banana".to_owned(), "Apple".to_owned()];
            assert!(list.restore_keys(&keys, cx));
            assert_eq!(
                list.form_values(),
                keys.clone().map(|key| FormValue::Text(key.into()))
            );
            list.set_items(vec![Item::new("Apple")], cx);
            assert_eq!(list.selected(), &[0]);
            assert_eq!(
                list.form_values(),
                keys.clone().map(|key| FormValue::Text(key.into()))
            );
            list.set_items(["Apple", "Banana"].map(Item::new).into(), cx);
            assert_eq!(list.selected(), &[1, 0]);
            assert!(list.restore_keys(&["Cherry".into()], cx));
            list.set_selected_indices(&[], cx);
            list.set_items(vec![Item::new("Cherry")], cx);
            assert!(list.selected().is_empty());
        });
    }

    #[gpui::test]
    fn steps_from_disabled_rows_count_from_their_visible_position(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| {
            let mut items = ["A", "B", "C", "D", "E"].map(Item::new);
            for index in [0, 2, 4] {
                items[index].disabled = true;
            }
            let mut list = ListBox::new("Options", items.into(), SelectionMode::Single, cx);
            list.set_virtual_focus(true, cx);
            list.set_arrow_wrap(false);
            list
        });
        cx.focus(&view);
        for (start, keys, target) in [
            (2, "up", 1),
            (2, "down", 3),
            (4, "down pagedown", 4),
            (4, "up", 3),
            (0, "up pageup", 0),
        ] {
            view.update(cx, |list, cx| list.move_focus(start, cx));
            cx.simulate_keystrokes(keys);
            view.read_with(cx, |list, _| {
                assert_eq!(list.current, Some(target));
                assert!(list.selected().iter().all(|&i| !list.items[i].disabled));
            });
        }
    }

    #[gpui::test]
    fn navigation_has_no_destination_when_every_row_is_disabled(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| {
            let items = ["A", "B"].map(|label| Item {
                label: label.into(),
                disabled: true,
            });
            ListBox::new("Options", items.into(), SelectionMode::Single, cx)
        });
        cx.focus(&view);
        cx.simulate_keystrokes("down end pagedown home");
        view.read_with(cx, |list, _| {
            assert!(list.current.is_none());
            assert!(list.selected().is_empty());
        });
    }

    #[gpui::test]
    fn page_up_in_a_short_list_keeps_an_enabled_highlight(cx: &mut TestAppContext) {
        let (view, cx) = setup(cx, SelectionMode::Single);
        cx.simulate_keystrokes("down pageup");
        view.read_with(cx, |list, _| assert_eq!(list.current, Some(0)));
    }

    #[gpui::test]
    fn pages_count_enabled_rows_and_stop_at_the_edge(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| {
            let mut items: Vec<_> = (0..20).map(|i| Item::new(i.to_string())).collect();
            items[5].disabled = true;
            ListBox::new("Numbers", items, SelectionMode::Single, cx)
        });
        cx.focus(&view);
        for (keys, expected) in [("pagedown", 11), ("pageup", 0), ("pagedown pagedown", 19)] {
            cx.simulate_keystrokes(keys);
            view.read_with(cx, |list, _| assert_eq!(list.selected(), &[expected]));
        }
    }

    #[gpui::test]
    fn end_and_home_scroll_the_focused_row_into_view(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| {
            let items = (0..40).map(|index| Item::new(index.to_string())).collect();
            ListBox::new("Options", items, SelectionMode::Single, cx)
        });
        cx.focus(&view);
        cx.simulate_keystrokes("end");
        let end_offset = view.read_with(cx, |list, _| {
            assert_eq!(list.current, Some(39));
            assert!(list.scroll.offset().y < px(0.));
            assert_eq!(list.selected(), &[39]);
            list.scroll.offset().y
        });
        cx.simulate_keystrokes("home");
        view.read_with(cx, |list, _| {
            assert_eq!(list.current, Some(0));
            assert!(list.scroll.offset().y > end_offset);
        });
    }

    #[gpui::test]
    fn agent_selects_multiple_listbox_object_values_by_key_and_label(cx: &mut TestAppContext) {
        use crate::agent::{Access, Agent, Step};
        use crate::styled_select::{PickerOption, ValuedPickerOption};
        use serde_json::json;

        let (view, cx) = cx.add_window_view(|_, cx| {
            let mut list = ListBox::new("Methods", vec![], SelectionMode::Multiple, cx);
            list.set_valued_options(
                vec![
                    ValuedPickerOption::new(
                        PickerOption::new("standard", "Standard"),
                        json!({"id": "standard"}),
                    ),
                    ValuedPickerOption::new(
                        PickerOption::new("express", "Express"),
                        json!({"id": "express"}),
                    ),
                ],
                cx,
            );
            list
        });
        let agent = cx.update(|_, cx| cx.new(|_| Agent::new(8)));
        agent.update(cx, |agent, cx| {
            agent.track(&view, Access::Interactive, cx);
            let info = agent.snapshot(cx).remove(0);
            assert_eq!(
                info.state.choice_labels.unwrap(),
                [
                    (json!("standard"), "Standard".into()),
                    (json!("express"), "Express".into()),
                ]
            );
            agent
                .act(
                    &[
                        Step {
                            target: "Methods".into(),
                            action: "setValue".into(),
                            args: vec![json!(["express", "Standard"])],
                        },
                        Step {
                            target: "Methods".into(),
                            action: "expect".into(),
                            args: vec![json!(["Express", "standard"])],
                        },
                    ],
                    cx,
                )
                .unwrap();
        });
        view.read_with(cx, |list, _| {
            let values: Vec<_> = list
                .selected()
                .iter()
                .map(|&i| list.option_value(i).unwrap())
                .collect();
            assert_eq!(
                values,
                [json!({"id": "express"}), json!({"id": "standard"})]
            );
        });
    }

    #[gpui::test]
    fn replacing_keyed_option_updates_its_value_and_active_filter(cx: &mut TestAppContext) {
        let (view, cx) =
            cx.add_window_view(|_, cx| ListBox::new("Options", vec![], SelectionMode::Single, cx));
        view.update(cx, |list, cx| {
            let set_option =
                |list: &mut ListBox, label, keyword: &str, version, cx: &mut Context<ListBox>| {
                    let mut option = crate::styled_select::PickerOption::new("missing", label);
                    option.keywords = vec![keyword.into()];
                    list.set_valued_options(
                        vec![crate::styled_select::ValuedPickerOption::new(
                            option,
                            serde_json::json!({"id": "missing", "version": version}),
                        )],
                        cx,
                    );
                };
            set_option(list, "Gone", "away", 1, cx);
            list.set_query("elsewhere", cx);
            assert!(list.visible_indices().is_empty());

            set_option(list, "Gone", "elsewhere", 2, cx);
            assert_eq!(list.visible_indices(), [0]);
            assert_eq!(
                list.option_value(0),
                Some(serde_json::json!({"id": "missing", "version": 2})),
            );

            list.set_query("lost", cx);
            assert!(list.visible_indices().is_empty());
            set_option(list, "Lost", "elsewhere", 2, cx);
            assert_eq!(list.visible_indices(), [0]);
            assert_eq!(list.items[0].label, "Lost");
        });
    }

    #[gpui::test]
    fn listbox_can_focus_disabled_options_without_choosing_them(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| {
            let mut items = ["Apple", "Banana", "Cherry"].map(Item::new);
            items[1].disabled = true;
            let mut list = ListBox::new("Fruit", items.into(), SelectionMode::Single, cx);
            list.set_virtual_focus(true, cx);
            list.set_skip_disabled(false, cx);
            list
        });
        cx.focus(&view);
        cx.simulate_keystrokes("home down enter");
        view.read_with(cx, |list, _| {
            assert_eq!(list.current, Some(1));
            assert_eq!(list.selected(), [0]);
        });
        cx.simulate_keystrokes("end down");
        view.read_with(cx, |list, _| assert_eq!(list.current, Some(0)));
    }

    #[cfg(debug_assertions)]
    #[gpui::test]
    fn listbox_separators_only_render_between_visible_options(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| {
            let mut list = ListBox::new(
                "Fruit",
                ["Apple", "Kiwi", "Avocado", "Cherry"].map(Item::new).into(),
                SelectionMode::Single,
                cx,
            );
            list.set_separators(vec![0, 1, 2, 3, 4], cx);
            list.set_query("a", cx);
            list
        });
        assert!(cx.debug_bounds("listbox-separator-0").is_none());
        assert!(cx.debug_bounds("listbox-separator-1").is_none());
        assert!(cx.debug_bounds("listbox-separator-2").is_some());
        assert!(cx.debug_bounds("listbox-separator-3").is_none());
        view.update(cx, |list, cx| list.set_query("apple", cx));
        assert!(cx.debug_bounds("listbox-separator-1").is_none());
        assert!(cx.debug_bounds("listbox-separator-2").is_none());
        view.update(cx, |list, cx| list.set_query("av", cx));
        assert!(cx.debug_bounds("listbox-separator-2").is_none());
    }

    #[gpui::test]
    fn accessibility_reports_selection_and_virtual_focus(cx: &mut TestAppContext) {
        let (view, cx) = setup(cx, SelectionMode::Multiple);
        view.update_in(cx, |list, _, cx| list.set_virtual_focus(true, cx));
        cx.simulate_accessibility_activation();
        cx.simulate_keystrokes("space down");
        let tree = cx.update(|window, _| window.debug_a11y_tree_json().unwrap());
        let focused = tree
            .split_once("\"active_descendant_focus\": \"")
            .unwrap()
            .1
            .split('"')
            .next()
            .unwrap();
        let active_row = tree.split_once(&format!("\"{focused}\": {{")).unwrap().1;
        let active_row = active_row.split_once('}').unwrap().0;
        assert!(active_row.contains("\"label\": \"Giorgio\""), "{tree}");
        assert!(active_row.contains("\"selected\": false"), "{tree}");
        assert!(tree.contains("\"selected\": true"), "{tree}");
        assert!(tree.contains("\"role\": \"ListBox\""), "{tree}");
    }

    #[cfg(debug_assertions)]
    #[gpui::test]
    fn pointer_modifiers_extend_and_toggle(cx: &mut TestAppContext) {
        let (view, cx) = setup(cx, SelectionMode::Multiple);
        for (row, modifiers) in [
            ("listbox-option-0", Modifiers::default()),
            ("listbox-option-1", Modifiers::default()),
            (
                "listbox-option-2",
                Modifiers {
                    platform: true,
                    ..Default::default()
                },
            ),
            (
                "listbox-option-4",
                Modifiers {
                    control: true,
                    shift: true,
                    ..Default::default()
                },
            ),
        ] {
            let position = cx.debug_bounds(row).unwrap().center();
            cx.simulate_click(position, modifiers);
        }
        view.read_with(cx, |list, _| {
            assert_eq!(list.current, Some(4));
            assert_eq!(list.selected(), &[0, 2, 3, 4]);
        });
    }

    #[cfg(debug_assertions)]
    #[gpui::test]
    fn unmodified_presses_toggle_enabled_rows_and_emit_once(cx: &mut TestAppContext) {
        let (view, cx) = setup(cx, SelectionMode::Multiple);
        let changes = Rc::new(RefCell::new(Vec::new()));
        let recorded = changes.clone();
        cx.update(|_, app| {
            app.subscribe(&view, move |_, event: &ListChanged, _| {
                recorded.borrow_mut().push(event.0.clone());
            })
            .detach();
        });
        for (row, expected) in [(0, &[0][..]), (1, &[0]), (2, &[0, 2]), (0, &[2])] {
            let position = cx
                .debug_bounds(["listbox-option-0", "listbox-option-1", "listbox-option-2"][row])
                .unwrap()
                .center();
            cx.simulate_click(position, Modifiers::default());
            view.read_with(cx, |list, _| assert_eq!(list.selected(), expected));
        }
        assert_eq!(*changes.borrow(), [vec![0], vec![0, 2], vec![2]]);
    }

    #[cfg(debug_assertions)]
    #[gpui::test]
    fn hover_skips_disabled_rows_and_does_not_choose(cx: &mut TestAppContext) {
        let (view, cx) = setup(cx, SelectionMode::Multiple);
        for (row, expected) in [(1, 0), (2, 2)] {
            let position = cx
                .debug_bounds(["listbox-option-0", "listbox-option-1", "listbox-option-2"][row])
                .unwrap()
                .center();
            cx.simulate_mouse_move(position, None, Modifiers::default());
            view.read_with(cx, |list, _| {
                assert_eq!(list.current, Some(expected));
                assert!(list.selected().is_empty());
            });
        }
    }

    #[gpui::test]
    fn form_reset_restores_default_selection_after_replacement(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| {
            ListBox::new(
                "Fruit",
                ["Apple", "Banana"].map(Item::new).into(),
                SelectionMode::Single,
                cx,
            )
            .with_default_selection(&[1])
        });
        cx.focus(&view);
        view.read_with(cx, |list, _| assert_eq!(list.current, Some(1)));
        cx.simulate_keystrokes("up");
        view.update(cx, |list, cx| {
            assert_eq!(list.form_values(), [FormValue::Text("Apple".into())]);
            list.set_items(["Banana", "Apple"].map(Item::new).into(), cx);
            list.reset(cx);
            assert_eq!(list.form_values(), [FormValue::Text("Banana".into())]);
        });
    }

    #[gpui::test]
    fn controller_changes_submit_in_order_and_skip_disabled_choices(cx: &mut TestAppContext) {
        use crate::agent::Control;

        let requests = Rc::new(RefCell::new(Vec::new()));
        let recorded = requests.clone();
        let (view, cx) = cx.add_window_view(move |_, cx| {
            let mut items = ["Apple", "Banana", "Cherry"].map(Item::new);
            items[1].disabled = true;
            ListBox::new("Fruit", items.into(), SelectionMode::Multiple, cx)
                .with_value_change_handler(false, move |indices, details, _| {
                    recorded
                        .borrow_mut()
                        .push((indices.clone(), details.interaction.reason));
                })
        });
        view.update(cx, |list, cx| {
            list.select_all(cx);
            assert_eq!(list.selected(), &[0, 2]);
            assert_eq!(
                list.form_values(),
                [
                    FormValue::Text("Apple".into()),
                    FormValue::Text("Cherry".into())
                ]
            );
            list.clear(cx);
            assert!(list.selected().is_empty());
            list.apply("setValue", &[2.into()], cx).unwrap();
            assert_eq!(list.selected(), &[2]);
        });
        assert_eq!(
            *requests.borrow(),
            [
                (vec![0, 2], ChangeReason::Imperative),
                (vec![], ChangeReason::Imperative),
                (vec![2], ChangeReason::Imperative),
            ]
        );
    }

    #[gpui::test]
    fn form_reset_clears_selection_even_while_disabled(cx: &mut TestAppContext) {
        use crate::agent::Control;
        let (view, cx) = cx.add_window_view(|_, cx| {
            ListBox::new(
                "Choices",
                ["A", "B"].map(Item::new).into(),
                SelectionMode::Multiple,
                cx,
            )
        });
        view.update(cx, |view, cx| {
            view.apply("setValue", &[1.into()], cx).unwrap();
            view.set_read_only(true, cx);
            assert_eq!(view.form_values(), [FormValue::Text("B".into())]);
            assert!(view.apply("clear", &[], cx).is_err());
            view.set_disabled(true, cx);
            assert!(view.form_values().is_empty());
            view.reset(cx);
            view.set_disabled(false, cx);
            view.set_read_only(false, cx);
            assert!(view.form_values().is_empty());
            view.apply("selectAll", &[], cx).unwrap();
            assert_eq!(view.form_values().len(), 2);
        });
    }
}
