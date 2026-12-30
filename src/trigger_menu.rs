//! Caret-triggered suggestions from `components/trigger-menu/trigger-menu.ts`.
//!
//! Create a [`TriggerMenu`] and apply `TriggerMenu::parts` with renderers
//! for its list and rows. GPUI editors forward caret coordinates and UTF-8
//! text ranges to the menu. Focus remains on the editor during navigation.

use gpui::{App, Div, SharedString, WeakEntity};
use std::{cell::RefCell, rc::Rc};

pub use crate::menus::{
    TriggerAfter, TriggerArgument, TriggerArgumentEdit, TriggerBoundary, TriggerCommandSelected,
    TriggerDefinition, TriggerHighlightChanged, TriggerMatch, TriggerMenu,
    TriggerMenuSelectDetails, TriggerOpenRequested, TriggerQueryChanged, TriggerSelected,
    TriggerSuggestion as TriggerMenuDataItem, TriggerSuggestionGroup as TriggerMenuDataGroup,
};

/// Creates a controller for use outside the menu.
#[must_use]
#[doc(alias = "createTriggerMenuController")]
pub fn create_trigger_menu_controller() -> TriggerMenuController {
    TriggerMenuController::default()
}

/// Imperative access to an attached trigger menu.
#[derive(Clone, Debug, Default)]
pub struct TriggerMenuController(pub(crate) Rc<RefCell<Option<WeakEntity<TriggerMenu>>>>);

/// Operations available to an external trigger-menu caller.
pub type TriggerMenuApi = TriggerMenuController;

impl TriggerMenuController {
    /// Entity identity of the currently attached menu.
    #[must_use]
    pub fn id(&self) -> Option<gpui::EntityId> {
        self.0
            .borrow()
            .as_ref()?
            .upgrade()
            .map(|menu| menu.entity_id())
    }

    /// Chooses an available suggestion by value.
    pub fn choose(&self, value: &str, cx: &mut App) -> bool {
        let menu = self.0.borrow().clone();
        menu.is_some_and(|menu| {
            menu.update(cx, |menu, cx| menu.choose_value(value, cx))
                .unwrap_or(false)
        })
    }

    /// Dismisses the open menu.
    pub fn close(&self, options: TriggerMenuChangeOptions, cx: &mut App) -> bool {
        let menu = self.0.borrow().clone();
        menu.is_some_and(|menu| {
            menu.update(cx, |menu, cx| menu.dismiss_with_options(options, cx))
                .unwrap_or(false)
        })
    }

    /// Returns the matched text range and trigger.
    #[must_use]
    #[doc(alias = "getMatch")]
    pub fn get_match(&self, cx: &App) -> Option<TriggerMatch> {
        self.0
            .borrow()
            .as_ref()?
            .upgrade()?
            .read(cx)
            .matched()
            .cloned()
    }

    /// Returns the text following the matched trigger.
    #[must_use]
    #[doc(alias = "getQuery")]
    pub fn get_query(&self, cx: &App) -> Option<String> {
        self.get_match(cx).map(|matched| matched.query)
    }

    /// Whether suggestions are open.
    #[must_use]
    #[doc(alias = "isOpen")]
    pub fn is_open(&self, cx: &App) -> bool {
        self.0
            .borrow()
            .as_ref()
            .and_then(WeakEntity::upgrade)
            .is_some_and(|menu| menu.read(cx).is_open())
    }
}

/// Current state of one suggestion.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TriggerMenuItemState {
    /// Whether the item is disabled.
    pub disabled: bool,
    /// Whether the item is highlighted.
    pub highlighted: bool,
}

/// Renders an individual suggestion using its data and live state.
pub type TriggerMenuItemRenderer = dyn Fn(&TriggerMenuDataItem, TriggerMenuItemState) -> Div;

