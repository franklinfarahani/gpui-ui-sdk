//! A select's parts: their roles, accessibility, state and events.

use super::core::{
    SELECT_ALL, SearchField, SelectApi, SelectContentProps, SelectKey, SelectPresentation,
    SelectState, how,
};
use crate::{
    field::Around,
    kernel::{
        Attrs, ChangeReason, Controller, Focusable, PartContext, PrimitiveInstance, Scope,
        SlotDefinition, is_composing, live, selects,
    },
    lists::{AsyncOptionsStatus, ListData, Row, Value, icons, join_labels},
    platform::PopupGeometry,
    text::TextInput,
};
use gpui::{App, AppContext, Pixels, SharedString, Toggled, Window, accesskit::Role};
use std::rc::{Rc, Weak};

type Part<Props> = PartContext<SelectApi, Props>;

/// The item around a part, such as its indicator.
pub(super) struct AroundItem {
    pub owner: Weak<PrimitiveInstance<SelectApi>>,
    pub key: SharedString,
    pub value: Value,
    pub labeled: bool,
}

/// The group around a part.
pub(super) struct AroundGroup(pub SharedString);

/// What [`SelectTrigger`](super::SelectTrigger) shows.
#[derive(Clone, Debug, PartialEq)]
pub struct SelectTriggerState {
    /// Whether the list is open.
    pub open: bool,
    /// Whether the select is disabled, by itself or by a field.
    pub disabled: bool,
    /// Whether the select keeps its value but refuses changes.
    #[doc(alias = "readOnly")]
    pub read_only: bool,
    /// Whether a value must be selected before its form submits.
    pub required: bool,
    /// Whether nothing is selected, so the placeholder shows.
    pub placeholder: bool,
    /// Whether a field around the select says its value is invalid.
    pub invalid: bool,
}

/// The trigger's props.
#[derive(Debug, Default)]
pub struct SelectTriggerProps {
    /// Whether a surrounding field names the trigger.
    pub named: bool,
    pub(super) disabled: bool,
    pub(super) controller: Option<Controller<SelectApi>>,
}

// GPUI has no `aria-disabled`, `-readonly`, `-required`, `-invalid` or
// `-describedby`, so the description says them, then the field's own.
fn unavailable(api: &SelectApi) -> Option<SharedString> {
    let options = api.options();
    let flag = if api.is_disabled() {
        Some("Unavailable")
    } else if options.read_only {
        Some("Read only")
    } else if options.required {
        Some("Required")
    } else {
        None
    };
    let invalid = options.field.invalid.then_some("Invalid");
    let said: Vec<&str> = [flag, invalid, options.field.description.as_deref()]
        .into_iter()
        .flatten()
        .collect();
    (!said.is_empty()).then(|| said.join(". ").into())
}

fn name(api: &SelectApi) -> Option<SharedString> {
    api.context
        .parts()
        .first("trigger")
        .and_then(|trigger| trigger.explicit_label.borrow().clone())
        .or_else(|| api.label.borrow().clone())
        .or_else(|| api.options().field.label.clone())
}

