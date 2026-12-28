use super::*;
use crate::{
    lists::{ListEmptyState, ListStatusState},
    platform::{Align, Side},
};

/// Settings for the suggestion popup.
#[derive(Clone, Debug, Default)]
pub struct ComboboxContentProps {
    /// Placement relative to the editable field.
    pub side: Option<Side>,
    /// Alignment along the chosen edge.
    pub align: Option<Align>,
    /// Gap from the anchor.
    #[doc(alias = "sideOffset")]
    pub side_offset: Option<Pixels>,
    /// Offset along the alignment axis.
    #[doc(alias = "alignOffset")]
    pub align_offset: Option<Pixels>,
    /// Padding at the window edge.
    #[doc(alias = "collisionPadding")]
    pub collision_padding: Option<Pixels>,
    /// Padding between the arrow and the corners.
    #[doc(alias = "arrowPadding")]
    pub arrow_padding: Option<Pixels>,
    /// Override the measured editor anchor.
    pub anchor: Option<Anchor>,
    /// Keeps the popup children mounted while hidden.
    #[doc(alias = "keepMounted")]
    pub keep_mounted: bool,
    /// Slide and fade in the results over this duration. Opening completion
    /// waits for this transition unless the list closes first.
    pub enter_duration: Duration,
    /// Fade out the mounted results for this duration after closing.
    pub exit_duration: Duration,
}

/// Data available from the popup content.
#[derive(Clone, Debug)]
pub struct ComboboxContentState {
    /// Current filtered items in display order.
    pub items: ListData,
    /// Whether the list permits multiple selections.
    pub multiple: bool,
    /// Whether the content is visible.
    pub open: bool,
    /// Current presentation.
    pub presentation: Presentation,
    /// Whether results are still loading or failed.
    pub status: AsyncOptionsStatus,
}

/// The content view's list receives the same state.
pub type ComboboxListState = ComboboxContentState;

/// The interactive content slot.
#[derive(Debug)]
pub struct ComboboxContent;

impl ComboboxContent {
    pub(super) fn bind(
        combo: &Combobox,
        window: &mut Window,
        cx: &mut App,
        render: impl Fn(ComboboxContentState) -> Div + 'static,
    ) -> Option<gpui::AnyElement> {
        let props = combo.parts.content_props.clone();
        let duration = props.enter_duration;
        let session = combo.popup.session();
        let anchor_bounds = combo.bounds.clone();
        combo
            .popup
            .set_trigger_anchor(Anchor::Virtual(VirtualAnchor::Rect(Rc::new(move || {
                anchor_bounds.get()
            }))));
        let items = combo
            .displayed_results
            .as_ref()
            .filter(|_| !combo.is_open() && combo.popup.state().mounted)
            .map_or_else(
                || combo.list.read(cx).items(),
                |displayed| displayed.items.clone(),
            );
        let multiple = combo.options.multiple;
        let status = combo.options.status;
        popup_content(
            &combo.popup,
            combo.content_focus.clone(),
            PopupContentProps {
                anchor: props.anchor,
                side: props.side,
                align: props.align.or(Some(Align::Start)),
                side_offset: props.side_offset,
                align_offset: props.align_offset,
                collision_padding: props.collision_padding,
                arrow_padding: props.arrow_padding,
                keep_mounted: props.keep_mounted,
                label: if combo.popup.state().presentation == Presentation::Sheet {
                    combo.trigger_label().cloned()
                } else {
                    None
                },
                initial_focus: if combo.popup_editor() && !window.last_input_was_touch() {
                    combo
                        .editor
                        .as_ref()
                        .map_or(PopupFocusTarget::None, |editor| {
                            PopupFocusTarget::Handle(gpui::Focusable::focus_handle(
                                editor.read(cx),
                                cx,
                            ))
                        })
                } else {
                    PopupFocusTarget::None
                },
                final_focus: Some(if combo.popup_editor() {
                    PopupFocusTarget::Handle(combo.trigger_target())
                } else {
                    PopupFocusTarget::None
                }),
            },
            window,
            cx,
            move |state| {
                let panel = render(ComboboxContentState {
                    items: items.clone(),
                    multiple,
                    open: state.open,
                    presentation: state.presentation,
                    status,
                });
                if !state.open || duration.is_zero() {
                    return panel;
                }
                use gpui::AnimationExt as _;
                div().child(panel.with_animation(
                    ("combo-enter", session),
                    gpui::Animation::new(duration),
                    |panel, progress| {
                        panel
                            .relative()
                            .top(gpui::px(-4. * (1. - progress)))
                            .opacity(progress)
                    },
                ))
            },
        )
    }
}