/// The app elements for the trigger menu.
#[derive(Clone)]
pub struct TriggerMenuParts {
    /// Renders the suggestion list.
    pub list: Rc<dyn Fn() -> Div>,
    /// Renders an individual suggestion.
    pub item: Rc<TriggerMenuItemRenderer>,
    /// Renders a group heading.
    pub group_label: Rc<dyn Fn(SharedString) -> Div>,
    /// Renders the empty state.
    pub empty: Rc<TriggerMenuEmptyRenderer>,
    /// Renders an argument hint.
    pub hint: Rc<TriggerMenuHintRenderer>,
    /// Supplies status content. Without a renderer the mounted status announces
    /// a summary once typing pauses.
    pub status: Option<Rc<TriggerMenuStatusRenderer>>,
    /// Renders a visual divider between suggestions.
    pub separator: Rc<dyn Fn() -> Div>,
}

impl std::fmt::Debug for TriggerMenuParts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TriggerMenuParts").finish_non_exhaustive()
    }
}

/// Why a trigger menu changes its open state.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TriggerMenuOpenChangeReason {
    /// The caret anchor became hidden.
    #[doc(alias = "anchor-hidden")]
    AnchorHidden,
    /// The caret moved outside the match.
    #[doc(alias = "caret-move")]
    CaretMove,
    /// A close control was pressed.
    #[doc(alias = "close-press")]
    ClosePress,
    /// Escape was pressed.
    #[doc(alias = "escape-key")]
    EscapeKey,
    /// Editor focus moved away.
    #[doc(alias = "focus-out")]
    FocusOut,
    /// An application or controller requested the change.
    #[doc(alias = "imperative")]
    Imperative,
    /// Editing matched a trigger or changed its query.
    #[doc(alias = "input-change")]
    InputChange,
    /// The user selected an item.
    #[doc(alias = "item-press")]
    ItemPress,
    /// A pointer pressed outside the menu.
    #[doc(alias = "outside-press")]
    OutsidePress,
    /// The open shortcut was pressed.
    #[doc(alias = "shortcut")]
    Shortcut,
    /// The window lost activation.
    #[doc(alias = "window-blur")]
    WindowBlur,
}

impl From<TriggerMenuOpenChangeReason> for crate::kernel::ChangeReason {
    fn from(value: TriggerMenuOpenChangeReason) -> Self {
        match value {
            TriggerMenuOpenChangeReason::AnchorHidden => Self::AnchorHidden,
            TriggerMenuOpenChangeReason::CaretMove => Self::CaretMove,
            TriggerMenuOpenChangeReason::ClosePress => Self::ClosePress,
            TriggerMenuOpenChangeReason::EscapeKey => Self::EscapeKey,
            TriggerMenuOpenChangeReason::FocusOut => Self::FocusOut,
            TriggerMenuOpenChangeReason::Imperative => Self::Imperative,
            TriggerMenuOpenChangeReason::InputChange => Self::InputChange,
            TriggerMenuOpenChangeReason::ItemPress => Self::ItemPress,
            TriggerMenuOpenChangeReason::OutsidePress => Self::OutsidePress,
            TriggerMenuOpenChangeReason::Shortcut => Self::Shortcut,
            TriggerMenuOpenChangeReason::WindowBlur => Self::WindowBlur,
        }
    }
}

/// Options for opening at the caret and waiting for the menu to close.
#[derive(Debug, Default)]
pub struct TriggerMenuOpenOptions {
    /// Marker to insert when it is absent. Defaults to the first rule.
    pub trigger: Option<SharedString>,
    /// Override the imperative reason.
    pub reason: Option<TriggerMenuOpenChangeReason>,
    /// Native input initiating the request.
    pub event: Option<crate::kernel::InputEvent>,
    /// Sending requests dismissal. Dropping the sender leaves the menu alone.
    pub signal: Option<futures_channel::oneshot::Receiver<()>>,
}

impl TriggerMenuChangeOptions {
    pub(crate) fn result(
        &self,
    ) -> crate::popups::PopupResult<(), crate::popups::PopupResultReason<TriggerMenuOpenChangeReason>>
    {
        let reason = self
            .reason
            .unwrap_or(TriggerMenuOpenChangeReason::Imperative);
        crate::popups::PopupResult {
            reason: crate::popups::PopupResultReason::Closed(reason),
            source: crate::kernel::ChangeReason::from(reason).source(
                self.event.as_ref().map(crate::kernel::InputEvent::source),
                Default::default(),
            ),
            return_value: None,
        }
    }
}