pub(super) fn trigger() -> SlotDefinition<SelectApi, SelectTriggerProps, SelectTriggerState> {
    SlotDefinition::new(
        "trigger",
        |state: &SelectState, part: &Part<SelectTriggerProps>| SelectTriggerState {
            open: state.open,
            disabled: part.instance.is_disabled() || part.props.disabled,
            read_only: part.instance.options().read_only,
            required: part.instance.options().required,
            placeholder: state.value.is_empty(),
            invalid: part.instance.options().field.invalid,
        },
    )
    .role(Role::ComboBox)
    .keys(&[
        "ArrowDown",
        "ArrowUp",
        "alt+ArrowDown",
        "alt+ArrowUp",
        "mod+ArrowDown",
        "mod+ArrowUp",
        "ctrl+n",
        "ctrl+p",
        "Home",
        "End",
        "PageUp",
        "PageDown",
        "Enter",
        " ",
        "Escape",
        "Tab",
        "typeahead",
    ])
    .focusable(|state, part| {
        if !part.instance.is_disabled() && !part.props.disabled {
            Focusable::Tab
        } else if state.open {
            // Keep the trigger's place in tab order while the list closes.
            Focusable::Programmatic
        } else {
            Focusable::No
        }
    })
    .attrs(|state, part| {
        let api = &part.instance;
        let options = api.options();
        let labels = api.labels();
        // A trigger outside the select takes its name from its own field.
        let own = || Around::find(&part.around, None, None).props().label;
        Attrs {
            label: if part.props.named {
                own().or_else(|| name(api))
            } else {
                name(api).or_else(own)
            },
            description: unavailable(api),
            value: (!labels.is_empty()).then(|| join_labels(&labels, None, None, None)),
            placeholder: options.placeholder.clone().filter(|_| labels.is_empty()),
            expanded: Some(state.open),
            disabled: api.is_disabled() || part.props.disabled,
            ..Attrs::default()
        }
    })
    .on_key_down(|part, event, window, cx| {
        if part.instance.is_disabled() || part.props.disabled {
            if matches!(event.keystroke.key.as_str(), "escape" | "tab") {
                part.instance.list_key(event, window, cx);
            }
        } else {
            part.instance.trigger_key(event, window, cx);
        }
    })
    .on_mouse_down(|part, event, window, cx| {
        if !part.props.disabled {
            part.instance.trigger_down(event, window, cx);
        }
    })
    .on_mouse_move(|part, _, _, cx| {
        // The list's labels are ready by the time someone types on the trigger.
        if !part.instance.near_trigger.replace(true) {
            part.instance.context.notify(cx);
        }
    })
    .press(|part, press, window, cx| {
        if !part.props.disabled {
            part.instance.trigger_press(press, window, cx);
        }
    })
}

/// Whether a part's select is disabled.
#[derive(Clone, Debug, PartialEq)]
pub struct SelectLabelState {
    /// Whether the select is disabled.
    pub disabled: bool,
}

pub(super) fn label() -> SlotDefinition<SelectApi, (), SelectLabelState> {
    SlotDefinition::new("label", |_, part: &Part<()>| SelectLabelState {
        disabled: part.instance.is_disabled(),
    })
    .role(Role::Label)
    // Pressing the label focuses the trigger without opening the list.
    .on_mouse_down(|part, _, window, cx| {
        if !part.instance.is_disabled() {
            window.prevent_default();
            part.instance.focus(window, cx);
        }
    })
}

type MoreLabel = Rc<dyn Fn(usize) -> SharedString>;

/// The value's props.
#[derive(Default)]
pub struct SelectValueProps {
    pub(super) placeholder: Option<SharedString>,
    pub(super) max_labels: Option<usize>,
    pub(super) more_label: Option<MoreLabel>,
}

impl std::fmt::Debug for SelectValueProps {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SelectValueProps")
            .field("placeholder", &self.placeholder)
            .field("max_labels", &self.max_labels)
            .finish_non_exhaustive()
    }
}

/// What [`SelectValue`](super::SelectValue) shows.
#[derive(Clone, Debug, PartialEq)]
pub struct SelectValueState {
    /// The selected values.
    pub value: Vec<Value>,
    /// The selected item's label, or the labels joined with commas. Empty for none.
    pub label: SharedString,
    /// Each selected item's label, in the order they were selected.
    pub labels: Vec<SharedString>,
    /// Whether nothing is selected, so the placeholder shows.
    pub placeholder: bool,
    /// Whether the select is disabled.
    pub disabled: bool,
}

pub(super) fn value() -> SlotDefinition<SelectApi, SelectValueProps, SelectValueState> {
    SlotDefinition::new(
        "value",
        |state: &SelectState, part: &Part<SelectValueProps>| {
            let labels = part.instance.labels();
            let options = part.instance.options();
            SelectValueState {
                value: state.value.clone(),
                label: join_labels(
                    &labels,
                    part.props.max_labels,
                    part.props.more_label.as_deref(),
                    options.locale.as_deref(),
                ),
                placeholder: labels.is_empty(),
                labels,
                disabled: part.instance.is_disabled(),
            }
        },
    )
}