/// State of the native editable field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ComboboxInputState {
    /// Whether input is disabled.
    pub disabled: bool,
    /// Whether the popup is open.
    pub open: bool,
    /// Whether the input ignores edits.
    #[doc(alias = "readOnly")]
    pub read_only: bool,
    /// Whether native form submission requires a value.
    pub required: bool,
}

/// The native input slot.
#[derive(Debug)]
pub struct ComboboxInput;
impl ComboboxInput {
    /// Applies the combobox state to its native editor.
    #[must_use]
    pub fn bind(input: Input, state: ComboboxInputState) -> Input {
        input
            .disabled(state.disabled)
            .read_only(state.read_only)
            .required(state.required)
    }
}

/// The trigger shows the editable field's open and disabled state.
pub type ComboboxTriggerState = ComboboxInputState;

/// A button that toggles the suggestion popup.
#[derive(Debug)]
pub struct ComboboxTrigger;
impl ComboboxTrigger {
    /// Wires an app-drawn Button to the mounted combobox.
    #[must_use]
    pub fn bind(
        button: crate::button::Button,
        state: ComboboxTriggerState,
        controller: ComboboxController,
    ) -> crate::button::Button {
        Self::bind_button(button, state, move || controller.entity())
    }

    pub(super) fn bind_button(
        button: crate::button::Button,
        state: ComboboxTriggerState,
        root: impl Fn() -> Option<Entity<Combobox>> + 'static,
    ) -> crate::button::Button {
        button
            .disabled(state.disabled)
            .keep_focus_on_press()
            .on_native_press(move |_, press, window, cx| {
                let Some(root) = root() else { return };
                root.update(cx, |combo, cx| {
                    if !combo.popup_editor() {
                        combo.focus(window, cx);
                    }
                    combo.toggle(
                        ComboboxChangeOptions {
                            reason: Some(ComboboxOpenChangeReason::TriggerPress),
                            event: press
                                .event
                                .map(|click| InputEvent::from_click(click, press.source)),
                        },
                        window,
                        cx,
                    );
                });
            })
    }
}

/// Whether the popup arrow belongs to an open popup.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ComboboxArrowState {
    /// Whether the popup is showing.
    pub open: bool,
}

/// A decorative arrow pointing towards the field.
#[derive(Debug)]
pub struct ComboboxArrow;
impl ComboboxArrow {
    /// Renders the app's arrow with the current state in popover presentation.
    #[must_use]
    pub fn bind(
        combo: &Combobox,
        render: impl FnOnce(ComboboxArrowState) -> Div,
    ) -> gpui::AnyElement {
        // An adapter can bind an explicit sheet before the Combobox entity
        // renders and configures its popup.
        if combo.options.presentation == Some(ComboboxPresentation::Sheet) {
            return gpui::Empty.into_any_element();
        }
        crate::popups::popup_arrow(&combo.popup, |state| {
            render(ComboboxArrowState { open: state.open }).into_any_element()
        })
    }
}

/// The empty results message state.
pub type ComboboxEmptyState = ListEmptyState;

/// The native field's results status state.
pub type ComboboxStatusState = ListStatusState;

/// The message drawn while no results match.
#[derive(Debug)]
pub struct ComboboxEmpty;
impl ComboboxEmpty {
    /// Renders an empty message only when the engine has no matching option.
    #[must_use]
    pub fn bind(
        state: ComboboxEmptyState,
        render: impl FnOnce(ComboboxEmptyState) -> Div,
    ) -> Option<Div> {
        state
            .empty
            .then(|| div().child(render(state).id("combobox-empty").role(Role::Status)))
    }
}