/// Why the active match's query changed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TriggerMenuQueryChangeReason {
    /// An application or controller changed the query.
    #[doc(alias = "imperative")]
    Imperative,
    /// The editor's text changed.
    #[doc(alias = "input-change")]
    InputChange,
    /// Choosing an item advanced the command.
    #[doc(alias = "item-press")]
    ItemPress,
}

/// Metadata for a Trigger Menu controller change.
#[derive(Clone, Debug, Default)]
pub struct TriggerMenuChangeOptions {
    /// Initiating event, when available.
    pub event: Option<crate::kernel::InputEvent>,
    /// Why the controller caused the change.
    pub reason: Option<TriggerMenuOpenChangeReason>,
}

/// Receives a cancelable open proposal and its trigger.
pub type OnTriggerMenuOpenChange = dyn Fn(
    bool,
    Option<&str>,
    &mut crate::kernel::ChangeDetails<TriggerMenuOpenChangeReason, crate::kernel::InputEvent>,
);
/// Metadata for a query read back from the editor.
#[derive(Debug)]
pub struct TriggerMenuQueryChangeDetails<'a> {
    /// The active trigger marker.
    pub trigger: &'a str,
    /// The argument being entered, if any.
    pub argument: Option<&'a str>,
    /// Why the editor query was reported. Cancellation cannot change the editor's text.
    pub change: &'a mut crate::kernel::ChangeDetails<
        TriggerMenuQueryChangeReason,
        crate::kernel::InputEvent,
    >,
}

/// Receives the changed query from the editor.
pub type OnTriggerMenuQueryChange = dyn Fn(&str, TriggerMenuQueryChangeDetails<'_>);
/// Receives the highlighted value and its visible index.
pub type OnTriggerMenuHighlight = dyn Fn(Option<&SharedString>, crate::lists::ListHighlightDetails);
/// Receives a selected item before its default edit is applied.
pub type OnTriggerMenuSelect = dyn Fn(&mut TriggerMenuSelectDetails);

/// Configuration for a caret-anchored menu.
#[derive(Clone)]
pub struct TriggerMenuOptions {
    /// Rules to match at the caret, in precedence order.
    pub triggers: Vec<TriggerDefinition>,
    /// Editor adapter used when there is no native token input.
    pub editor: Option<Rc<dyn crate::text::TextEditorAdapter>>,
    /// Enables diagnostics about invalid rules.
    pub debug: bool,
    /// Text announced when editor insertion is still resolving after a second.
    #[doc(alias = "pendingAnnouncement")]
    pub pending_announcement: SharedString,
    /// Whether opening a matching trigger is owner controlled.
    pub open: Option<bool>,
    /// Whether clicking outside or pressing Escape dismisses the menu.
    pub dismissible: bool,
    /// Receives a refused dismissal gesture.
    #[doc(alias = "onDismissAttempt")]
    pub on_dismiss_attempt: Option<Rc<dyn Fn(crate::kernel::DismissAttemptDetails)>>,
    /// Receives cancelable open and close proposals.
    #[doc(alias = "onOpenChange")]
    pub on_open_change: Option<Rc<OnTriggerMenuOpenChange>>,
    /// Called when an open or close transition finishes.
    #[doc(alias = "onOpenChangeComplete")]
    pub on_open_change_complete: Option<Rc<dyn Fn(bool)>>,
    /// Receives edits to the query.
    #[doc(alias = "onQueryChange")]
    pub on_query_change: Option<Rc<OnTriggerMenuQueryChange>>,
    /// Receives changes to the highlighted row.
    #[doc(alias = "onHighlight")]
    pub on_highlight: Option<Rc<OnTriggerMenuHighlight>>,
    /// Receives the proposed edit for an item.
    #[doc(alias = "onSelect")]
    pub on_select: Option<Rc<OnTriggerMenuSelect>>,
    /// Loading status supplied by the application. Absent follows the loader.
    pub status: Option<crate::lists::AsyncOptionsStatus>,
    /// Whether the first eligible item highlights automatically.
    #[doc(alias = "autoHighlight")]
    pub auto_highlight: bool,
    /// Whether arrow navigation wraps.
    pub r#loop: bool,
    /// The chord that reopens the active match after dismissal.
    pub shortcut: SharedString,
    /// Optional handle for requesting changes outside the root.
    pub controller: Option<TriggerMenuController>,
}

impl Default for TriggerMenuOptions {
    fn default() -> Self {
        Self {
            triggers: Vec::new(),
            editor: None,
            debug: false,
            pending_announcement: "Loading".into(),
            open: None,
            dismissible: true,
            on_dismiss_attempt: None,
            on_open_change: None,
            on_open_change_complete: None,
            on_query_change: None,
            on_highlight: None,
            on_select: None,
            status: None,
            auto_highlight: true,
            r#loop: true,
            shortcut: "ctrl+space".into(),
            controller: None,
        }
    }
}

impl std::fmt::Debug for TriggerMenuOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TriggerMenuOptions")
            .field("triggers", &self.triggers)
            .field("open", &self.open)
            .field("r#loop", &self.r#loop)
            .field("auto_highlight", &self.auto_highlight)
            .field("dismissible", &self.dismissible)
            .finish_non_exhaustive()
    }
}