/// What [`SelectContent`](super::SelectContent) shows.
#[derive(Debug, Clone)]
pub struct SelectContentState {
    /// Whether the list is open.
    pub open: bool,
    /// Whether several items can be selected.
    pub multiple: bool,
    /// The data items, for rendering a virtualized list yourself.
    pub items: Option<ListData>,
    /// Whether results are loading or failed.
    pub status: AsyncOptionsStatus,
    /// The trigger's size and the room around it.
    pub geometry: PopupGeometry,
    /// How the list presents now: beside the trigger, or as a sheet.
    pub presentation: SelectPresentation,
}

fn content_state<Props>(open: bool, part: &Part<Props>) -> SelectContentState {
    let options = part.instance.options();
    SelectContentState {
        open,
        multiple: options.multiple,
        items: part.instance.shown_items(),
        status: options.status,
        geometry: part.instance.geometry(),
        presentation: if part.instance.sheet.get() {
            SelectPresentation::Sheet
        } else {
            SelectPresentation::Popover
        },
    }
}

pub(super) fn content() -> SlotDefinition<SelectApi, SelectContentProps, SelectContentState> {
    SlotDefinition::new(
        "content",
        |state: &SelectState, part: &Part<SelectContentProps>| content_state(state.open, part),
    )
    .role(Role::ListBox)
    .keys(&["ArrowDown", "ArrowUp", "Home", "End", "typeahead"])
    .attrs(|_, part| Attrs {
        label: name(&part.instance),
        ..Attrs::default()
    })
    .focusable(|_, _| Focusable::Programmatic)
    .scrolls()
    .occludes()
    .on_key_down(|part, event, window, cx| {
        if !part.instance.is_searchable() {
            part.instance.list_key(event, window, cx);
        }
    })
    .capture_key_down(|part, event, window, cx| {
        if part.instance.is_searchable() {
            part.instance.list_key(event, window, cx);
        }
    })
    .on_mouse_down_out(|part, event, window, cx| part.instance.outside_down(event, window, cx))
}

/// The list projection excludes the content's popup geometry.
#[derive(Debug, Clone)]
pub struct SelectListState {
    /// Whether the popup is open.
    pub open: bool,
    /// Whether multiple values are accepted.
    pub multiple: bool,
    /// Data currently shown by the list.
    pub items: Option<ListData>,
    /// Current loading state.
    pub status: AsyncOptionsStatus,
    /// Resolved presentation.
    pub presentation: SelectPresentation,
}
pub(super) fn list() -> SlotDefinition<SelectApi, (), SelectListState> {
    SlotDefinition::new("list", |state: &SelectState, part: &Part<()>| {
        let content = content_state(state.open, part);
        SelectListState {
            open: state.open,
            multiple: content.multiple,
            items: content.items,
            status: content.status,
            presentation: content.presentation,
        }
    })
    .scrolls()
}

/// The search field's props.
#[derive(Debug, Default)]
pub struct SelectInputProps {
    pub(super) placeholder: SharedString,
    pub(super) label: SharedString,
}

/// What [`SelectInput`](super::SelectInput) shows.
#[derive(Clone, Debug, PartialEq)]
pub struct SelectInputState {
    /// Whether the list is open.
    pub open: bool,
    /// Whether the field or root is disabled.
    pub disabled: bool,
    /// The search text.
    pub query: SharedString,
}

pub(super) fn input() -> SlotDefinition<SelectApi, SelectInputProps, SelectInputState> {
    SlotDefinition::new(
        "input",
        |state: &SelectState, part: &Part<SelectInputProps>| SelectInputState {
            disabled: part.instance.is_disabled(),
            open: state.open,
            query: state.query.clone(),
        },
    )
}