/// Counts results using a native status role.
#[derive(Debug)]
pub struct ComboboxStatus;
impl ComboboxStatus {
    /// Renders the status with native announcement semantics.
    #[must_use]
    pub fn bind(
        state: ComboboxStatusState,
        render: impl FnOnce(ComboboxStatusState) -> Div,
    ) -> gpui::AnyElement {
        render(state)
            .id("combobox-status")
            .role(Role::Status)
            .into_any_element()
    }
}

/// The scrollable result list slot.
#[derive(Debug)]
pub struct ComboboxList;
impl ComboboxList {
    pub(super) fn surface(element: Div) -> gpui::Stateful<Div> {
        element.id("combobox-list").role(Role::ListBox)
    }

    /// Tracks native scrolling and exposes the listbox role.
    #[must_use]
    pub fn bind(element: Div, scroll: &ScrollHandle) -> gpui::Stateful<Div> {
        Self::surface(element)
            .overflow_y_scroll()
            .track_scroll(scroll)
    }
}

/// Names a group when building the list's data.
#[derive(Clone, Debug, Default)]
pub struct ComboboxGroupLabelProps {
    /// The group name.
    pub group: Option<SharedString>,
}

macro_rules! structure {
    ($ty:ident, $doc:literal, $id:literal, $role:ident) => {
        #[doc = $doc]
        #[derive(Debug)]
        pub struct $ty;
        impl $ty {
            /// Renders the app-provided content with the slot's native role.
            #[must_use]
            pub fn bind(element: Div) -> gpui::Stateful<Div> {
                element.id($id).role(Role::$role)
            }
        }
    };
}
structure!(
    ComboboxGroup,
    "A group of related options.",
    "combobox-group",
    Group
);
structure!(
    ComboboxGroupLabel,
    "A heading for a group of options.",
    "combobox-group-label",
    Heading
);
structure!(
    ComboboxHeader,
    "Content shown before scrollable results.",
    "combobox-header",
    Group
);
structure!(
    ComboboxLabel,
    "A label for the editable field.",
    "combobox-label",
    Label
);
structure!(
    ComboboxSeparator,
    "A separator between result groups.",
    "combobox-separator",
    Splitter
);

/// The optional sheet viewport.
#[derive(Debug)]
pub struct ComboboxViewport;

impl ComboboxViewport {
    /// Wraps standalone sheet content. The content slot already supplies this viewport.
    pub fn bind(presentation: Presentation, element: impl gpui::IntoElement) -> gpui::AnyElement {
        crate::popups::popup_viewport(presentation, element)
    }
}

/// Inputs to a list option.
#[derive(Clone, Debug)]
pub struct ComboboxItemProps {
    /// Its application value.
    pub value: Value,
    /// Text used for matching and display.
    pub label: Option<SharedString>,
    /// Additional words used for matching.
    pub keywords: Vec<SharedString>,
    /// Whether the option cannot be chosen.
    pub disabled: bool,
    /// Its full-list data index when rendered separately.
    pub index: Option<usize>,
}

/// A result option. The root binds activation and highlight to this part.
#[derive(Debug)]
pub struct ComboboxItem;
impl ComboboxItem {
    /// Renders the option's native role and state on an app-supplied element.
    #[must_use]
    pub fn bind(element: Div, key: SharedString, state: &ComboboxItemState) -> gpui::Stateful<Div> {
        element
            .id(key)
            .role(Role::ListBoxOption)
            .aria_label(state.label.clone())
            .aria_selected(state.selected)
            .when(state.disabled, |item| {
                item.a11y_synthetic_children(|tree| tree.parent_node().set_disabled())
            })
            .when(state.highlighted, |element| {
                element.aria_active_descendant()
            })
    }
}

