//! Autocomplete slots and the public schema of the native root.
use super::*;
use crate::{
    button::Button,
    combobox::{ComboboxArrow, ComboboxContentProps, ComboboxModal},
    kernel::{PropKind, PropSchema, PropSpec},
    lists::{ListEntry, ListItem},
    platform::{Align, Anchor, Side},
};
use gpui::{Div, ParentElement, Pixels};

crate::combobox::suggestion_reasons!(AutocompleteValueChangeReason, "Reasons accepted for changes to text.",
    ClearPress => "clear-press",
    EscapeKey => "escape-key",
    Imperative => "imperative",
    InputChange => "input-change",
    ItemPress => "item-press",
    ListNavigation => "list-navigation",
    Reset => "reset",
);

crate::combobox::suggestion_reasons!(AutocompleteOpenChangeReason, "Reasons accepted for opening and closing suggestions.",
    AnchorHidden => "anchor-hidden",
    Back => "back",
    ClosePress => "close-press",
    EscapeKey => "escape-key",
    FocusOut => "focus-out",
    Imperative => "imperative",
    InputChange => "input-change",
    InputCommit => "input-commit",
    ItemPress => "item-press",
    OutsidePress => "outside-press",
    Swipe => "swipe",
    TriggerFocus => "trigger-focus",
    TriggerPress => "trigger-press",
    WindowBlur => "window-blur",
);

crate::combobox::suggestion_reasons!(AutocompleteDismissReason, "Reasons accepted for dismissal attempts.",
    Back => "back",
    EscapeKey => "escape-key",
    OutsidePress => "outside-press",
    Swipe => "swipe",
);