impl Default for TriggerMenuParts {
    fn default() -> Self {
        use gpui::ParentElement;
        Self {
            list: Rc::new(gpui::div),
            item: Rc::new(|item, _| gpui::div().child(item.label.clone())),
            group_label: Rc::new(|label| gpui::div().child(label)),
            empty: Rc::new(|_| gpui::div()),
            hint: Rc::new(|state| gpui::div().child(state.hint)),
            status: None,
            separator: Rc::new(gpui::div),
        }
    }
}

impl TriggerMenuController {
    /// Types the requested marker if necessary and resolves on close or unmount.
    pub fn open(
        &self,
        options: TriggerMenuOpenOptions,
        window: &mut gpui::Window,
        cx: &mut App,
    ) -> impl Future<
        Output = crate::popups::PopupResult<
            (),
            crate::popups::PopupResultReason<TriggerMenuOpenChangeReason>,
        >,
    > + crate::kernel::ActionResult
    + use<> {
        let (send, receive) = futures_channel::oneshot::channel();
        let menu = self.0.borrow().as_ref().and_then(WeakEntity::upgrade);
        if let Some(menu) = menu {
            menu.update(cx, |menu, cx| {
                menu.open_for_result(options, send, window, cx)
            });
        } else {
            _ = send.send(
                TriggerMenuChangeOptions {
                    reason: options.reason,
                    event: options.event,
                }
                .result(),
            );
        }
        crate::menu::MenuClosed(receive)
    }

    /// Requests the specified state.
    #[doc(alias = "setOpen")]
    pub fn set_open(&self, open: bool, options: TriggerMenuChangeOptions, cx: &mut App) -> bool {
        if open {
            let menu = self.0.borrow().clone();
            menu.is_some_and(|menu| {
                menu.update(cx, |menu, cx| menu.reopen_with_options(options, cx))
                    .unwrap_or(false)
            })
        } else {
            self.close(options, cx)
        }
    }

    /// Focuses the attached native editor.
    pub fn focus(&self, window: &mut gpui::Window, cx: &mut App) {
        if let Some(menu) = self.0.borrow().as_ref().and_then(WeakEntity::upgrade) {
            menu.read(cx).editor_focus(cx).focus(window, cx);
        }
    }

    /// Inserts text or a token, replacing the active match if there is one.
    pub fn insert(
        &self,
        content: impl Into<crate::text::EditorContent>,
        window: &mut gpui::Window,
        cx: &mut App,
    ) -> bool {
        let menu = self.0.borrow().clone();
        menu.is_some_and(|menu| {
            menu.update(cx, |menu, cx| menu.insert(content.into(), window, cx))
                .unwrap_or(false)
        })
    }
}