/// Makes the text field the first time, and keeps its text and the search the same.
pub(super) fn join_input(part: &Part<SelectInputProps>, window: &mut Window, cx: &mut App) {
    let api = &part.instance;
    // A hidden pass registers options for navigation and permission checks.
    // The editor belongs to the interactive popup, including its IME state.
    if !api.is_open() || api.inspecting.get() {
        return;
    }
    if api.field.borrow().is_none() {
        let props = part.props.clone();
        let input = cx.new(|cx| {
            let mut input = TextInput::new(props.label.clone(), window, cx).bare();
            input.set_placeholder(props.placeholder.clone(), cx);
            input
        });
        let select = Rc::downgrade(api);
        let changes = window.observe(&input, cx, move |input, window, cx| {
            let Some(select) = select.upgrade() else {
                return;
            };
            let text = SharedString::from(input.read(cx).value().to_owned());
            let composing = is_composing(input.read(cx))
                && crate::lists::defer_marked_text(&input, &text, window, cx);
            let restore = text != select.query();
            select.edit_query(
                text,
                how(ChangeReason::InputChange, None),
                composing,
                window,
                cx,
            );
            if restore && !composing {
                select.context.notify(cx);
            }
        });
        api.field.replace(Some(SearchField {
            input,
            _changes: changes,
        }));
    }
    // The text goes back when a change was canceled, or an owner has another.
    let input = api.field.borrow().as_ref().map(|field| field.input.clone());
    if let Some(input) = input {
        let query = api.query();
        if !is_composing(input.read(cx)) && input.read(cx).value() != query.as_ref() {
            input.update(cx, |input, cx| input.set_value(query.to_string(), cx));
        }
    }
}

/// An item's props.
#[derive(Debug)]
pub struct SelectItemProps {
    pub(super) projected: bool,
    /// Original item value.
    pub value: Value,
    pub(super) label: Option<SharedString>,
    pub(super) disabled: bool,
    pub(super) index: Option<usize>,
    pub(super) agent_confirm: Option<SharedString>,
}

/// What [`SelectItem`](super::SelectItem) shows.
#[derive(Clone, Debug, PartialEq)]
pub struct SelectItemState {
    /// Whether the item has keyboard focus or is under the pointer.
    pub highlighted: bool,
    /// Whether it is selected.
    pub selected: bool,
    /// Whether it can't be highlighted or chosen.
    pub disabled: bool,
}

/// Puts an item in the list, unless the search leaves it out.
pub(super) fn join_item(part: &Part<SelectItemProps>, text: SharedString) {
    let api = &part.instance;
    let props = &part.props;
    let key = part.handle.key();
    let label = props.label.clone().unwrap_or_else(|| {
        let text = if text.is_empty() {
            api.texts.borrow().get(key).cloned().unwrap_or_default()
        } else {
            text
        };
        crate::text::visible_label(&text).into()
    });
    let group = part
        .around
        .find::<AroundGroup>()
        .map(|group| group.0.clone());
    let item =
        crate::lists::ListItem::new(props.value.clone(), label.clone()).disabled(props.disabled);
    if let Some(group) = &group
        && !props.projected
    {
        api.members
            .borrow_mut()
            .entry(group.clone())
            .or_default()
            .insert(key.clone(), item.clone());
    }
    if props.projected || api.matches(key, &item) {
        api.listing.join(Row {
            key: key.clone(),
            value: props.value.clone(),
            label,
            disabled: props.disabled,
            group,
            index: props.index,
            pinned: false,
        });
    }
}