/// Whether the checkmark stays mounted while its option is unselected.
#[derive(Clone, Copy, Debug, Default)]
pub struct ComboboxItemIndicatorProps {
    /// Keeps the element in layout for transitions.
    #[doc(alias = "keepMounted")]
    pub keep_mounted: bool,
}

/// Checkmark render state.
#[derive(Clone, Copy, Debug)]
pub struct ComboboxItemIndicatorState {
    /// Whether this option is selected.
    pub selected: bool,
}

/// A checkmark or other selection indicator inside an item.
#[derive(Debug)]
pub struct ComboboxItemIndicator;
impl ComboboxItemIndicator {
    /// Renders an indicator if the item is selected or kept mounted.
    #[must_use]
    pub fn bind(
        selected: bool,
        props: ComboboxItemIndicatorProps,
        render: impl FnOnce(ComboboxItemIndicatorState) -> Div,
    ) -> Option<Div> {
        (selected || props.keep_mounted).then(|| render(ComboboxItemIndicatorState { selected }))
    }
}

/// Text fragments exposed to a custom result renderer.
pub type ComboboxItemTextState = crate::lists::ListItemTextState;

/// Matches an option's text against the current query.
#[derive(Debug)]
pub struct ComboboxItemText;
impl ComboboxItemText {
    /// Returns the matched and unmatched text fragments.
    #[must_use]
    pub fn state(label: &str, query: &str, mode: crate::text::MatchMode) -> ComboboxItemTextState {
        let ranges = crate::text::match_ranges(label, query, mode);
        ComboboxItemTextState {
            matched: !ranges.is_empty(),
            segments: crate::text::match_segments(label, &ranges)
                .into_iter()
                .map(|segment| (segment.text.to_owned().into(), segment.r#match))
                .collect(),
        }
    }
}

/// Icon render options.
pub type ComboboxItemIconProps = crate::lists::ItemIconProps;
/// Icon render state.
pub type ComboboxItemIconState = crate::lists::ItemIconState;

/// Decorative icon inside an item.
#[derive(Debug)]
pub struct ComboboxItemIcon;
impl ComboboxItemIcon {
    /// Renders an icon using its mirror setting.
    #[must_use]
    pub fn bind(
        props: ComboboxItemIconProps,
        render: impl FnOnce(ComboboxItemIconState) -> Div,
    ) -> Div {
        let artwork = render(ComboboxItemIconState {
            mirror: props.mirror,
        });
        div().child(crate::lists::icons::graphic("combobox-item-icon", artwork))
    }
}

/// Inputs to a selected chip.
#[derive(Clone, Debug)]
pub struct ComboboxChipProps {
    /// The selected value represented by the chip.
    pub value: Value,
}

/// Chip removal takes the enclosing chip value, or an explicit value.
pub type ComboboxChipRemoveProps = ComboboxChipProps;
/// State handed to the chip removal renderer.
pub type ComboboxChipRemoveState = ComboboxClearState;

/// Describes a chip's selected value.
#[derive(Debug)]
pub struct ComboboxChip;
impl ComboboxChip {
    /// Resolves the chip label and disabled state through the combobox.
    #[must_use]
    pub fn state(combo: &Combobox, props: ComboboxChipProps) -> ComboboxChipState {
        ComboboxChipState {
            label: value_label(&combo.options, &props.value),
            value: props.value,
            disabled: combo.is_disabled() || combo.options.read_only,
        }
    }
}

/// Container for the chips when multiple values are selected.
#[derive(Debug)]
pub struct ComboboxChips;
impl ComboboxChips {
    /// Renders the chip container and its app-defined layout.
    #[must_use]
    pub fn bind(element: Div) -> gpui::Stateful<Div> {
        element.id("combobox-chips").role(Role::Toolbar)
    }
}

/// The values hidden by the available chip width.
#[derive(Clone, Debug)]
pub struct ComboboxChipsOverflowState {
    /// Number of chips that do not fit.
    pub count: usize,
    /// Labels of the omitted values.
    pub labels: Vec<SharedString>,
}

/// Renders a summary of selected chips that do not fit.
#[derive(Debug)]
pub struct ComboboxChipsOverflow;
impl ComboboxChipsOverflow {
    /// Produces the state for the app's measured number of visible chips.
    #[must_use]
    pub fn state(combo: &Combobox, visible_count: usize) -> ComboboxChipsOverflowState {
        let labels: Vec<_> = combo
            .selected
            .values()
            .iter()
            .skip(visible_count)
            .map(|value| value_label(&combo.options, value))
            .collect();
        ComboboxChipsOverflowState {
            count: labels.len(),
            labels,
        }
    }
}

/// Options for the value clear button.
#[derive(Clone, Copy, Debug, Default)]
pub struct ComboboxClearProps {
    /// Keeps the clear button mounted with no value.
    #[doc(alias = "keepMounted")]
    pub keep_mounted: bool,
}

/// Whether the clear or chip removal action is available.
#[derive(Clone, Copy, Debug)]
pub struct ComboboxClearState {
    /// Whether the root refuses interaction.
    pub disabled: bool,
}

/// A button clearing the native input and the selected value.
#[derive(Debug)]
pub struct ComboboxClear;
impl ComboboxClear {
    /// Wires an app-drawn Button to the root.
    #[must_use]
    pub fn bind(
        button: crate::button::Button,
        state: ComboboxClearState,
        props: ComboboxClearProps,
        controller: ComboboxController,
        cx: &App,
    ) -> Option<crate::button::Button> {
        let root = controller.entity();
        let root = root.as_ref().map(|combo| combo.read(cx));
        let disabled = state.disabled || root.is_some_and(|combo| !combo.editable());
        let present = root.is_some_and(|combo| {
            !combo.get_value().values().is_empty() || !combo.get_query().is_empty()
        });
        (props.keep_mounted || (!disabled && present)).then(|| {
            button
                .disabled(disabled)
                .keep_focus_on_press()
                .on_click(move |_, window, cx| {
                    controller.clear(
                        ComboboxChangeOptions {
                            reason: Some(ComboboxValueChangeReason::ClearPress),
                            event: None,
                        },
                        window,
                        cx,
                    );
                    controller.focus(window, cx);
                })
        })
    }
}

/// Props of the selected value summary.
#[derive(Clone, Default)]
pub struct ComboboxValueProps {
    /// Maximum number of labels to list before a summary.
    #[doc(alias = "maxLabels")]
    pub max_labels: Option<usize>,
    /// Formats the number of labels that do not fit.
    #[doc(alias = "getMoreLabel")]
    pub get_more_label: Option<Rc<dyn Fn(usize) -> SharedString>>,
}
impl fmt::Debug for ComboboxValueProps {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ComboboxValueProps")
            .field("max_labels", &self.max_labels)
            .finish_non_exhaustive()
    }
}

/// Content shown by the selected value summary.
#[derive(Clone, Debug)]
pub struct ComboboxValueState {
    /// Original application value.
    pub value: ComboboxSelection,
    /// Composed label using the displayed labels.
    pub label: Option<SharedString>,
    /// Individual labels in selection order.
    pub labels: Vec<SharedString>,
}

impl ComboboxValueState {
    /// Resolves the summary from the root's value and label callback.
    #[must_use]
    pub fn read(combo: &Combobox, props: &ComboboxValueProps) -> Self {
        let labels = combo
            .selected
            .values()
            .iter()
            .map(|value| value_label(&combo.options, value))
            .collect::<Vec<_>>();
        let label = crate::lists::join_labels(
            &labels,
            props.max_labels,
            props.get_more_label.as_deref(),
            combo.options.locale.as_deref(),
        );
        Self {
            value: combo.selected.clone(),
            label: (!labels.is_empty()).then_some(label),
            labels,
        }
    }
}

/// Metadata of the mounted combobox and its native slots.
#[derive(Debug)]
pub struct ComboboxPrimitive;

impl ComboboxPrimitive {
    /// Attribute readers produce an `Option` of [`ListFilter`], [`ComboboxModal`]
    /// or [`ComboboxAutoHighlight`]. A missing attribute leaves the default in effect.
    #[must_use]
    pub fn options() -> crate::kernel::PropSchema {
        use crate::kernel::{PropKind, PropSchema, PropSpec};
        PropSchema::default()
            .with("value", PropKind::String)
            .with("defaultValue", PropKind::String)
            .with("onValueChange", PropKind::Callback)
            .with("query", PropKind::String)
            .with("defaultQuery", PropKind::String)
            .with("onQueryChange", PropKind::Callback)
            .with("open", PropKind::Boolean)
            .with("defaultOpen", PropKind::Boolean)
            .with("onOpenChange", PropKind::Callback)
            .with("onOpenChangeComplete", PropKind::Callback)
            .with("multiple", PropKind::Boolean)
            .with("maxSelected", PropKind::Number)
            .with("items", PropKind::Value)
            .with("emptyItems", PropKind::Value)
            .with(
                "filter",
                PropSpec::Parse(|raw| Box::new(raw.map(ListFilter::attribute))),
            )
            .with("itemToValue", PropKind::Value)
            .with("itemToLabel", PropKind::Value)
            .with("isItemEqualToValue", PropKind::Value)
            .with(
                "autoHighlight",
                PropSpec::Parse(|raw| {
                    Box::new(raw.map(|value| match value {
                        "always" => ComboboxAutoHighlight::Always,
                        "selected" => ComboboxAutoHighlight::Selected,
                        "false" => ComboboxAutoHighlight::Off,
                        _ => ComboboxAutoHighlight::OnQuery,
                    }))
                }),
            )
            .with("keepQuery", PropKind::Boolean)
            .with("allowCustomValue", PropKind::Boolean)
            .with("pendingAnnouncement", PropKind::String)
            .with("status", PropKind::String)
            .with("onHighlight", PropKind::Callback)
            .with("onLoadMore", PropKind::Callback)
            .with("announcement", PropKind::Value)
            .with("loop", PropKind::Boolean)
            .with(
                "modal",
                PropSpec::Parse(|raw| Box::new(raw.map(ComboboxModal::attribute))),
            )
            .with("presentation", PropKind::String)
            .with("disabled", PropKind::Boolean)
            .with("readOnly", PropKind::Boolean)
            .with("required", PropKind::Boolean)
            .with("name", PropKind::String)
            .with("form", PropKind::String)
            .with("controller", PropKind::Value)
            .with("dismissible", PropKind::Boolean)
            .with("onDismissAttempt", PropKind::Callback)
            .with("debug", PropKind::Boolean)
    }