/// A pending loader result, dropped when another query supersedes it.
pub type TriggerItemsLoader = Rc<
    dyn Fn(
        String,
    ) -> std::pin::Pin<
        Box<dyn std::future::Future<Output = Result<TriggerMenuData, SharedString>>>,
    >,
>;

/// A data declaration for a suggestion list.
#[derive(Clone, Debug)]
pub enum TriggerMenuDataEntry {
    /// An item with explicit value and label.
    Item(TriggerMenuDataItem),
    /// An item whose value and label are the same string.
    Text(SharedString),
    /// A labelled group of items.
    Group(TriggerMenuDataGroup),
    /// A non-navigable divider.
    Separator,
}

/// Suggestions, groups and separators supplied as data.
pub type TriggerMenuData = Vec<TriggerMenuDataEntry>;

/// Dismissal gestures supported by the trigger menu.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TriggerMenuDismissReason {
    /// Escape was pressed.
    #[doc(alias = "escape-key")]
    EscapeKey,
    /// A pointer pressed outside the list.
    #[doc(alias = "outside-press")]
    OutsidePress,
}

/// How many space-separated query words a rule accepts.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum TriggerSpaces {
    /// Stop at the first space.
    #[default]
    Disallow,
    /// Accept any number of words.
    Allow,
    /// Accept up to this many words.
    Words(usize),
}

impl TriggerSpaces {
    pub(crate) fn max_words(self) -> Option<usize> {
        match self {
            Self::Disallow => Some(1),
            Self::Allow => None,
            Self::Words(words) => Some(words),
        }
    }
}

/// How a trigger matches at a native editor caret.
#[derive(Clone, Debug)]
pub struct TriggerRule {
    /// Text that starts the match, such as `@` or `[[`.
    pub r#char: SharedString,
    /// Boundary required before the trigger.
    pub boundary: TriggerBoundary,
    /// Whether the query may contain spaces.
    pub spaces: TriggerSpaces,
    /// Stateless predicate for query characters, replacing a browser regex.
    pub pattern: Option<fn(char) -> bool>,
    /// Maximum query length in UTF-16 units.
    #[doc(alias = "maxLength")]
    pub max_length: usize,
}

impl TriggerRule {
    /// Creates a word-boundary rule that accepts a single word.
    pub fn new(marker: impl Into<SharedString>) -> Self {
        Self {
            r#char: marker.into(),
            boundary: TriggerBoundary::Word,
            spaces: TriggerSpaces::Disallow,
            pattern: None,
            max_length: 50,
        }
    }
}

/// Native placement and lifecycle of a trigger menu's content.
#[derive(Clone, Debug, Default)]
pub struct TriggerMenuContentProps {
    /// Which side of the caret or anchor to use.
    pub side: Option<crate::platform::Side>,
    /// How the list aligns with the caret or anchor.
    pub align: Option<crate::platform::Align>,
    /// Space between the caret and the list.
    #[doc(alias = "sideOffset")]
    pub side_offset: Option<gpui::Pixels>,
    /// Shift along the anchor.
    #[doc(alias = "alignOffset")]
    pub align_offset: Option<gpui::Pixels>,
    /// Space to leave at the edge of the window.
    #[doc(alias = "collisionPadding")]
    pub collision_padding: Option<gpui::Pixels>,
    /// Clearance for an app-drawn arrow.
    #[doc(alias = "arrowPadding")]
    pub arrow_padding: Option<gpui::Pixels>,
    /// An explicit anchor instead of the measured caret bounds.
    pub anchor: Option<crate::platform::Anchor>,
    /// Whether hidden content stays mounted.
    #[doc(alias = "keepMounted")]
    pub keep_mounted: bool,
}

impl TriggerMenuContentProps {
    pub(crate) fn position_options(&self) -> crate::platform::PositionOptions {
        crate::platform::PositionProps {
            side: self.side,
            align: self.align,
            side_offset: self.side_offset,
            align_offset: self.align_offset,
            collision_padding: self.collision_padding,
            arrow_padding: self.arrow_padding,
            anchor: self.anchor.clone(),
        }
        .options(Default::default())
    }
}