/// Adapter metadata from the pinned autocomplete definition.
#[derive(Debug)]
pub struct AutocompletePrimitive;
impl AutocompletePrimitive {
    /// Attribute readers produce an `Option` of [`SearchFilter`] or [`ComboboxModal`].
    /// A missing attribute leaves the default in effect.
    #[must_use]
    pub fn options() -> PropSchema {
        PropSchema::default()
            .with("value", PropKind::String)
            .with("defaultValue", PropKind::String)
            .with("onValueChange", PropKind::Callback)
            .with("open", PropKind::Boolean)
            .with("defaultOpen", PropKind::Boolean)
            .with("onOpenChange", PropKind::Callback)
            .with("onOpenChangeComplete", PropKind::Callback)
            .with("onSubmit", PropKind::Callback)
            .with("items", PropKind::Value)
            .with("emptyItems", PropKind::Value)
            .with(
                "filter",
                PropSpec::Parse(|raw| {
                    Box::new(raw.map(|value| match value {
                        "fuzzy" => SearchFilter::Fuzzy,
                        value => SearchFilter::List(ListFilter::attribute(value)),
                    }))
                }),
            )
            .with("inlineComplete", PropKind::Boolean)
            .with("autoHighlight", PropKind::Boolean)
            .with("openOnFocus", PropKind::Boolean)
            .with("submitOnSelect", PropKind::Boolean)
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
    /// Public parts in declaration order.
    #[must_use]
    pub fn slots() -> &'static [&'static str] {
        &[
            "label",
            "input",
            "trigger",
            "clear",
            "content",
            "viewport",
            "header",
            "list",
            "item",
            "item-text",
            "item-icon",
            "group",
            "group-label",
            "separator",
            "empty",
            "status",
            "arrow",
        ]
    }
}
/// Item props for Autocomplete.
#[derive(Clone, Debug, Default)]
pub struct AutocompleteItemProps {
    /// Disabled.
    pub disabled: bool,
    /// Registered group for renderers. Compose an `AutocompleteGroup` to group native list rows.
    pub group: Option<SharedString>,
    /// Visible position for renderers mounting a subset. The native list derives
    /// positions from the full filtered list before virtualizing.
    pub index: Option<usize>,
    /// Keywords.
    pub keywords: Vec<SharedString>,
    /// Label.
    pub label: Option<SharedString>,
    /// Value.
    pub value: SharedString,
}
/// Item meta for Autocomplete.
#[derive(Clone, Debug, Default)]
pub struct AutocompleteItemMeta {
    /// Disabled.
    pub disabled: bool,
    /// Group.
    pub group: Option<SharedString>,
    /// Index.
    pub index: Option<usize>,
    /// Keywords.
    pub keywords: Vec<SharedString>,
    /// Label.
    pub label: Option<SharedString>,
    /// Value.
    pub value: SharedString,
}
/// Clear props for Autocomplete.
#[derive(Clone, Debug, Default)]
pub struct AutocompleteClearProps {
    /// Keep mounted.
    #[doc(alias = "keepMounted")]
    pub keep_mounted: bool,
}
/// Group label props for Autocomplete.
#[derive(Clone, Debug, Default)]
pub struct AutocompleteGroupLabelProps {
    /// Group.
    pub group: Option<SharedString>,
}
/// Item icon props for Autocomplete.
#[derive(Clone, Debug, Default)]
pub struct AutocompleteItemIconProps {
    /// Whether the artwork should flip in right-to-left text.
    pub mirror: bool,
}
/// Item icon state for Autocomplete.
#[derive(Clone, Debug, Default)]
pub struct AutocompleteItemIconState {
    /// Whether the artwork should flip in right-to-left text.
    pub mirror: bool,
}
/// Item text state for Autocomplete.
#[derive(Clone, Debug, Default)]
pub struct AutocompleteItemTextState {
    /// Matched.
    pub matched: bool,
    /// Segments.
    pub segments: Vec<(SharedString, bool)>,
}
/// Input state for Autocomplete.
#[derive(Clone, Debug, Default)]
pub struct AutocompleteInputState {
    /// Disabled.
    pub disabled: bool,
    /// Open.
    pub open: bool,
    /// Read only.
    #[doc(alias = "readOnly")]
    pub read_only: bool,
    /// Required.
    pub required: bool,
}
/// Trigger state for Autocomplete.
#[derive(Clone, Debug, Default)]
pub struct AutocompleteTriggerState {
    /// Disabled.
    pub disabled: bool,
    /// Open.
    pub open: bool,
    /// Read only.
    #[doc(alias = "readOnly")]
    pub read_only: bool,
    /// Required.
    pub required: bool,
}
/// Content state for Autocomplete.
#[derive(Clone, Debug, Default)]
pub struct AutocompleteContentState {
    /// Items.
    pub items: ListData,
    /// Open.
    pub open: bool,
    /// Presentation.
    pub presentation: Option<crate::combobox::ComboboxPresentation>,
    /// Status.
    pub status: crate::lists::AsyncOptionsStatus,
}
/// List state for Autocomplete.
#[derive(Clone, Debug, Default)]
pub struct AutocompleteListState {
    /// Items.
    pub items: ListData,
    /// Open.
    pub open: bool,
    /// Presentation.
    pub presentation: Option<crate::combobox::ComboboxPresentation>,
    /// Status.
    pub status: crate::lists::AsyncOptionsStatus,
}
/// Status state for Autocomplete.
#[derive(Clone, Debug, Default)]
pub struct AutocompleteStatusState {
    /// Count.
    pub count: usize,
    /// Loading.
    pub loading: bool,
    /// Status.
    pub status: crate::lists::AsyncOptionsStatus,
}
/// Query and loading state of an empty suggestion list.
pub type AutocompleteEmptyState = crate::lists::ListEmptyState;
/// Arrow state for Autocomplete.
#[derive(Clone, Debug, Default)]
pub struct AutocompleteArrowState {
    /// Open.
    pub open: bool,
}
/// Clear state for Autocomplete.
#[derive(Clone, Debug, Default)]
pub struct AutocompleteClearState {
    /// Disabled.
    pub disabled: bool,
}
/// Item state for Autocomplete.
#[derive(Clone, Debug, Default)]
pub struct AutocompleteItemState {
    /// Disabled.
    pub disabled: bool,
    /// Highlighted.
    pub highlighted: bool,
}
/// Content props for Autocomplete.
#[derive(Clone, Debug, Default)]
pub struct AutocompleteContentProps {
    /// Align.
    pub align: Option<Align>,
    /// Align offset.
    #[doc(alias = "alignOffset")]
    pub align_offset: Option<Pixels>,
    /// Anchor.
    pub anchor: Option<Anchor>,
    /// Arrow padding.
    #[doc(alias = "arrowPadding")]
    pub arrow_padding: Option<Pixels>,
    /// Collision padding.
    #[doc(alias = "collisionPadding")]
    pub collision_padding: Option<Pixels>,
    /// Keep mounted.
    #[doc(alias = "keepMounted")]
    pub keep_mounted: bool,
    /// Side.
    pub side: Option<Side>,
    /// Side offset.
    #[doc(alias = "sideOffset")]
    pub side_offset: Option<Pixels>,
}
/// Editable input wrapped by an application-supplied host.
#[derive(Debug)]
pub struct AutocompleteInput;
impl AutocompleteInput {
    /// Wrap the native input, preserving its focus handle and input method.
    pub fn wrap(parts: &mut ComboboxParts, render: impl Fn(crate::input::Input) -> Div + 'static) {
        parts.input = Rc::new(render);
    }
}
/// The label of the editor.
#[derive(Clone, Debug)]
pub struct AutocompleteLabel(pub SharedString);
impl AutocompleteLabel {
    /// Set the native editor's accessible name.
    pub fn apply(self, options: &mut AutocompleteOptions) {
        options.label = Some(self.0)
    }
}
/// A button that shows or hides suggestions.
#[derive(Debug)]
pub struct AutocompleteTrigger;
impl AutocompleteTrigger {
    /// Bind a native button outside the tab order. Open before returning
    /// focus so open-on-focus cannot invert the requested state.
    #[must_use]
    pub fn bind(button: Button, api: AutocompleteApi, cx: &App) -> Button {
        let disabled = api
            .0
            .entity()
            .is_none_or(|root| root.read(cx).is_disabled());
        button
            .disabled(disabled)
            .popup_trigger(api.is_open(cx), true)
            .keep_focus_on_press()
            .on_native_press(move |_, press, window, cx| {
                let open = api.is_open(cx);
                if open {
                    api.focus(window, cx);
                }
                api.set_open(
                    !open,
                    AutocompleteChangeOptions {
                        event: press
                            .event
                            .map(|event| InputEvent::from_click(event, press.source)),
                        reason: Some(AutocompleteOpenChangeReason::TriggerPress),
                    },
                    window,
                    cx,
                );
                if !open {
                    api.focus(window, cx);
                }
            })
    }
}
/// A clear button that returns focus to the editor.
#[derive(Debug, Default)]
pub struct AutocompleteClear(pub AutocompleteClearProps);
impl AutocompleteClear {
    /// Hide the action for empty or locked editors unless kept mounted.
    pub fn bind(&self, button: Button, api: AutocompleteApi, cx: &App) -> Option<Button> {
        let disabled = api.0.entity().is_none_or(|root| {
            let root = root.read(cx);
            root.is_disabled() || root.read_only()
        });
        let present = !disabled && api.get_value(cx).is_some_and(|value| !value.is_empty());
        (self.0.keep_mounted || present).then(|| {
            button
                .disabled(disabled)
                .editor_accessory()
                .on_native_press(move |_, press, window, cx| {
                    api.clear(
                        AutocompleteChangeOptions {
                            event: press
                                .event
                                .map(|event| InputEvent::from_click(event, press.source)),
                            reason: Some(AutocompleteValueChangeReason::ClearPress),
                        },
                        window,
                        cx,
                    );
                    api.focus(window, cx);
                })
        })
    }
}
/// Popup content placement.
#[derive(Debug, Clone, Default)]
pub struct AutocompleteContent(pub AutocompleteContentProps);
impl From<AutocompleteContent> for ComboboxContentProps {
    fn from(AutocompleteContent(props): AutocompleteContent) -> Self {
        Self {
            align: props.align,
            anchor: props.anchor,
            side: props.side,
            side_offset: props.side_offset.or(Some(gpui::px(4.))),
            align_offset: props.align_offset,
            collision_padding: props.collision_padding,
            arrow_padding: props.arrow_padding,
            keep_mounted: props.keep_mounted,
            ..Self::default()
        }
    }
}
impl AutocompleteContent {
    /// Wrap the scrolling results.
    pub fn wrap(parts: &mut ComboboxParts, render: impl Fn() -> Div + 'static) {
        parts.content = Rc::new(render)
    }
}
/// One suggestion in a composed list.
#[derive(Clone, Debug)]
pub struct AutocompleteItem(pub AutocompleteItemProps);
impl From<AutocompleteItem> for AutocompleteItemMeta {
    fn from(AutocompleteItem(props): AutocompleteItem) -> Self {
        let AutocompleteItemProps {
            value,
            label,
            disabled,
            keywords,
            group,
            index,
        } = props;
        Self {
            value,
            label,
            disabled,
            keywords,
            group,
            index,
        }
    }
}
impl AutocompleteItem {
    /// Supply an item renderer driven by the shared navigation state.
    pub fn render(
        parts: &mut ComboboxParts,
        render: impl Fn(SharedString, AutocompleteItemState) -> Div + 'static,
    ) {
        parts.item = Rc::new(move |row| {
            render(
                row.label,
                AutocompleteItemState {
                    highlighted: row.highlighted,
                    disabled: row.disabled,
                },
            )
        })
    }
}
impl From<AutocompleteItemMeta> for ListItem {
    fn from(item: AutocompleteItemMeta) -> Self {
        let label = item.label.unwrap_or_else(|| item.value.clone());
        Self {
            value: item.value.into(),
            label,
            keywords: item.keywords,
            disabled: item.disabled,
        }
    }
}
impl From<AutocompleteItem> for ListEntry {
    fn from(item: AutocompleteItem) -> Self {
        Self::Item(AutocompleteItemMeta::from(item).into())
    }
}
/// Label shown above a set of suggestions.
#[derive(Clone, Debug)]
pub struct AutocompleteGroupLabel(pub AutocompleteGroupLabelProps);
/// A group of related suggestions.
#[derive(Clone, Debug)]
pub struct AutocompleteGroup(pub AutocompleteGroupLabel, pub Vec<AutocompleteItem>);
impl From<AutocompleteGroup> for ListEntry {
    fn from(group: AutocompleteGroup) -> Self {
        Self::Group {
            label: group.0.0.group.unwrap_or_default(),
            items: group
                .1
                .into_iter()
                .map(|item| AutocompleteItemMeta::from(item).into())
                .collect(),
        }
    }
}
/// A divider skipped during navigation.
#[derive(Clone, Debug)]
pub struct AutocompleteSeparator;
impl From<AutocompleteSeparator> for ListEntry {
    fn from(_: AutocompleteSeparator) -> Self {
        Self::Separator
    }
}
/// The suggestions presented while the popup is open.
#[derive(Clone, Debug)]
pub struct AutocompleteList(pub ListData);
impl AutocompleteList {
    /// Replace the data, keeping the current query and navigation policy.
    pub fn apply(self, root: &mut Autocomplete, w: &mut Window, cx: &mut Context<Autocomplete>) {
        root.suggestions
            .update(cx, |combo, cx| combo.set_items(self.0, w, cx));
    }
}
/// An optional icon for an item.
#[derive(Clone, Debug)]
pub struct AutocompleteItemIcon(pub AutocompleteItemIconProps);
impl AutocompleteItemIcon {
    /// Render decorative artwork. Flip a directional icon when mirror is set and the layout is RTL.
    #[must_use]
    pub fn bind(&self, render: impl FnOnce(AutocompleteItemIconState) -> Div) -> Div {
        let artwork = render(AutocompleteItemIconState {
            mirror: self.0.mirror,
        });
        gpui::div().child(crate::lists::icons::graphic(
            "autocomplete-item-icon",
            artwork,
        ))
    }
}
/// The highlighted runs of an item label.
#[derive(Debug)]
pub struct AutocompleteItemText;
impl AutocompleteItemText {
    /// Project matches without slicing through a Unicode character.
    #[must_use]
    pub fn state(
        label: &str,
        query: &str,
        mode: crate::text::MatchMode,
    ) -> AutocompleteItemTextState {
        let ranges = crate::text::match_ranges(label, query, mode);
        AutocompleteItemTextState {
            matched: !ranges.is_empty(),
            segments: crate::text::match_segments(label, &ranges)
                .into_iter()
                .map(|run| (run.text.to_owned().into(), run.r#match))
                .collect(),
        }
    }
}
/// An application-supplied empty message.
#[derive(Debug)]
pub struct AutocompleteEmpty;
impl AutocompleteEmpty {
    /// Draw a status message for the current search when no suggestions match.
    pub fn render(
        parts: &mut ComboboxParts,
        render: impl Fn(AutocompleteEmptyState) -> Div + 'static,
    ) {
        parts.empty = Some(Rc::new(render));
    }
}
/// Native status message for assistive technologies.
#[derive(Debug)]
pub struct AutocompleteStatus;
impl AutocompleteStatus {
    /// Format a loading, error or result count update.
    pub fn announce(
        options: &mut AutocompleteOptions,
        render: impl Fn(&crate::lists::ListAnnouncement) -> Option<SharedString> + 'static,
    ) {
        options.announcement = Some(Rc::new(render))
    }
}
/// Header that stays above the scrolling list.
pub struct AutocompleteHeader(pub Div);
pub use crate::combobox::ComboboxViewport as AutocompleteViewport;
/// Popup arrow.
#[derive(Debug)]
pub struct AutocompleteArrow;
impl AutocompleteArrow {
    /// Renders an authored arrow only when the suggestion panel has an anchor.
    #[must_use]
    pub fn bind(
        root: &Autocomplete,
        cx: &App,
        render: impl FnOnce(AutocompleteArrowState) -> Div,
    ) -> gpui::AnyElement {
        ComboboxArrow::bind(root.suggestions.read(cx), |state| {
            render(AutocompleteArrowState { open: state.open })
        })
    }
}

impl std::fmt::Debug for AutocompleteHeader {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AutocompleteHeader").finish_non_exhaustive()
    }
}