    /// The native slots, in their upstream order.
    #[must_use]
    pub const fn slots() -> &'static [&'static str] {
        &[
            "root",
            "label",
            "input",
            "trigger",
            "content",
            "viewport",
            "header",
            "list",
            "item",
            "item-text",
            "item-indicator",
            "group",
            "group-label",
            "separator",
            "empty",
            "status",
            "clear",
            "value",
            "arrow",
            "chips",
            "chip",
            "chip-remove",
            "chips-overflow",
            "create",
            "item-icon",
            "value-icon",
            "select-all",
        ]
    }
}

/// Calculates an item slot's match text.
#[doc(alias = "comboboxItemText")]
pub const COMBOBOX_ITEM_TEXT: fn(&str, &str, crate::text::MatchMode) -> ComboboxItemTextState =
    ComboboxItemText::state;

/// Calculates the selected value summary.
#[doc(alias = "comboboxValue")]
pub const COMBOBOX_VALUE: fn(&Combobox, &ComboboxValueProps) -> ComboboxValueState =
    ComboboxValueState::read;

/// Asynchronous creation of a matching option.
pub type ComboboxCreateAction = dyn Fn(
    SharedString,
) -> std::pin::Pin<
    Box<dyn std::future::Future<Output = Result<Option<Value>, SharedString>>>,