/// Native render state for trigger menu content.
#[derive(Clone, Debug)]
pub struct TriggerMenuContentState<'a> {
    /// Input styling of the open list, either "keyboard" or "pointer".
    pub modality: Option<&'static str>,
    /// Active argument, when selecting command arguments.
    pub argument: Option<&'a TriggerArgument>,
    /// Visible suggestion data in selection order.
    pub items: Vec<&'a TriggerMenuDataItem>,
    /// Whether the menu is open.
    pub open: bool,
    /// Current query.
    pub query: &'a str,
    /// Loading or error status.
    pub status: &'a crate::lists::AsyncOptionsStatus,
    /// Marker that opened the current list.
    pub trigger: Option<&'a SharedString>,
}

/// State of the list within the content.
pub type TriggerMenuListState<'a> = TriggerMenuContentState<'a>;

/// Application rendering for a trigger list and its chrome.
pub type TriggerMenuContentRenderer = dyn for<'a> Fn(TriggerMenuContentState<'a>) -> Div;

/// The positioned content shell surrounding the suggestion list.
#[derive(Clone)]
pub struct TriggerMenuContent {
    pub(crate) props: TriggerMenuContentProps,
    pub(crate) render: Rc<TriggerMenuContentRenderer>,
}

impl TriggerMenuContent {
    /// Creates a renderer for the suggestion panel.
    pub fn new(
        props: TriggerMenuContentProps,
        render: impl for<'a> Fn(TriggerMenuContentState<'a>) -> Div + 'static,
    ) -> Self {
        Self {
            props,
            render: Rc::new(render),
        }
    }
}

impl std::fmt::Debug for TriggerMenuContent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TriggerMenuContent")
            .field("props", &self.props)
            .finish_non_exhaustive()
    }
}

/// Empty-list state supplied to the application's empty renderer.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TriggerMenuEmptyState<'a> {
    /// Whether there are no matching suggestions.
    pub empty: bool,
    /// Whether results are still loading.
    pub loading: bool,
    /// Current query.
    pub query: &'a str,
}

/// Argument hint at the caret.
#[derive(Clone, Debug)]
pub struct TriggerMenuHintState<'a> {
    /// Argument currently accepting input.
    pub argument: Option<&'a TriggerArgument>,
    /// Hint for the remaining arguments.
    pub hint: SharedString,
}

/// Native list status and the text announced to assistive technology.
#[derive(Clone, Debug)]
pub struct TriggerMenuStatusState<'a> {
    /// Argument currently accepting input.
    pub argument: Option<&'a TriggerArgument>,
    /// Number of matching items.
    pub count: usize,
    /// Whether the list is fetching results.
    pub loading: bool,
    /// Whether the menu is open.
    pub open: bool,
    /// Current loader status.
    pub status: &'a crate::lists::AsyncOptionsStatus,
    /// Localized message supplied by the menu or a loader.
    pub message: SharedString,
}

/// Render state of the editor attached to a trigger menu.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TriggerMenuInputState {
    /// Whether suggestions are open.
    pub open: bool,
    /// Marker that opened the active match.
    pub trigger: Option<SharedString>,
}

/// App rendering for the empty result.
pub type TriggerMenuEmptyRenderer = dyn for<'a> Fn(TriggerMenuEmptyState<'a>) -> Div;
/// App rendering for an argument hint.
pub type TriggerMenuHintRenderer = dyn for<'a> Fn(TriggerMenuHintState<'a>) -> Div;
/// App rendering for a loader status.
pub type TriggerMenuStatusRenderer = dyn for<'a> Fn(TriggerMenuStatusState<'a>) -> Div;

/// Binds a native input to trigger detection and insertion.
#[derive(Debug)]
pub struct TriggerMenuInput;