pub(super) fn item() -> SlotDefinition<SelectApi, SelectItemProps, SelectItemState> {
    SlotDefinition::new(
        "item",
        |state: &SelectState, part: &Part<SelectItemProps>| SelectItemState {
            highlighted: state.highlighted.as_ref() == Some(part.handle.key()),
            selected: part.instance.selected(&state.value, &part.props.value),
            disabled: part.props.disabled,
        },
    )
    .role(Role::ListBoxOption)
    .present(|_, part| part.instance.item_present(&part.handle, &part.props))
    .focusable(|_, _| Focusable::Programmatic)
    .attrs(|state, part| {
        let api = &part.instance;
        let key = part.handle.key();
        let place = part.props.index;
        let count = place.and(state.listing_size);
        Attrs {
            label: part.props.label.clone().or_else(|| api.listing.label(key)),
            description: part.props.disabled.then(|| "Unavailable".into()),
            selected: Some(part.instance.selected(&state.value, &part.props.value)),
            position_in_set: place.map(|place| place + 1),
            size_of_set: count.filter(|count| *count > 0),

            ..Attrs::default()
        }
    })
    .live(live::<SelectApi, SelectItemProps>(|state, part, attrs| {
        attrs.active_descendant =
            part.instance.is_virtual() && state.highlighted.as_ref() == Some(part.handle.key());
    }))
    .selects(crate::kernel::Selects::reader(
        SelectKey::Listing,
        "listing",
        |part| {
            let mut keys = vec![format!("item:{}", part.handle.key()).into()];
            if part.props.index.is_some() {
                keys.push("size".into());
            }
            keys
        },
        |before: &SelectState, after, moved| {
            if before.virtual_focus != after.virtual_focus
                && let Some(key) = &after.highlighted
            {
                moved(&format!("item:{key}"));
            }
            if before.listing_size != after.listing_size {
                moved("size");
            }
            for (key, value) in before.listing.iter() {
                if after.listing.get(key) != Some(value) {
                    moved(&format!("item:{key}"));
                }
            }
            for key in after.listing.keys() {
                if !before.listing.contains_key(key) {
                    moved(&format!("item:{key}"));
                }
            }
            false
        },
    ))
    .selects(selects(
        SelectKey::Labels,
        "labels",
        |_| Vec::new(),
        |_| serde_json::Value::Null,
    ))
    .selects(selects(
        SelectKey::Query,
        "query",
        |_| Vec::new(),
        |_| serde_json::Value::Null,
    ))
    .selects(selects(
        SelectKey::Value,
        "value",
        |_| Vec::new(),
        |_| serde_json::Value::Null,
    ))
    .selects(selects(
        SelectKey::Open,
        "open",
        |_| Vec::new(),
        |_| serde_json::Value::Null,
    ))
    .selects(selects::<SelectApi, SelectItemProps>(
        SelectKey::Highlighted,
        "highlighted",
        |part| vec![part.handle.key().clone()],
        |state| {
            state
                .highlighted
                .as_ref()
                .map_or(serde_json::Value::Null, |key| key.as_str().into())
        },
    ))
    .on_mouse_move(|part, event, window, cx| {
        let key = part.handle.key();
        part.instance.hover(key, event, window, cx)
    })
    .on_mouse_down(|part, _, window, _| {
        part.instance.press.set(None);
        // A press keeps focus on the trigger or in the search field, and on the
        // highlighted item when this one is disabled.
        if part.instance.is_virtual() || part.props.disabled {
            window.prevent_default();
        }
    })
    .on_mouse_up(|part, event, window, cx| {
        let key = part.handle.key();
        part.instance.release_over(key, event, window, cx)
    })
    .press_after_touch_down(owns_touch_focus)
    .press(|part, press, window, cx| {
        let key = part.handle.key();
        part.instance.item_press(key, press, window, cx)
    })
}

fn owns_touch_focus<Props>(
    part: &PartContext<SelectApi, Props>,
    window: &Window,
    cx: &App,
) -> bool {
    if part.handle.focus().is_focused(window) {
        return true;
    }
    let select = &part.instance;
    if !select.is_virtual() {
        return false;
    }
    // The native text editor has its own focus handle outside the slot map.
    select
        .field
        .borrow()
        .as_ref()
        .is_some_and(|field| field.input.read(cx).focus().is_focused(window))
        || window
            .focused(cx)
            .is_some_and(|focus| select.context.parts().own(&focus))
}

// A nested Select can inherit the outer item's scope. It may only use its own item.
fn has_item(instance: &PrimitiveInstance<SelectApi>, scope: &Scope) -> bool {
    scope
        .find::<AroundItem>()
        .is_some_and(|item| std::ptr::eq(item.owner.as_ptr(), instance))
}

/// Whether the item around a part is highlighted or selected.
fn around_item<Props>(part: &Part<Props>) -> Rc<AroundItem> {
    part.around
        .find::<AroundItem>()
        .expect("the part needs a SelectItem around it")
}

/// The indicator's props.
#[derive(Debug, Default)]
pub struct SelectItemIndicatorProps {
    pub(super) keep_mounted: bool,
}