>;

/// Inputs to the create option.
#[derive(Clone)]
pub struct ComboboxCreateProps {
    /// Minimum trimmed query length in UTF-16 code units, as in JavaScript.
    #[doc(alias = "minLength")]
    pub min_length: usize,
    /// Resolves the new option value. A returned error stays available for retry.
    #[doc(alias = "onCreate")]
    pub on_create: Rc<ComboboxCreateAction>,
}
impl fmt::Debug for ComboboxCreateProps {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ComboboxCreateProps")
            .field("min_length", &self.min_length)
            .finish_non_exhaustive()
    }
}

/// State of the create option.
#[derive(Clone, Debug)]
pub struct ComboboxCreateState {
    /// Trimmed application query.
    pub query: SharedString,
    /// Whether the option is highlighted.
    pub highlighted: bool,
    /// Whether its creation request is running.
    pub pending: bool,
    /// The last error returned by creation.
    pub error: Option<SharedString>,
}

/// An option offering to create a value from the editable query.
#[derive(Debug)]
pub struct ComboboxCreate;
impl ComboboxCreate {
    /// Whether the query is eligible for creation.
    #[must_use]
    pub fn present(props: &ComboboxCreateProps, query: &str, exact_match: bool) -> bool {
        let query = query.trim();
        !exact_match && !query.is_empty() && query.encode_utf16().count() >= props.min_length
    }