impl TriggerMenuInput {
    /// Attaches a native Token Input or detaches the current one.
    /// Cancelling the close of an open menu keeps the current editor attached.
    pub fn bind(
        menu: &mut TriggerMenu,
        editor: Option<&gpui::Entity<crate::token_input::TokenInput>>,
        cx: &mut gpui::Context<TriggerMenu>,
    ) {
        menu.follow_token_editor(editor, cx);
    }

    /// Returns the input state for its app renderer.
    #[must_use]
    pub fn state(menu: &TriggerMenu) -> TriggerMenuInputState {
        TriggerMenuInputState {
            open: menu.is_open(),
            trigger: menu.matched().map(|matched| matched.trigger.clone()),
        }
    }
}

/// A suggestion group within a list.
#[derive(Debug)]
pub struct TriggerMenuGroup;

impl TriggerMenuGroup {
    /// Creates a labelled group.
    #[must_use]
    pub fn entry(
        label: impl Into<SharedString>,
        items: impl IntoIterator<Item = TriggerMenuDataItem>,
    ) -> TriggerMenuDataEntry {
        TriggerMenuDataEntry::Group(TriggerMenuDataGroup {
            r#type: crate::lists::GroupType::Group,
            label: label.into(),
            items: items.into_iter().collect(),
        })
    }
}

/// A decorative divider skipped by keyboard navigation.
#[derive(Debug)]
pub struct TriggerMenuSeparator;

impl TriggerMenuSeparator {
    /// Adds a divider to the suggestions.
    #[must_use]
    pub const fn entry() -> TriggerMenuDataEntry {
        TriggerMenuDataEntry::Separator
    }
}

/// Properties for an icon inside a suggestion.
#[derive(Clone, Copy, Debug, Default)]
pub struct TriggerMenuItemIconProps {
    /// Whether the icon mirrors in right-to-left text.
    pub mirror: bool,
}

/// Render state of an item's icon.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TriggerMenuItemIconState {
    /// Whether the renderer should flip this artwork in right-to-left text.
    pub mirror: bool,
}

/// Decorative icon rendered inside an app's suggestion row.
#[derive(Debug)]
pub struct TriggerMenuItemIcon;

impl TriggerMenuItemIcon {
    /// Renders decoration with its authored direction setting.
    pub fn bind(
        props: TriggerMenuItemIconProps,
        render: impl FnOnce(TriggerMenuItemIconState) -> gpui::AnyElement,
    ) -> gpui::AnyElement {
        use gpui::prelude::*;
        let artwork = render(TriggerMenuItemIconState {
            mirror: props.mirror,
        });
        crate::lists::icons::graphic("trigger-menu-item-icon", gpui::div().child(artwork))
            .into_any_element()
    }
}

/// Shape of the root's options and slots.
#[derive(Debug)]
pub struct TriggerMenuPrimitive;

impl TriggerMenuPrimitive {
    /// Option schema used for native root configuration.
    #[must_use]
    pub fn options() -> crate::kernel::PropSchema {
        use crate::kernel::PropKind;
        crate::kernel::PropSchema::default()
            .with("debug", PropKind::Boolean)
            .with("pendingAnnouncement", PropKind::String)
            .with("triggers", PropKind::Value)
            .with("editor", PropKind::Value)
            .with("open", PropKind::Boolean)
            .with("dismissible", PropKind::Boolean)
            .with("onDismissAttempt", PropKind::Callback)
            .with("onOpenChange", PropKind::Callback)
            .with("onOpenChangeComplete", PropKind::Callback)
            .with("onQueryChange", PropKind::Callback)
            .with("onHighlight", PropKind::Callback)
            .with("onSelect", PropKind::Callback)
            .with("status", PropKind::Value)
            .with("autoHighlight", PropKind::Boolean)
            .with("loop", PropKind::Boolean)
            .with("shortcut", PropKind::String)
            .with("controller", PropKind::Value)
    }

    /// Slots configured on the native root.
    #[must_use]
    pub const fn slots() -> [&'static str; 11] {
        [
            "content",
            "empty",
            "group",
            "group-label",
            "hint",
            "input",
            "item",
            "item-icon",
            "list",
            "separator",
            "status",
        ]
    }
}