/// What [`SelectItemIndicator`](super::SelectItemIndicator) shows.
#[derive(Clone, Debug, PartialEq)]
pub struct SelectItemIndicatorState {
    /// Whether the item is selected.
    pub selected: bool,
}

pub(super) fn item_indicator()
-> SlotDefinition<SelectApi, SelectItemIndicatorProps, SelectItemIndicatorState> {
    SlotDefinition::new(
        "item-indicator",
        |state: &SelectState, part: &Part<SelectItemIndicatorProps>| SelectItemIndicatorState {
            selected: part
                .instance
                .selected(&state.value, &around_item(part).value),
        },
    )
    .present(|state, part| {
        part.props.keep_mounted
            || part
                .instance
                .selected(&state.value, &around_item(part).value)
    })
    .requires_scope(has_item)
}

/// What [`SelectItemText`](super::SelectItemText) shows.
#[derive(Clone, Debug, PartialEq)]
pub struct SelectItemTextState {
    /// The text, in runs that match the search and runs that don't.
    pub segments: Vec<(SharedString, bool)>,
    /// Whether a run matches.
    pub matched: bool,
    /// Whether the item is highlighted.
    pub highlighted: bool,
}

/// Registers the text as the item's label, unless the item has its own.
pub(super) fn name_item(part: &Part<()>, text: SharedString) {
    let item = around_item(part);
    if item.labeled || text.is_empty() {
        return;
    }
    let api = &part.instance;
    api.listing
        .relabel(&item.key, crate::text::visible_label(&text).into());
    api.texts.borrow_mut().insert(item.key.clone(), text);
}

pub(super) fn item_text() -> SlotDefinition<SelectApi, (), SelectItemTextState> {
    SlotDefinition::new("item-text", |state: &SelectState, part: &Part<()>| {
        let key = &around_item(part).key;
        let text = part.instance.texts.borrow().get(key).cloned();
        let text = text.or_else(|| part.instance.listing.label(key));
        let segments = part.instance.segments(text.unwrap_or_default());
        SelectItemTextState {
            matched: segments.iter().any(|(_, matched)| *matched),
            segments,
            highlighted: state.highlighted.as_ref() == Some(key),
        }
    })
    .requires_scope(has_item)
}

/// What the icon parts show.
#[derive(Clone, Debug, PartialEq)]
pub struct SelectItemIconState {
    /// Whether the icon points along the text, so it flips in right-to-left text.
    pub mirror: bool,
    /// Whether the item around it is highlighted.
    pub highlighted: bool,
}

/// An icon part's props.
#[derive(Default)]
pub struct SelectItemIconProps {
    pub(super) icon: Option<super::core::IconRender>,
    pub(super) mirror: bool,
}

impl std::fmt::Debug for SelectItemIconProps {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SelectItemIconProps")
            .field("mirror", &self.mirror)
            .finish_non_exhaustive()
    }
}

pub(super) fn item_icon() -> SlotDefinition<SelectApi, SelectItemIconProps, SelectItemIconState> {
    icons::decorative(SlotDefinition::new(
        "item-icon",
        |state: &SelectState, part: &Part<SelectItemIconProps>| SelectItemIconState {
            mirror: part.props.mirror,
            highlighted: state.highlighted.as_ref() == Some(&around_item(part).key),
        },
    ))
    .props(icons::schema())
    .requires_scope(has_item)
}

pub(super) fn value_icon() -> SlotDefinition<SelectApi, (), SelectItemIconState> {
    icons::decorative(SlotDefinition::new(
        "value-icon",
        |state: &SelectState, part: &Part<()>| SelectItemIconState {
            mirror: part
                .instance
                .selected_icon(&state.value)
                .is_some_and(|icon| icon.mirror),
            highlighted: false,
        },
    ))
    .present(|state, part| part.instance.selected_icon(&state.value).is_some())
}

pub(super) fn group() -> SlotDefinition<SelectApi, (), ()> {
    SlotDefinition::new("group", |_, _: &Part<()>| ())
        .props(crate::lists::group_labels::group_schema())
        .role(Role::Group)
        .present(|_, part| part.instance.group_matches(part.handle.key()))
        .attrs(|state, part| Attrs {
            label: state.group_names.get(part.handle.key()).cloned(),
            ..Attrs::default()
        })
}