    /// Binds the native role and highlight to the create option.
    #[must_use]
    pub fn bind(state: &ComboboxCreateState, element: Div) -> gpui::Stateful<Div> {
        element
            .id("combobox-create")
            .role(Role::ListBoxOption)
            .aria_selected(false)
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .when(state.pending, |element| {
                element.a11y_synthetic_children(|tree| {
                    let node = tree.parent_node();
                    node.set_disabled();
                    node.set_busy();
                })
            })
            .when(state.highlighted, |element| {
                element.aria_active_descendant()
            })
    }
}

type CreatePresence = fn(&ComboboxCreateProps, &str, bool) -> bool;
/// The creation slot's presence feature.
#[doc(alias = "comboboxCreate")]
pub const COMBOBOX_CREATE: CreatePresence = ComboboxCreate::present;

/// Selection state of the enabled items covered by the select-all option.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ComboboxSelectAllState {
    /// Every enabled value is selected.
    pub checked: bool,
    /// The option cannot change selection.
    pub disabled: bool,
    /// The option is highlighted.
    pub highlighted: bool,
    /// Some enabled values are selected.
    pub indeterminate: bool,
}

/// Selects or clears the enabled items in the result list.
#[derive(Debug)]
pub struct ComboboxSelectAll;
impl ComboboxSelectAll {
    /// Describes the state of the selection across the current results.
    #[must_use]
    pub fn state(combo: &Combobox, cx: &App) -> ComboboxSelectAllState {
        Self::scoped_state(
            combo,
            &SelectAllScope::All,
            &combo.list.read(cx).visible_rows(),
        )
    }

    pub(super) fn scoped_state(
        combo: &Combobox,
        scope: &SelectAllScope,
        rows: &[crate::lists::Row],
    ) -> ComboboxSelectAllState {
        let covered = rows.iter().filter(|row| scope.covers(row));
        let count = covered.clone().count();
        let selected = covered
            .filter(|row| {
                combo
                    .options
                    .control
                    .selected(combo.selected.values(), &row.value)
            })
            .count();
        ComboboxSelectAllState {
            checked: count > 0 && selected == count,
            indeterminate: selected > 0 && selected < count,
            disabled: !combo.options.multiple
                || combo.is_disabled()
                || combo.options.read_only
                || count == 0
                || (selected < count
                    && combo
                        .options
                        .max_selected
                        .is_some_and(|max| combo.selected.values().len() + count - selected > max)),
            highlighted: combo.select_all_highlighted.borrow().as_ref() == Some(scope),
        }
    }

    /// Binds a button to selection across the currently filtered results.
    #[must_use]
    pub fn bind(
        button: crate::button::Button,
        state: ComboboxSelectAllState,
        controller: ComboboxController,
    ) -> crate::button::Button {
        button
            .disabled(state.disabled)
            .on_click(move |details, _, cx| {
                if let Some(root) = controller.entity() {
                    crate::kernel::with_source(details.source, || {
                        root.update(cx, |combo, cx| {
                            combo.toggle_scoped_all(&SelectAllScope::All, None, cx);
                        });
                    });
                }
            })
    }
}