/// A list renderer for visible suggestions and their current state.
#[derive(Clone)]
pub struct TriggerMenuList(pub(crate) Rc<TriggerMenuContentRenderer>);

impl TriggerMenuList {
    /// Builds the list element around the native suggestion rows.
    pub fn new(render: impl for<'a> Fn(TriggerMenuListState<'a>) -> Div + 'static) -> Self {
        Self(Rc::new(render))
    }
}

impl std::fmt::Debug for TriggerMenuList {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TriggerMenuList").finish_non_exhaustive()
    }
}

macro_rules! suggestion_slot {
    ($(#[$doc:meta])* $name:ident, $state:ident, $render:ident, $field:ident) => {
        $(#[$doc])*
        #[derive(Clone)]
        pub struct $name(Rc<$render>);

        impl $name {
            /// Creates the app's renderer for this slot.
            pub fn new(render: impl for<'a> Fn($state<'a>) -> Div + 'static) -> Self {
                Self(Rc::new(render))
            }

            /// Applies this renderer to the app's parts.
            pub fn bind(self, parts: &mut TriggerMenuParts) {
                parts.$field = self.0.into();
            }
        }

        impl std::fmt::Debug for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.debug_struct(stringify!($name)).finish_non_exhaustive()
            }
        }
    };
}

suggestion_slot!(
    /// Slot shown when a query has no results.
    TriggerMenuEmpty,
    TriggerMenuEmptyState,
    TriggerMenuEmptyRenderer,
    empty
);
suggestion_slot!(
    /// Slot showing the current argument hint.
    TriggerMenuHint,
    TriggerMenuHintState,
    TriggerMenuHintRenderer,
    hint
);
suggestion_slot!(
    /// Slot for asynchronous loading and failure information.
    TriggerMenuStatus,
    TriggerMenuStatusState,
    TriggerMenuStatusRenderer,
    status
);

/// Options for a suggestion supplied by the application.
#[derive(Clone)]
pub struct TriggerMenuItemProps {
    /// Suggestion value reported on selection.
    pub value: SharedString,
    /// Visible and accessible label.
    pub label: SharedString,
    /// Whether the item can be selected.
    pub disabled: bool,
    /// Optional position among suggestions.
    pub index: Option<usize>,
    /// Extra text used when matching the query.
    pub keywords: Vec<SharedString>,
    /// Receives a selection before the root callback.
    #[doc(alias = "onSelect")]
    pub on_select: Option<Rc<OnTriggerMenuSelect>>,
}

impl std::fmt::Debug for TriggerMenuItemProps {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TriggerMenuItemProps")
            .field("value", &self.value)
            .field("label", &self.label)
            .field("disabled", &self.disabled)
            .field("index", &self.index)
            .finish_non_exhaustive()
    }
}

/// Binds a suggestion to the native menu's ordered item data.
#[derive(Clone, Debug)]
pub struct TriggerMenuItem(pub(crate) TriggerMenuItemProps);

impl TriggerMenuItem {
    /// Defines a suggestion using the application-provided properties.
    #[must_use]
    pub fn new(props: TriggerMenuItemProps) -> Self {
        Self(props)
    }
}

/// Converts a selected suggestion and its arguments to editor content.
pub type TriggerInsert = dyn Fn(
    &TriggerMenuDataItem,
    &TriggerMatch,
    &std::collections::BTreeMap<String, String>,
) -> crate::text::EditorContent;

/// Options for rendering a suggestion group heading.
#[derive(Clone, Debug, Default)]
pub struct TriggerMenuGroupLabelProps {
    /// Overrides the label inherited from the group data.
    pub group: Option<SharedString>,
}

/// Label for a data-defined suggestion group.
#[derive(Debug)]
pub struct TriggerMenuGroupLabel;

impl TriggerMenuGroupLabel {
    /// Resolves the visible group label and renders it.
    pub fn bind(
        inherited: SharedString,
        props: TriggerMenuGroupLabelProps,
        render: impl FnOnce(SharedString) -> Div,
    ) -> Div {
        render(props.group.unwrap_or(inherited))
    }
}