/// Name a group explicitly when its label lives outside the group.
#[derive(Debug, Default)]
pub struct SelectGroupLabelProps {
    /// Identity of the labelled group.
    pub group: Option<SharedString>,
}
pub(super) fn group_label() -> SlotDefinition<SelectApi, SelectGroupLabelProps, ()> {
    SlotDefinition::new("group-label", |_, _: &Part<SelectGroupLabelProps>| ())
        .props(crate::lists::group_labels::heading_schema())
        .bind_rendered_text()
        .bind_native(crate::lists::group_labels::keep)
}

pub(super) fn separator() -> SlotDefinition<SelectApi, (), ()> {
    // Nothing separates results, so a search hides it.
    SlotDefinition::new("separator", |_, _: &Part<()>| ())
        .present(|_, part| !part.instance.is_searching())
}

/// What [`SelectEmpty`](super::SelectEmpty) shows.
#[derive(Clone, Debug, PartialEq)]
pub struct SelectEmptyState {
    /// Whether no rows matched.
    pub empty: bool,
    /// Whether another result is pending.
    pub loading: bool,
    /// Whether results are loading or failed.
    pub status: AsyncOptionsStatus,
    /// The search text.
    pub query: SharedString,
}

pub(super) fn empty() -> SlotDefinition<SelectApi, (), SelectEmptyState> {
    SlotDefinition::new("empty", |state: &SelectState, part: &Part<()>| {
        SelectEmptyState {
            empty: part.instance.listing.settled_len() == 0,
            loading: part.instance.options().status == AsyncOptionsStatus::Loading,
            status: part.instance.options().status,
            query: state.query.clone(),
        }
    })
    .role(Role::Status)
    .present(|_, part| {
        part.instance.listing.settled_len() == 0
            && part.instance.options().status != AsyncOptionsStatus::Loading
    })
}

/// What [`SelectStatus`](super::SelectStatus) shows.
#[derive(Clone, Debug, PartialEq)]
pub struct SelectStatusState {
    /// Whether another result is pending.
    pub loading: bool,
    /// Whether results are loading or failed.
    pub status: AsyncOptionsStatus,
    /// How many items match.
    pub count: usize,
}

pub(super) fn status() -> SlotDefinition<SelectApi, (), SelectStatusState> {
    SlotDefinition::new("status", |_, part: &Part<()>| SelectStatusState {
        loading: part.instance.options().status == AsyncOptionsStatus::Loading,
        status: part.instance.options().status,
        count: part.instance.listing.settled_len(),
    })
    .role(Role::Status)
}

/// The clear button's props.
#[derive(Debug, Default)]
pub struct SelectClearProps {
    pub(super) keep_mounted: bool,
}

/// What [`SelectClear`](super::SelectClear) shows.
#[derive(Clone, Debug, PartialEq)]
pub struct SelectClearState {
    /// Whether the value can't be cleared.
    pub disabled: bool,
}

pub(super) fn clear() -> SlotDefinition<SelectApi, SelectClearProps, SelectClearState> {
    SlotDefinition::new("clear", |_, part: &Part<SelectClearProps>| {
        SelectClearState {
            disabled: part.instance.is_locked(),
        }
    })
    .role(Role::Button)
    .present(|state, part| {
        part.props.keep_mounted || (!state.value.is_empty() && !part.instance.is_locked())
    })
    .focusable(|_, part| {
        if part.instance.is_disabled() {
            Focusable::No
        } else {
            Focusable::Tab
        }
    })
    // It often sits over the trigger, which would hear the press too.
    .occludes()
    .press(|part, press, window, cx| part.instance.clear_press(press, window, cx))
}

/// What [`SelectArrow`](super::SelectArrow) shows.
#[derive(Clone, Debug, PartialEq)]
pub struct SelectArrowState {
    /// Whether the list is open.
    pub open: bool,
    /// Which side of the trigger the list is on, and the room there.
    pub geometry: PopupGeometry,
    /// The arrow's place along the list's edge.
    pub offset: Pixels,
}

