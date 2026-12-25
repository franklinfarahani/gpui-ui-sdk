//! Autocomplete slots and the public schema of the native root.
use super::*;
use crate::{
    combobox::ComboboxArrow,
    kernel::{PropKind, PropSchema},
    lists::{ListEntry, ListItem},
    platform::{Align, Anchor, PositionProps, Side},
};
use gpui::{
    Div, InteractiveElement, IntoElement, ParentElement, Pixels, StatefulInteractiveElement,
};
/// Reasons accepted for changes to text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AutocompleteValueChangeReason {
    /// Clear press.
    #[doc(alias = "clear-press")]
    ClearPress,
    /// Escape key.
    #[doc(alias = "escape-key")]
    EscapeKey,
    /// Imperative.
    #[doc(alias = "imperative")]
    Imperative,
    /// Input change.
    #[doc(alias = "input-change")]
    InputChange,
    /// Item press.
    #[doc(alias = "item-press")]
    ItemPress,
    /// List navigation.
    #[doc(alias = "list-navigation")]
    ListNavigation,
    /// Reset.
    #[doc(alias = "reset")]
    Reset,
}
impl From<AutocompleteValueChangeReason> for ChangeReason {
    fn from(reason: AutocompleteValueChangeReason) -> Self {
        match reason {
            AutocompleteValueChangeReason::ClearPress => Self::ClearPress,
            AutocompleteValueChangeReason::EscapeKey => Self::EscapeKey,
            AutocompleteValueChangeReason::Imperative => Self::Imperative,
            AutocompleteValueChangeReason::InputChange => Self::InputChange,
            AutocompleteValueChangeReason::ItemPress => Self::ItemPress,
            AutocompleteValueChangeReason::ListNavigation => Self::ListNavigation,
            AutocompleteValueChangeReason::Reset => Self::Reset,
        }
    }
}
/// Reasons accepted for opening and closing suggestions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AutocompleteOpenChangeReason {
    /// Anchor hidden.
    #[doc(alias = "anchor-hidden")]
    AnchorHidden,
    /// Back.
    #[doc(alias = "back")]
    Back,
    /// Close press.
    #[doc(alias = "close-press")]
    ClosePress,
    /// Escape key.
    #[doc(alias = "escape-key")]
    EscapeKey,
    /// Focus out.
    #[doc(alias = "focus-out")]
    FocusOut,
    /// Imperative.
    #[doc(alias = "imperative")]
    Imperative,
    /// Input change.
    #[doc(alias = "input-change")]
    InputChange,
    /// Input commit.
    #[doc(alias = "input-commit")]
    InputCommit,
    /// Item press.
    #[doc(alias = "item-press")]
    ItemPress,
    /// Outside press.
    #[doc(alias = "outside-press")]
    OutsidePress,
    /// Swipe.
    #[doc(alias = "swipe")]
    Swipe,
    /// Trigger focus.
    #[doc(alias = "trigger-focus")]
    TriggerFocus,
    /// Trigger press.
    #[doc(alias = "trigger-press")]
    TriggerPress,
    /// Window blur.
    #[doc(alias = "window-blur")]
    WindowBlur,
}
impl From<AutocompleteOpenChangeReason> for ChangeReason {
    fn from(reason: AutocompleteOpenChangeReason) -> Self {
        match reason {
            AutocompleteOpenChangeReason::AnchorHidden => Self::AnchorHidden,
            AutocompleteOpenChangeReason::Back => Self::Back,
            AutocompleteOpenChangeReason::ClosePress => Self::ClosePress,
            AutocompleteOpenChangeReason::EscapeKey => Self::EscapeKey,
            AutocompleteOpenChangeReason::FocusOut => Self::FocusOut,
            AutocompleteOpenChangeReason::Imperative => Self::Imperative,
            AutocompleteOpenChangeReason::InputChange => Self::InputChange,
            AutocompleteOpenChangeReason::InputCommit => Self::InputCommit,
            AutocompleteOpenChangeReason::ItemPress => Self::ItemPress,
            AutocompleteOpenChangeReason::OutsidePress => Self::OutsidePress,
            AutocompleteOpenChangeReason::Swipe => Self::Swipe,
            AutocompleteOpenChangeReason::TriggerFocus => Self::TriggerFocus,
            AutocompleteOpenChangeReason::TriggerPress => Self::TriggerPress,
            AutocompleteOpenChangeReason::WindowBlur => Self::WindowBlur,
        }
    }
}
/// Reasons accepted for dismissal attempts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AutocompleteDismissReason {
    /// Back.
    #[doc(alias = "back")]
    Back,
    /// Escape key.
    #[doc(alias = "escape-key")]
    EscapeKey,
    /// Outside press.
    #[doc(alias = "outside-press")]
    OutsidePress,
    /// Swipe.
    #[doc(alias = "swipe")]
    Swipe,
}
impl From<AutocompleteDismissReason> for ChangeReason {
    fn from(reason: AutocompleteDismissReason) -> Self {
        match reason {
            AutocompleteDismissReason::Back => Self::Back,
            AutocompleteDismissReason::EscapeKey => Self::EscapeKey,
            AutocompleteDismissReason::OutsidePress => Self::OutsidePress,
            AutocompleteDismissReason::Swipe => Self::Swipe,
        }
    }
}
/// Adapter metadata from the pinned autocomplete definition.
#[derive(Debug)]
pub struct AutocompletePrimitive;
impl AutocompletePrimitive {
    /// Native options accepted by adapters.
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
            .with("filter", PropKind::String)
            .with("inlineComplete", PropKind::Boolean)
            .with("autoHighlight", PropKind::Boolean)
            .with("openOnFocus", PropKind::Boolean)
            .with("submitOnSelect", PropKind::Boolean)
            .with("status", PropKind::String)
            .with("onHighlight", PropKind::Callback)
            .with("onLoadMore", PropKind::Callback)
            .with("announcement", PropKind::Value)
            .with("loop", PropKind::Boolean)
            .with("modal", PropKind::String)
            .with("presentation", PropKind::String)
            .with("disabled", PropKind::Boolean)
            .with("readOnly", PropKind::Boolean)
            .with("required", PropKind::Boolean)
            .with("name", PropKind::String)
            .with("form", PropKind::String)
            .with("controller", PropKind::Value)
            .with("dismissible", PropKind::Boolean)
            .with("onDismissAttempt", PropKind::Callback)
    }
    /// Public parts in declaration order.
    #[must_use]
    pub fn slots() -> &'static [&'static str] {
        &[
            "arrow",
            "clear",
            "content",
            "empty",
            "group",
            "group-label",
            "header",
            "input",
            "item",
            "item-icon",
            "item-text",
            "label",
            "list",
            "separator",
            "status",
            "trigger",
            "viewport",
        ]
    }
}
/// Item props for Autocomplete.
#[derive(Clone, Debug, Default)]
pub struct AutocompleteItemProps {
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
    /// Mirror.
    pub mirror: bool,
}
/// Item icon state for Autocomplete.
#[derive(Clone, Debug, Default)]
pub struct AutocompleteItemIconState {
    /// Mirror.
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
/// Empty state for Autocomplete.
#[derive(Clone, Debug, Default)]
pub struct AutocompleteEmptyState {
    /// Empty.
    pub empty: bool,
    /// Loading.
    pub loading: bool,
    /// Query.
    pub query: SharedString,
}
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
    /// Connect an application button to the popup.
    #[must_use]
    pub fn bind(host: Div, api: AutocompleteApi) -> impl IntoElement {
        host.id(("autocomplete-trigger", api.id()))
            .on_click(move |event, w, cx| {
                api.toggle(
                    AutocompleteChangeOptions {
                        event: Some(InputEvent::Click(event.clone())),
                        reason: Some(ChangeReason::TriggerPress),
                    },
                    w,
                    cx,
                );
                api.focus(w, cx);
            })
    }
}
/// A clear button that returns focus to the editor.
#[derive(Debug, Default)]
pub struct AutocompleteClear(pub AutocompleteClearProps);
impl AutocompleteClear {
    /// Hide the control when there is nothing to clear unless kept mounted.
    pub fn bind(&self, host: Div, api: AutocompleteApi, cx: &App) -> Option<impl IntoElement> {
        (self.0.keep_mounted || api.get_value(cx).is_some_and(|v| !v.is_empty())).then(|| {
            host.id(("autocomplete-clear", api.id()))
                .on_click(move |event, w, cx| {
                    api.clear(
                        AutocompleteChangeOptions {
                            event: Some(InputEvent::Click(event.clone())),
                            reason: Some(ChangeReason::ClearPress),
                        },
                        w,
                        cx,
                    );
                    api.focus(w, cx);
                })
        })
    }
}
/// Popup content placement.
#[derive(Debug, Clone, Default)]
pub struct AutocompleteContent(pub AutocompleteContentProps);
impl AutocompleteContent {
    /// Position relative to the editor or a custom anchor.
    #[must_use]
    pub fn position(&self) -> PositionProps {
        let p = &self.0;
        PositionProps {
            align: p.align,
            anchor: p.anchor.clone(),
            side: p.side,
            side_offset: p.side_offset.or(Some(gpui::px(4.))),
            align_offset: p.align_offset,
            collision_padding: p.collision_padding,
            arrow_padding: p.arrow_padding,
        }
    }
    /// Wrap the scrolling results.
    pub fn wrap(parts: &mut ComboboxParts, render: impl Fn() -> Div + 'static) {
        parts.content = Rc::new(render)
    }
}
/// One suggestion in a composed list.
#[derive(Clone, Debug)]
pub struct AutocompleteItem(pub AutocompleteItemProps);
impl AutocompleteItem {
    /// Keep the group and virtual index when registering this suggestion.
    #[must_use]
    pub fn meta(self) -> AutocompleteItemMeta {
        let AutocompleteItemProps {
            value,
            label,
            disabled,
            keywords,
            group,
            index,
        } = self.0;
        AutocompleteItemMeta {
            value,
            label,
            disabled,
            keywords,
            group,
            index,
        }
    }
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
        Self::Item(item.meta().into())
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
            items: group.1.into_iter().map(|item| item.meta().into()).collect(),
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
    /// State passed to the icon renderer.
    #[must_use]
    pub fn state(&self) -> AutocompleteItemIconState {
        AutocompleteItemIconState {
            mirror: self.0.mirror,
        }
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
    /// Replace the empty row.
    pub fn render(parts: &mut ComboboxParts, render: impl Fn() -> Div + 'static) {
        parts.empty = Rc::new(render)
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
/// Scrollable content.
pub struct AutocompleteViewport(pub Div);
impl AutocompleteViewport {
    /// Place a header outside the scrolling region.
    #[must_use]
    pub fn with_header(self, header: AutocompleteHeader) -> impl IntoElement {
        use gpui::Styled;
        gpui::div()
            .flex()
            .flex_col()
            .child(header.0)
            .child(self.0.id("autocomplete-viewport").overflow_y_scroll())
    }
}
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

    /// Follow the popup state, including when kept mounted.
    #[must_use]
    pub fn state(api: &AutocompleteApi, cx: &App) -> AutocompleteArrowState {
        AutocompleteArrowState {
            open: api.is_open(cx),
        }
    }
}

impl std::fmt::Debug for AutocompleteHeader {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AutocompleteHeader").finish_non_exhaustive()
    }
}

impl std::fmt::Debug for AutocompleteViewport {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AutocompleteViewport")
            .finish_non_exhaustive()
    }
}