type SelectAllState = fn(&Combobox, &App) -> ComboboxSelectAllState;
/// The select-all option's state feature.
#[doc(alias = "comboboxSelectAll")]
pub const COMBOBOX_SELECT_ALL: SelectAllState = ComboboxSelectAll::state;

/// The selected value summary part.
#[derive(Debug)]
pub struct ComboboxValue;
impl ComboboxValue {
    /// Displays the current label or app-provided content for the selection.
    #[must_use]
    pub fn bind(
        combo: &Combobox,
        props: &ComboboxValueProps,
        render: impl FnOnce(ComboboxValueState) -> Div,
    ) -> Div {
        render(ComboboxValueState::read(combo, props))
    }
}

/// The selected value's decorative icon.
#[derive(Debug)]
pub struct ComboboxValueIcon;
impl ComboboxValueIcon {
    /// Renders an icon only when exactly one item is selected and the application supplies one.
    #[must_use]
    pub fn bind(combo: &Combobox, render: impl FnOnce(&Value) -> Option<Div>) -> Option<Div> {
        let [value] = combo.selected.values() else {
            return None;
        };
        let artwork = render(value)?;
        Some(div().child(crate::lists::icons::graphic("combobox-value-icon", artwork)))
    }
}

type ArrowFeature = fn(&Combobox, fn(ComboboxArrowState) -> Div) -> gpui::AnyElement;
/// The arrow slot's popup binding.
#[doc(alias = "comboboxArrow")]
pub const COMBOBOX_ARROW: ArrowFeature = ComboboxArrow::bind;
/// The chip group's native accessibility binding.
#[doc(alias = "comboboxChips")]
pub const COMBOBOX_CHIPS: fn(Div) -> gpui::Stateful<Div> = ComboboxChips::bind;
type ClearFeature = fn(
    crate::button::Button,
    ComboboxClearState,
    ComboboxClearProps,
    ComboboxController,
    &App,
) -> Option<crate::button::Button>;
/// The clear slot's button binding.
#[doc(alias = "comboboxClear")]
pub const COMBOBOX_CLEAR: ClearFeature = ComboboxClear::bind;
type EmptyFeature = fn(ComboboxEmptyState, fn(ComboboxEmptyState) -> Div) -> Option<Div>;
/// The empty slot's presence and rendering binding.
#[doc(alias = "comboboxEmpty")]
pub const COMBOBOX_EMPTY: EmptyFeature = ComboboxEmpty::bind;
type IconFeature = fn(ComboboxItemIconProps, fn(ComboboxItemIconState) -> Div) -> Div;
/// Renders an option icon.
#[doc(alias = "comboboxItemIcons")]
pub const COMBOBOX_ITEM_ICONS: IconFeature = ComboboxItemIcon::bind;
type IndicatorFeature =
    fn(bool, ComboboxItemIndicatorProps, fn(ComboboxItemIndicatorState) -> Div) -> Option<Div>;
/// Binds a selection indicator to its item.
#[doc(alias = "comboboxItemIndicator")]
pub const COMBOBOX_ITEM_INDICATOR: IndicatorFeature = ComboboxItemIndicator::bind;
type StatusFeature = fn(ComboboxStatusState, fn(ComboboxStatusState) -> Div) -> gpui::AnyElement;
/// Renders the native result status.
#[doc(alias = "comboboxStatus")]
pub const COMBOBOX_STATUS: StatusFeature = ComboboxStatus::bind;
type TriggerFeature =
    fn(crate::button::Button, ComboboxTriggerState, ComboboxController) -> crate::button::Button;
/// Binds the combobox trigger action.
#[doc(alias = "comboboxTrigger")]
pub const COMBOBOX_TRIGGER: TriggerFeature = ComboboxTrigger::bind;