pub(super) fn arrow() -> SlotDefinition<SelectApi, (), SelectArrowState> {
    SlotDefinition::new("arrow", |state: &SelectState, part: &Part<()>| {
        SelectArrowState {
            open: state.open,
            geometry: part.instance.geometry(),
            offset: part
                .instance
                .arrow_offset(part.handle.bounds().unwrap_or_default().size),
        }
    })
    .present(|_, part| {
        part.instance.options().presentation != SelectPresentation::Sheet
            && !part.instance.sheet.get()
    })
}

pub use crate::lists::ListSelectAllState as SelectSelectAllState;
pub(super) fn select_all_key(around: &Scope) -> SharedString {
    let group = around.find::<AroundGroup>();
    crate::lists::select_all_key(group.as_ref().map(|group| group.0.as_ref()))
}

/// Puts the option in the list, where arrows and typing find it.
pub(super) fn join_select_all(part: &Part<()>, text: SharedString) {
    if part.instance.options().multiple {
        let key = part.handle.key().clone();
        part.instance.listing.join(Row {
            value: key.clone().into(),
            key,
            label: text,
            disabled: false,
            group: None,
            index: None,
            pinned: true,
        });
    }
}

fn select_all_state(part: &Part<()>) -> SelectSelectAllState {
    let key = part.handle.key().clone();
    // The items it covers come after it, so this frame doesn't know them yet.
    let rows = part.instance.listing.settled();
    let covered = part.instance.covered(
        key[SELECT_ALL.len()..]
            .strip_prefix(':')
            .unwrap_or_default(),
        rows,
    );
    let state = part.instance.state();
    let selected = covered
        .iter()
        .filter(|row| part.instance.selected(&state.value, &row.value))
        .count();
    SelectSelectAllState {
        checked: selected > 0 && selected == covered.len(),
        indeterminate: selected > 0 && selected < covered.len(),
        highlighted: state.highlighted.as_ref() == Some(&key),
        disabled: covered.is_empty() || part.instance.is_locked(),
    }
}

pub(super) fn select_all() -> SlotDefinition<SelectApi, (), SelectSelectAllState> {
    SlotDefinition::new("select-all", |_, part: &Part<()>| select_all_state(part))
        .role(Role::ListBoxOption)
        .present(|_, part| part.instance.options().multiple)
        .focusable(|_, _| Focusable::Programmatic)
        .attrs(|_, part| {
            let state = select_all_state(part);
            Attrs {
                label: part.instance.listing.label(part.handle.key()),
                selected: Some(state.checked),
                toggled: Some(if state.indeterminate {
                    Toggled::Mixed
                } else {
                    state.checked.into()
                }),
                active_descendant: part.instance.is_virtual() && state.highlighted,
                ..Attrs::default()
            }
        })
        .on_mouse_move(|part, event, window, cx| {
            part.instance.hover(part.handle.key(), event, window, cx)
        })
        .on_mouse_down(|part, _, window, _| {
            part.instance.press.set(None);
            if part.instance.is_virtual() {
                window.prevent_default();
            }
        })
        .press_after_touch_down(owns_touch_focus)
        .press(|part, press, window, cx| {
            part.instance
                .item_press(part.handle.key(), press, window, cx)
        })
}

/// What the scroll arrows show.
#[derive(Clone, Debug, PartialEq)]
pub struct SelectScrollArrowState {
    /// Whether the list can scroll that way.
    pub visible: bool,
}

pub(super) fn scroll_arrow<const DOWN: bool>()
-> SlotDefinition<SelectApi, (), SelectScrollArrowState> {
    let name = if DOWN {
        "scroll-down-arrow"
    } else {
        "scroll-up-arrow"
    };
    SlotDefinition::new(name, |_, part: &Part<()>| SelectScrollArrowState {
        visible: part.instance.can_scroll(DOWN),
    })
    .present(|_, part| part.instance.can_scroll(DOWN))
    // The list scrolls while the pointer rests on the arrow.
    .on_mouse_move(|part, _, window, cx| {
        super::core::scroll_while_over::<DOWN>(&part.instance, &part.handle, window, cx)
    })
}
