//! Menu parts from `components/menu/menu.ts`.
//!
//! Use `Menu::new(label, data, window, cx).parts(parts)` to supply the
//! trigger, content, and item elements. GPUI attaches semantics and
//! handlers to native elements and measures their anchor bounds.
//!
//! Provide a visible label alongside the item key.
//!
//! ```compile_fail,E0061
//! use gpui_ui_sdk::menu::MenuItem;
//! let unlabelled = MenuItem::action("copy");
//! ```

use gpui::{Div, SharedString};
use std::rc::Rc;

pub use crate::menus::{
    Menu, MenuEntry, MenuItem, MenuItemKind, MenuOpenChanged, MenuSelection, MenuSource,
};

/// State for a menu trigger renderer.
#[derive(Clone, Debug)]
pub struct MenuTriggerState {
    /// Accessible trigger name.
    pub label: SharedString,
    /// Whether this trigger's menu is open.
    pub open: bool,
    /// Whether the trigger has focus.
    pub focused: bool,
    /// Whether the trigger is disabled.
    pub disabled: bool,
}

/// State for the menu content renderer.
#[derive(Clone, Debug)]
pub struct MenuContentState {
    /// Input mode for this panel, either "keyboard" or "pointer".
    /// It remains available during exit and clears when the panel finishes hiding.
    pub modality: Option<&'static str>,
    /// Nesting level, with zero for the root content.
    pub depth: usize,
    /// Whether the content is open.
    pub open: bool,
    /// Whether the content is a submenu.
    pub nested: bool,
    /// Resolved presentation for this open session.
    pub presentation: crate::popups::Presentation,
    /// Data passed from the opening trigger or controller.
    pub payload: Option<crate::lists::Value>,
}

/// State for a menu item renderer.
#[derive(Clone, Debug)]
pub struct MenuItemState {
    /// The data for this item.
    pub item: MenuItem,
    /// Whether this item is highlighted in its own panel. A parent and
    /// an open submenu can each highlight a row at the same time.
    pub highlighted: bool,
    /// Whether its submenu is open.
    pub expanded: bool,
    /// Whether the item is disabled.
    pub disabled: bool,
    /// Whether an asynchronous action is pending.
    pub pending: bool,
    /// The last error from this item's asynchronous action.
    pub error: Option<SharedString>,
    /// Whether its checkbox or radio item is checked.
    pub checked: Option<bool>,
}

/// Renderers for menu slots. Each renderer returns an element that the
/// core decorates with the relevant accessibility attributes and events.
#[derive(Clone)]
pub struct MenuParts {
    /// Renders the trigger.
    pub trigger: Rc<dyn Fn(MenuTriggerState) -> Div>,
    /// Renders the root or nested content.
    pub content: Rc<dyn Fn(MenuContentState) -> Div>,
    /// Renders a menu item, including checkboxes, radios and submenu triggers.
    pub item: Rc<dyn Fn(MenuItemState) -> Div>,
    /// Returns the accessible group name and its visual heading from the data label.
    pub group_label: Rc<dyn Fn(SharedString) -> (SharedString, Div)>,
    /// Renders a separator.
    pub separator: Rc<dyn Fn() -> Div>,
}

impl std::fmt::Debug for MenuParts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MenuParts").finish_non_exhaustive()
    }
}

/// Called before a menu opens or closes. A close proposal includes its
/// optional `return_value`. Use `details.cancel()` to veto the change.
pub type OnMenuOpenChange = dyn Fn(
    bool,
    &mut crate::popups::PopupOpenChangeDetails<'_, SharedString, MenuOpenChangeReason>,
);

/// A command menu's initial keyboard focus when it opens.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum MenuInitialFocus {
    /// Focus and highlight the first item in display order.
    #[default]
    First,
    /// Focus and highlight the last item in display order.
    Last,
    /// Focus the menu itself and leave any existing highlight unchanged.
    Popup,
    /// Leave focus and the highlight unchanged.
    None,
}

/// Options for opening a command menu.
#[derive(Debug, Default)]
pub struct MenuOpenOptions {
    /// Where to move focus on open or reopen. Defaults to [`MenuInitialFocus::First`].
    pub focus: MenuInitialFocus,
    /// Data for the content renderer. `Some(Some(value))` supplies a payload
    /// and `Some(None)` explicitly clears it. Omitting this field clears the
    /// payload on initial open and preserves it when the menu is already open.
    pub payload: Option<Option<crate::lists::Value>>,
    /// Why this payload and open were requested.
    pub reason: Option<MenuPayloadChangeReason>,
    /// Input initiating the request.
    pub event: Option<crate::kernel::InputEvent>,
    /// An alternate anchor for this session.
    pub anchor: Option<crate::platform::Anchor>,
    /// Sending requests an imperative close. Dropping the sender has no effect.
    pub signal: Option<futures_channel::oneshot::Receiver<()>>,
}

/// Reason and event overrides shared by Menu open-state writers.
pub type MenuChangeOptions = crate::kernel::ChangeOptions<MenuOpenChangeReason>;

/// A menu close request and its optional result.
#[derive(Clone, Debug, Default)]
pub struct MenuCloseOptions {
    /// Why the menu closes.
    pub reason: Option<MenuOpenChangeReason>,
    /// Input initiating the request.
    pub event: Option<crate::kernel::InputEvent>,
    /// Value delivered to callers waiting for this menu to close.
    #[doc(alias = "returnValue")]
    pub return_value: Option<SharedString>,
}

impl From<MenuChangeOptions> for MenuCloseOptions {
    fn from(options: MenuChangeOptions) -> Self {
        Self {
            reason: options.reason,
            event: options.event,
            return_value: None,
        }
    }
}

use crate::popups::{PopupResult, PopupResultReason};

pub(crate) struct MenuClosed<R, T>(
    pub(crate) futures_channel::oneshot::Receiver<PopupResult<R, PopupResultReason<T>>>,
);

impl<R: 'static, T: 'static> crate::kernel::PromiseLike for MenuClosed<R, T> {}

impl<R: 'static, T: 'static> crate::kernel::ActionResult for MenuClosed<R, T> {
    fn into_pending(self) -> Result<Option<crate::kernel::Pending>, crate::kernel::CanceledAction> {
        Ok(None)
    }
}

impl<R, T> Future for MenuClosed<R, T> {
    type Output = PopupResult<R, PopupResultReason<T>>;

    fn poll(
        self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Self::Output> {
        std::pin::Pin::new(&mut self.get_mut().0)
            .poll(cx)
            .map(|result| {
                result.unwrap_or(PopupResult {
                    reason: PopupResultReason::Unmount,
                    source: crate::kernel::ChangeSource::Programmatic,
                    return_value: None,
                })
            })
    }
}

/// Imperative access to one menu entity.
#[derive(Clone, Debug, Default)]
pub struct MenuController(
    pub(crate) Rc<std::cell::RefCell<std::rc::Weak<crate::menus::MenuState>>>,
    Vec<SharedString>,
);

/// Identifies a pending action in the controller's menu.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MenuWaitKey<'a> {
    /// An arbitrary key local to this menu or submenu.
    Key(&'a str),
    /// A native data item path, including its root section, or a single
    /// `shortcut:<value>` key for a root data shortcut.
    Path(&'a [&'a str]),
}

impl<'a> From<&'a str> for MenuWaitKey<'a> {
    fn from(key: &'a str) -> Self {
        Self::Key(key)
    }
}

impl<'a> From<&'a [&'a str]> for MenuWaitKey<'a> {
    fn from(path: &'a [&'a str]) -> Self {
        Self::Path(path)
    }
}

impl<'a, const N: usize> From<&'a [&'a str; N]> for MenuWaitKey<'a> {
    fn from(path: &'a [&'a str; N]) -> Self {
        Self::Path(path)
    }
}

/// Operations available to a menu caller.
pub type MenuApi = MenuController;

/// Creates a menu controller for use with `Menu::controller`.
#[must_use]
#[doc(alias = "createMenuController")]
pub fn create_menu_controller() -> MenuController {
    MenuController::default()
}

impl MenuController {
    /// Opens the menu and resolves once it closes or unmounts.
    ///
    /// ```compile_fail
    /// use gpui_ui_sdk::{menu::MenuController, kernel::ChangeReason, popups::PopupResultReason};
    /// async fn caller(menu: &MenuController, window: &mut gpui::Window, cx: &mut gpui::App) {
    ///     let result = menu.open(Default::default(), window, cx).await;
    ///     let _: PopupResultReason<ChangeReason> = result.reason;
    /// }
    /// ```
    pub fn open(
        &self,
        mut options: MenuOpenOptions,
        window: &mut gpui::Window,
        cx: &mut gpui::App,
    ) -> impl Future<Output = PopupResult<SharedString, PopupResultReason<MenuOpenChangeReason>>>
    + crate::kernel::ActionResult
    + use<> {
        options
            .reason
            .get_or_insert(MenuPayloadChangeReason::Imperative);
        self.show(options, None, window, cx)
    }

    /// The last payload accepted by this menu, also readable during callbacks.
    /// For a submenu this is independent of the root payload rendered by its content.
    #[must_use]
    #[doc(alias = "getPayload")]
    pub fn get_payload(&self) -> Option<crate::lists::Value> {
        self.state()?.scoped_payload(&self.1)
    }

    /// Closes the menu.
    pub fn close(&self, options: MenuCloseOptions, cx: &mut gpui::App) -> bool {
        let menu = self.target();
        menu.is_some_and(|menu| {
            menu.update(cx, |menu, cx| {
                if !self.1.is_empty() {
                    return menu.close_scoped(&self.1, options, cx);
                }
                menu.request_close_with_result(
                    options
                        .reason
                        .unwrap_or(MenuOpenChangeReason::Imperative)
                        .into(),
                    options.event,
                    options.return_value,
                    cx,
                )
            })
            .unwrap_or(false)
        })
    }

    /// Whether this menu is logically open. A hidden submenu can stay open
    /// while its parent retains content. A detached controller returns false.
    #[must_use]
    #[doc(alias = "isOpen")]
    pub fn is_open(&self) -> bool {
        self.state().is_some_and(|state| state.scoped_open(&self.1))
    }

    /// Focuses the current trigger, including an independently bound button.
    pub fn focus(&self, window: &mut gpui::Window, cx: &mut gpui::App) {
        if let Some(focus) = self
            .entity()
            .and_then(|menu| menu.read(cx).controller_focus(&self.1, cx))
        {
            focus.focus(window, cx);
        }
    }

    /// Requests the given open state.
    #[doc(alias = "setOpen")]
    pub fn set_open(
        &self,
        open: bool,
        options: MenuChangeOptions,
        window: &mut gpui::Window,
        cx: &mut gpui::App,
    ) -> bool {
        if open {
            let menu = self.target();
            menu.is_some_and(|menu| {
                menu.update(cx, |menu, cx| {
                    if !self.1.is_empty() {
                        return menu.open_scoped(&self.1, options, window, cx);
                    }
                    menu.request_controller_open(
                        MenuOpenOptions {
                            event: options.event,
                            ..Default::default()
                        },
                        options
                            .reason
                            .unwrap_or(MenuOpenChangeReason::Imperative)
                            .into(),
                        window,
                        cx,
                    )
                })
                .unwrap_or(false)
            })
        } else {
            self.close(options.into(), cx)
        }
    }

    /// Requests the opposite of the current open state.
    pub fn toggle(
        &self,
        options: MenuChangeOptions,
        window: &mut gpui::Window,
        cx: &mut gpui::App,
    ) -> bool {
        self.set_open(!self.is_open(), options, window, cx)
    }
}

impl Default for MenuParts {
    fn default() -> Self {
        use gpui::ParentElement;
        Self {
            trigger: Rc::new(|state| gpui::div().child(state.label)),
            content: Rc::new(|_| gpui::div()),
            item: Rc::new(|state| gpui::div().child(state.item.label)),
            group_label: Rc::new(|label| (label.clone(), gpui::div().child(label))),
            separator: Rc::new(gpui::div),
        }
    }
}

/// Menu entries supplied as data.
pub type MenuData = Vec<MenuDataItem>;

/// One item or group of entries.
pub type MenuDataItem = MenuEntry;

/// Why the menu opened or closed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MenuOpenChangeReason {
    /// The anchor became hidden.
    #[doc(alias = "anchor-hidden")]
    AnchorHidden,
    /// Window back navigation.
    #[doc(alias = "back")]
    Back,
    /// A close control was pressed.
    #[doc(alias = "close-press")]
    ClosePress,
    /// Escape was pressed.
    #[doc(alias = "escape-key")]
    EscapeKey,
    /// Focus left the menu.
    #[doc(alias = "focus-out")]
    FocusOut,
    /// An imperative caller changed the menu.
    #[doc(alias = "imperative")]
    Imperative,
    /// An item was chosen.
    #[doc(alias = "item-press")]
    ItemPress,
    /// A pointer pressed outside the menu.
    #[doc(alias = "outside-press")]
    OutsidePress,
    /// The ancestor menu closed.
    #[doc(alias = "parent-close")]
    ParentClose,
    /// A shortcut activated the menu.
    #[doc(alias = "shortcut")]
    Shortcut,
    /// Navigation switched to another menu.
    #[doc(alias = "submenu-switch")]
    SubmenuSwitch,
    /// A swipe dismissed the sheet.
    #[doc(alias = "swipe")]
    Swipe,
    /// Hover opened a trigger.
    #[doc(alias = "trigger-hover")]
    TriggerHover,
    /// The trigger was pressed.
    #[doc(alias = "trigger-press")]
    TriggerPress,
    /// A pressed trigger was released.
    #[doc(alias = "trigger-release")]
    TriggerRelease,
    /// The active window lost focus.
    #[doc(alias = "window-blur")]
    WindowBlur,
}

impl From<crate::kernel::ChangeReason> for MenuOpenChangeReason {
    fn from(reason: crate::kernel::ChangeReason) -> Self {
        use crate::kernel::ChangeReason;
        match reason {
            ChangeReason::AnchorHidden => Self::AnchorHidden,
            ChangeReason::Back => Self::Back,
            ChangeReason::ClosePress => Self::ClosePress,
            ChangeReason::EscapeKey => Self::EscapeKey,
            ChangeReason::FocusOut => Self::FocusOut,
            ChangeReason::ItemPress => Self::ItemPress,
            ChangeReason::OutsidePress => Self::OutsidePress,
            ChangeReason::ParentClose => Self::ParentClose,
            ChangeReason::Shortcut => Self::Shortcut,
            ChangeReason::SubmenuSwitch => Self::SubmenuSwitch,
            ChangeReason::Swipe => Self::Swipe,
            ChangeReason::TriggerHover => Self::TriggerHover,
            ChangeReason::TriggerPress => Self::TriggerPress,
            ChangeReason::TriggerRelease => Self::TriggerRelease,
            ChangeReason::WindowBlur => Self::WindowBlur,
            _ => Self::Imperative,
        }
    }
}

impl From<MenuOpenChangeReason> for crate::kernel::ChangeReason {
    fn from(reason: MenuOpenChangeReason) -> Self {
        use MenuOpenChangeReason as Menu;
        match reason {
            Menu::AnchorHidden => Self::AnchorHidden,
            Menu::Back => Self::Back,
            Menu::ClosePress => Self::ClosePress,
            Menu::EscapeKey => Self::EscapeKey,
            Menu::FocusOut => Self::FocusOut,
            Menu::Imperative => Self::Imperative,
            Menu::ItemPress => Self::ItemPress,
            Menu::OutsidePress => Self::OutsidePress,
            Menu::ParentClose => Self::ParentClose,
            Menu::Shortcut => Self::Shortcut,
            Menu::SubmenuSwitch => Self::SubmenuSwitch,
            Menu::Swipe => Self::Swipe,
            Menu::TriggerHover => Self::TriggerHover,
            Menu::TriggerPress => Self::TriggerPress,
            Menu::TriggerRelease => Self::TriggerRelease,
            Menu::WindowBlur => Self::WindowBlur,
        }
    }
}

/// Dismissal gestures that can be refused.
pub type MenuDismissReason = crate::kernel::DismissAttemptReason;
/// Where focus moves after the menu closes.
pub type MenuFinalFocus = crate::popups::PopupFocusTarget;

/// Settings for a native menu root.
#[derive(Clone)]
pub struct MenuOptions {
    /// Enables diagnostics about duplicate item values.
    pub debug: bool,
    /// Sheet, anchored popup, or a presentation chosen from the native input and viewport.
    pub presentation: crate::popups::Presentation,
    /// The data used to construct rows and submenus.
    pub items: MenuData,
    /// Delay before opening a submenu on hover.
    pub delay: std::time::Duration,
    /// Keeps closing panels mounted for a native exit animation.
    pub exit_duration: std::time::Duration,
    /// Whether item shortcuts run while the menu is closed.
    #[doc(alias = "itemShortcuts")]
    pub item_shortcuts: bool,
    /// Receives proposals for a new content payload.
    #[doc(alias = "onPayloadChange")]
    pub on_payload_change: Option<Rc<OnMenuPayloadChange>>,
    /// Receives actions from plain items, including submenu items.
    #[doc(alias = "onAction")]
    pub on_action: Option<Rc<OnMenuAction>>,
    /// Receives cancelable checkbox proposals.
    #[doc(alias = "onCheckedChange")]
    pub on_checked_change: Option<Rc<OnMenuCheckedChange>>,
    /// Receives cancelable radio selection proposals.
    #[doc(alias = "onValueChange")]
    pub on_value_change: Option<Rc<OnMenuValueChange>>,
    /// Polite announcement after one second of continuous pending work in a
    /// menu or submenu. Defaults to "Loading". Use an empty string for silence.
    /// Mount [`crate::platform::prepare_announcements`] once in the window.
    #[doc(alias = "pendingAnnouncement")]
    pub pending_announcement: SharedString,
    /// Whether an uncontrolled menu starts open.
    #[doc(alias = "defaultOpen")]
    pub default_open: bool,
    /// Owner-supplied open state.
    pub open: Option<bool>,
    /// Whether navigation wraps at the last row.
    pub r#loop: bool,
    /// Mirrors submenu placement and horizontal navigation in right-to-left layouts.
    pub rtl: bool,
    /// Whether Escape, outside presses, Tab and window deactivation can dismiss the menu.
    /// Refusing Tab or window deactivation does not call `on_dismiss_attempt`.
    pub dismissible: bool,
    /// Overrides the menubar's modality. Standalone sheets default to full
    /// modality and popovers to pointer modality.
    pub modal: Option<crate::menubar::MenubarModal>,
    /// Called before the menu opens or closes.
    #[doc(alias = "onOpenChange")]
    pub on_open_change: Option<Rc<OnMenuOpenChange>>,
    /// Called when the menu has opened or closed.
    #[doc(alias = "onOpenChangeComplete")]
    pub on_open_change_complete: Option<Rc<dyn Fn(bool)>>,
    /// Called when a dismissal gesture is refused.
    #[doc(alias = "onDismissAttempt")]
    pub on_dismiss_attempt: Option<Rc<dyn Fn(crate::kernel::DismissAttemptDetails)>>,
    /// Optional handle for controlling the menu.
    pub controller: Option<MenuController>,
}

impl Default for MenuOptions {
    fn default() -> Self {
        Self {
            debug: false,
            presentation: crate::popups::Presentation::Popover,
            items: Vec::new(),
            delay: std::time::Duration::from_millis(100),
            exit_duration: std::time::Duration::ZERO,
            item_shortcuts: true,
            on_action: None,
            on_payload_change: None,
            on_checked_change: None,
            on_value_change: None,
            pending_announcement: crate::kernel::DEFAULT_PENDING_ANNOUNCEMENT.into(),
            default_open: false,
            open: None,
            r#loop: true,
            rtl: false,
            dismissible: true,
            modal: None,
            on_open_change: None,
            on_open_change_complete: None,
            on_dismiss_attempt: None,
            controller: None,
        }
    }
}

impl std::fmt::Debug for MenuOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MenuOptions")
            .field("items", &self.items)
            .field("open", &self.open)
            .field("r#loop", &self.r#loop)
            .field("rtl", &self.rtl)
            .field("dismissible", &self.dismissible)
            .field("modal", &self.modal)
            .finish_non_exhaustive()
    }
}

/// Native event and source for a menu item action.
#[derive(Clone, Debug)]
pub struct MenuActionDetails {
    /// Click or key event that ran the item. A data shortcut supplies only its source.
    pub event: Option<crate::kernel::InputEvent>,
    /// Device or caller that chose the item.
    pub source: crate::kernel::ChangeSource,
}

/// Receives an item value and optionally starts an asynchronous action.
pub type OnMenuAction =
    dyn Fn(&SharedString, MenuActionDetails) -> Option<gpui::Task<Result<(), SharedString>>>;

/// Why an item's checked state changed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MenuCheckedChangeReason {
    /// A direct application update.
    #[doc(alias = "imperative")]
    Imperative,
    /// Activation of an item.
    #[doc(alias = "item-press")]
    ItemPress,
}

/// Why a radio group's value changed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MenuValueChangeReason {
    /// A direct application update.
    #[doc(alias = "imperative")]
    Imperative,
    /// Activation of an item.
    #[doc(alias = "item-press")]
    ItemPress,
}

/// Cancelable checkbox proposal and its item value.
#[derive(Debug)]
pub struct MenuCheckedChangeDetails<'a> {
    /// The checkbox item value.
    pub value: &'a SharedString,
    /// Change metadata and cancellation.
    pub change:
        &'a mut crate::kernel::ChangeDetails<MenuCheckedChangeReason, crate::kernel::InputEvent>,
}

impl MenuCheckedChangeDetails<'_> {
    /// Leaves the checkbox unchanged.
    pub fn cancel(&mut self) {
        self.change.cancel();
    }
}

/// Cancelable radio selection proposal and its group name.
#[derive(Debug)]
pub struct MenuValueChangeDetails<'a> {
    /// Radio group whose value would change.
    pub group: &'a SharedString,
    /// Change metadata and cancellation.
    pub change:
        &'a mut crate::kernel::ChangeDetails<MenuValueChangeReason, crate::kernel::InputEvent>,
}

impl MenuValueChangeDetails<'_> {
    /// Leaves the radio value unchanged.
    pub fn cancel(&mut self) {
        self.change.cancel();
    }
}

/// Receives a proposed checkbox state.
pub type OnMenuCheckedChange = dyn Fn(bool, MenuCheckedChangeDetails<'_>);
/// Receives a proposed radio value.
pub type OnMenuValueChange = dyn Fn(&SharedString, MenuValueChangeDetails<'_>);

/// Called before a command selects its item or starts an action.
pub type OnMenuItemSelect = dyn Fn(
    &MenuSelection,
    &mut bool,
    MenuActionDetails,
) -> Option<gpui::Task<Result<(), SharedString>>>;

/// Options for a plain command item.
#[derive(Clone)]
pub struct MenuItemProps {
    /// Value passed to the action callback.
    pub value: SharedString,
    /// Text used for accessibility and typeahead.
    pub label: SharedString,
    /// Whether selection is blocked.
    pub disabled: bool,
    /// Whether accepting the item dismisses the menu.
    #[doc(alias = "closeOnSelect")]
    pub close_on_select: bool,
    /// Whether the action is destructive. The application chooses the style.
    pub destructive: bool,
    /// Shortcut assigned to this item.
    pub shortcut: Option<SharedString>,
    /// Receives activation before the root's action.
    #[doc(alias = "onSelect")]
    pub on_select: Option<Rc<OnMenuItemSelect>>,
}

impl std::fmt::Debug for MenuItemProps {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MenuItemProps")
            .field("value", &self.value)
            .field("label", &self.label)
            .field("disabled", &self.disabled)
            .field("destructive", &self.destructive)
            .finish_non_exhaustive()
    }
}

/// Options for a checkbox menu item.
#[derive(Clone)]
pub struct MenuCheckboxItemProps {
    /// Item identity.
    pub value: SharedString,
    /// Text used for accessibility and typeahead.
    pub label: SharedString,
    /// Owner-controlled checked state.
    pub checked: Option<bool>,
    /// Initial unchecked or checked state.
    #[doc(alias = "defaultChecked")]
    pub default_checked: bool,
    /// Whether selection is blocked.
    pub disabled: bool,
    /// Whether accepting the item dismisses the menu.
    #[doc(alias = "closeOnSelect")]
    pub close_on_select: bool,
    /// Receives checkbox state proposals.
    #[doc(alias = "onCheckedChange")]
    pub on_checked_change: Option<Rc<OnMenuCheckedChange>>,
}

impl std::fmt::Debug for MenuCheckboxItemProps {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MenuCheckboxItemProps")
            .field("value", &self.value)
            .field("label", &self.label)
            .field("checked", &self.checked)
            .field("disabled", &self.disabled)
            .finish_non_exhaustive()
    }
}

/// Render state of a checkbox item.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MenuCheckboxItemState {
    /// Whether the item is checked.
    pub checked: bool,
    /// Whether the item is disabled.
    pub disabled: bool,
    /// Whether the item is highlighted.
    pub highlighted: bool,
}

/// A checkbox entry checked by the common menu behavior.
#[derive(Debug)]
pub struct MenuCheckboxItem;

impl MenuCheckboxItem {
    /// Creates a checkbox entry in the menu's ordered content.
    #[must_use]
    pub fn entry(props: MenuCheckboxItemProps) -> MenuEntry {
        let mut item = MenuItem::checkbox(
            props.value,
            props.label,
            props.checked.unwrap_or(props.default_checked),
        );
        item.disabled = props.disabled;
        item.close_on_select = props.close_on_select;
        item.handlers.controlled = props.checked.is_some();
        item.handlers.checked = props.on_checked_change;
        item.into()
    }

    /// Reads the checkbox state from a rendered row.
    #[must_use]
    pub fn state(item: &MenuItemState) -> Option<MenuCheckboxItemState> {
        matches!(item.item.kind, MenuItemKind::Checkbox(_)).then_some(MenuCheckboxItemState {
            checked: item.checked.unwrap_or(false),
            disabled: item.disabled,
            highlighted: item.highlighted,
        })
    }
}

/// Options for a radio group.
#[derive(Clone)]
pub struct MenuRadioGroupProps {
    /// Owner-controlled choice, including a controlled empty choice.
    pub value: Option<Option<SharedString>>,
    /// Initial choice when uncontrolled.
    #[doc(alias = "defaultValue")]
    pub default_value: Option<SharedString>,
    /// Receives a proposed choice.
    #[doc(alias = "onValueChange")]
    pub on_value_change: Option<Rc<OnMenuValueChange>>,
}

impl std::fmt::Debug for MenuRadioGroupProps {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MenuRadioGroupProps")
            .field("value", &self.value)
            .field("default_value", &self.default_value)
            .finish_non_exhaustive()
    }
}

/// Current selection in a radio group.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MenuRadioGroupState {
    /// The selected item value, if any.
    pub value: Option<SharedString>,
}

/// One radio group within a content panel.
#[derive(Debug)]
pub struct MenuRadioGroup;

impl MenuRadioGroup {
    /// Creates a group and scopes all radio entries to its identity.
    #[must_use]
    pub fn entry(
        name: impl Into<SharedString>,
        label: Option<SharedString>,
        props: MenuRadioGroupProps,
        entries: impl IntoIterator<Item = MenuRadioItemProps>,
    ) -> MenuEntry {
        let name = name.into();
        let controlled = props.value.is_some();
        let selected = props.value.unwrap_or(props.default_value);
        MenuGroup::entry(
            label,
            entries.into_iter().map(|entry| {
                let checked = selected.as_ref() == Some(&entry.value);
                let mut item = MenuRadioItem::item(name.clone(), entry, checked);
                item.handlers.controlled = controlled;
                item.handlers.radio.clone_from(&props.on_value_change);
                item.into()
            }),
        )
    }
}

/// Options for one radio choice.
#[derive(Clone, Debug)]
pub struct MenuRadioItemProps {
    /// Choice identity.
    pub value: SharedString,
    /// Text used for accessibility and typeahead.
    pub label: SharedString,
    /// Whether choosing the item is blocked.
    pub disabled: bool,
    /// Whether accepting the item dismisses the menu.
    #[doc(alias = "closeOnSelect")]
    pub close_on_select: bool,
}

/// Current state of a radio item.
pub type MenuRadioItemState = MenuCheckboxItemState;

/// A choice that selects one value in its group.
#[derive(Debug)]
pub struct MenuRadioItem;

impl MenuRadioItem {
    fn item(group: SharedString, props: MenuRadioItemProps, checked: bool) -> MenuItem {
        let mut item = MenuItem::radio(group, props.value, props.label, checked);
        item.disabled = props.disabled;
        item.close_on_select = props.close_on_select;
        item
    }

    /// Reads the radio state from a rendered row.
    #[must_use]
    pub fn state(item: &MenuItemState) -> Option<MenuRadioItemState> {
        matches!(item.item.kind, MenuItemKind::Radio { .. }).then_some(MenuRadioItemState {
            checked: item.checked.unwrap_or(false),
            disabled: item.disabled,
            highlighted: item.highlighted,
        })
    }
}

/// A labelled or unlabelled group of menu entries.
#[derive(Debug)]
pub struct MenuGroup;

impl MenuGroup {
    /// Creates a group of items and separators.
    #[must_use]
    pub fn entry(
        label: Option<SharedString>,
        entries: impl IntoIterator<Item = MenuEntry>,
    ) -> MenuEntry {
        MenuEntry::Group(label, entries.into_iter().collect())
    }
}

/// A visual divider between groups.
#[derive(Debug)]
pub struct MenuSeparator;

impl MenuSeparator {
    /// Inserts a non-navigable separator.
    #[must_use]
    pub const fn entry() -> MenuEntry {
        MenuEntry::Separator
    }
}

/// Placement and lifetime options for the menu content.
#[derive(Clone, Debug, Default)]
pub struct MenuContentProps {
    /// Name for the panel when it differs from its trigger.
    pub label: Option<SharedString>,
    /// Which edge of the trigger the menu opens against.
    pub side: Option<crate::platform::Side>,
    /// Alignment along that edge.
    pub align: Option<crate::platform::Align>,
    /// Gap from the trigger.
    #[doc(alias = "sideOffset")]
    pub side_offset: Option<gpui::Pixels>,
    /// Shift along the trigger.
    #[doc(alias = "alignOffset")]
    pub align_offset: Option<gpui::Pixels>,
    /// Space to leave around the window edges.
    #[doc(alias = "collisionPadding")]
    pub collision_padding: Option<gpui::Pixels>,
    /// Space between an arrow and the panel corners.
    #[doc(alias = "arrowPadding")]
    pub arrow_padding: Option<gpui::Pixels>,
    /// Overrides the trigger's measured bounds.
    pub anchor: Option<crate::platform::Anchor>,
    /// Where to return focus when the menu closes with focus inside it.
    /// An outside mouse press waits for release. Focus that moves elsewhere
    /// takes precedence. Pressing a recognized focusable control, tabbing
    /// out, or deactivating the window skips the return.
    #[doc(alias = "finalFocus")]
    pub final_focus: Option<MenuFinalFocus>,
    /// Retains root content while closed, hidden from interaction.
    /// Set [`MenuItem::submenu_keep_mounted`] separately for each submenu.
    #[doc(alias = "keepMounted")]
    pub keep_mounted: bool,
}

impl MenuContentProps {
    pub(crate) fn position_options(
        &self,
        vertical: bool,
        rtl: bool,
    ) -> crate::platform::PositionOptions {
        let placement = crate::platform::PositionProps {
            side: self.side,
            align: self.align,
            side_offset: self.side_offset,
            align_offset: self.align_offset,
            collision_padding: self.collision_padding,
            arrow_padding: self.arrow_padding,
            anchor: self.anchor.clone(),
        };
        placement.options(crate::platform::PositionOptions {
            side: if vertical {
                crate::platform::Side::InlineEnd
            } else {
                crate::platform::Side::Bottom
            },
            rtl,
            ..Default::default()
        })
    }
}

/// Owns the app element for the menu content and its placement properties.
#[derive(Clone)]
pub struct MenuContent {
    pub(crate) props: MenuContentProps,
    pub(crate) render: Rc<dyn Fn(MenuContentState) -> Div>,
    pub(crate) arrow: Option<MenuArrow>,
}

impl MenuContent {
    /// Creates app content that tracks native menu positioning and behavior.
    pub fn new(
        props: MenuContentProps,
        render: impl Fn(MenuContentState) -> Div + 'static,
    ) -> Self {
        Self {
            props,
            render: Rc::new(render),
            arrow: None,
        }
    }
}

impl MenuContent {
    /// Places an app-drawn arrow on the edge toward the anchor.
    #[must_use]
    pub fn arrow(mut self, arrow: MenuArrow) -> Self {
        self.arrow = Some(arrow);
        self
    }
}

impl std::fmt::Debug for MenuContent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MenuContent")
            .field("props", &self.props)
            .finish_non_exhaustive()
    }
}

pub(crate) type RenderPanelArrow =
    Box<dyn FnOnce(crate::platform::PhysicalSide) -> gpui::AnyElement>;

#[derive(Debug, Default)]
pub(crate) struct MenuPosition {
    pub(crate) placement: std::cell::RefCell<crate::platform::Position>,
    arrow: std::cell::Cell<Option<crate::platform::ArrowPlacement>>,
}

pub(crate) struct PlacedMenuPanel {
    pub(crate) element: gpui::AnyElement,
    pub(crate) anchor: Option<crate::platform::PositionAnchor>,
    pub(crate) position: Rc<MenuPosition>,
    pub(crate) on_anchor_hidden: crate::platform::OnAnchorHidden,
    pub(crate) in_dialog: bool,
    pub(crate) options: crate::platform::PositionOptions,
    pub(crate) submenu_inset: Option<(gpui::DefiniteLength, gpui::AbsoluteLength)>,
    pub(crate) arrow: Option<RenderPanelArrow>,
}

impl gpui::Element for PlacedMenuPanel {
    type RequestLayoutState = ();
    type PrepaintState = Option<gpui::AnyElement>;

    fn id(&self) -> Option<gpui::ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&gpui::GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        window: &mut gpui::Window,
        cx: &mut gpui::App,
    ) -> (gpui::LayoutId, ()) {
        (
            window.request_layout(
                gpui::Style {
                    position: gpui::Position::Absolute,
                    ..Default::default()
                },
                [],
                cx,
            ),
            (),
        )
    }

    fn prepaint(
        &mut self,
        _: Option<&gpui::GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        _: gpui::Bounds<gpui::Pixels>,
        _: &mut (),
        window: &mut gpui::Window,
        cx: &mut gpui::App,
    ) -> Self::PrepaintState {
        let current = self.position.placement.borrow_mut().sample(
            self.anchor.as_ref(),
            Some(&self.on_anchor_hidden),
            window,
            cx,
        );
        let available = gpui::size(
            gpui::AvailableSpace::MaxContent,
            gpui::AvailableSpace::MaxContent,
        );
        let measured = self.element.layout_as_root(available, window, cx);
        let viewport = gpui::Bounds::new(gpui::Point::default(), window.viewport_size());
        // Align the first submenu item with the opener. Percentage padding
        // needs the panel width, which GPUI only knows after layout.
        if let Some((padding, border)) = self.submenu_inset {
            let rem = window.rem_size();
            self.options.align_offset =
                -(padding.to_pixels(measured.width.into(), rem) + border.to_pixels(rem));
        }
        let placement =
            self.position
                .placement
                .borrow_mut()
                .update(current, measured, viewport, &self.options);
        // Dialog panels live outside the scrolling body. Keep their rows
        // reachable when that body scrolls the trigger out of the window.
        let origin = if self.in_dialog {
            let limit = gpui::point(
                (viewport.size.width - measured.width).max(gpui::px(0.)),
                (viewport.size.height - measured.height).max(gpui::px(0.)),
            );
            placement.origin.clamp(&viewport.origin, &limit)
        } else {
            placement.origin
        };
        self.element.prepaint_at(origin, window, cx);
        let mut element = self.arrow.take()?(placement.side);
        let size = element.layout_as_root(available, window, cx);
        let popup = gpui::Bounds::new(origin, measured);
        let arrow = self
            .position
            .arrow
            .get()
            .filter(|_| current.is_none())
            .unwrap_or_else(|| {
                let arrow = crate::platform::compute_arrow(
                    current.unwrap_or_default(),
                    popup,
                    size,
                    placement.side,
                    self.options.arrow_padding,
                );
                self.position.arrow.set(Some(arrow));
                arrow
            });
        element.prepaint_at(arrow.origin(popup, size, placement.side), window, cx);
        Some(element)
    }

    fn paint(
        &mut self,
        _: Option<&gpui::GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        _: gpui::Bounds<gpui::Pixels>,
        _: &mut (),
        arrow: &mut Self::PrepaintState,
        window: &mut gpui::Window,
        cx: &mut gpui::App,
    ) {
        self.element.paint(window, cx);
        if let Some(arrow) = arrow {
            arrow.paint(window, cx);
        }
    }
}

/// Properties of a command trigger.
#[derive(Clone, Debug, Default)]
pub struct MenuTriggerProps {
    /// Prevents the trigger from opening the menu.
    pub disabled: bool,
    /// Leaves a disabled trigger in the tab order.
    #[doc(alias = "focusableWhenDisabled")]
    pub focusable_when_disabled: bool,
    /// Data given to the menu when it opens.
    pub payload: Option<crate::lists::Value>,
    /// The chord that toggles the menu through the window's shortcut registry.
    /// Bind the window root with [`crate::shortcuts::bind_shortcuts`].
    /// A shortcut pressed in a page field returns focus to that field on
    /// Escape. [`MenuContentProps::final_focus`] can override the destination.
    pub shortcut: Option<SharedString>,
}

/// The app element that opens a menu.
#[derive(Clone)]
pub struct MenuTrigger {
    pub(crate) props: MenuTriggerProps,
    pub(crate) render: Rc<dyn Fn(MenuTriggerState) -> Div>,
}

impl MenuTrigger {
    /// Creates the trigger element renderer.
    pub fn new(
        props: MenuTriggerProps,
        render: impl Fn(MenuTriggerState) -> Div + 'static,
    ) -> Self {
        Self {
            props,
            render: Rc::new(render),
        }
    }
}

impl std::fmt::Debug for MenuTrigger {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MenuTrigger")
            .field("props", &self.props)
            .finish_non_exhaustive()
    }
}

/// Options for the menu's context area.
#[derive(Clone, Debug, Default)]
pub struct MenuContextTriggerProps {
    /// Prevents a context gesture from opening the menu.
    pub disabled: bool,
    /// Data supplied when the area opens the menu.
    pub payload: Option<crate::lists::Value>,
}

/// Render state of the context area.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MenuContextTriggerState {
    /// Whether the context area is unavailable.
    pub disabled: bool,
    /// Whether the area opened the menu.
    pub open: bool,
}

/// An app element that opens a menu from a context gesture.
///
/// The open and payload callbacks report the GPUI input that opened the menu.
/// A right mouse press reports `Mouse`, a context key reports `Keyboard`, and
/// a long press reports `Touch`. GPUI delivers the right button down without
/// the separate DOM `contextmenu` event or the pointer dimensions and pressure
/// that core uses to distinguish virtual input.
#[derive(Clone)]
pub struct MenuContextTrigger {
    pub(crate) props: MenuContextTriggerProps,
    pub(crate) render: Rc<dyn Fn(MenuContextTriggerState) -> Div>,
}

impl MenuContextTrigger {
    /// Creates the context area renderer.
    pub fn new(
        props: MenuContextTriggerProps,
        render: impl Fn(MenuContextTriggerState) -> Div + 'static,
    ) -> Self {
        Self {
            props,
            render: Rc::new(render),
        }
    }
}

impl std::fmt::Debug for MenuContextTrigger {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MenuContextTrigger")
            .field("props", &self.props)
            .finish_non_exhaustive()
    }
}

/// Why a menu received a new content payload.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MenuPayloadChangeReason {
    /// A controller or application provided the payload.
    #[doc(alias = "imperative")]
    Imperative,
    /// A shortcut opened the menu.
    #[doc(alias = "shortcut")]
    Shortcut,
    /// Hover opened a trigger.
    #[doc(alias = "trigger-hover")]
    TriggerHover,
    /// The trigger was pressed.
    #[doc(alias = "trigger-press")]
    TriggerPress,
}

impl From<MenuPayloadChangeReason> for crate::kernel::ChangeReason {
    fn from(reason: MenuPayloadChangeReason) -> Self {
        match reason {
            MenuPayloadChangeReason::Imperative => Self::Imperative,
            MenuPayloadChangeReason::Shortcut => Self::Shortcut,
            MenuPayloadChangeReason::TriggerHover => Self::TriggerHover,
            MenuPayloadChangeReason::TriggerPress => Self::TriggerPress,
        }
    }
}

impl From<crate::kernel::ChangeReason> for MenuPayloadChangeReason {
    fn from(reason: crate::kernel::ChangeReason) -> Self {
        match reason {
            crate::kernel::ChangeReason::Shortcut => Self::Shortcut,
            crate::kernel::ChangeReason::TriggerHover => Self::TriggerHover,
            crate::kernel::ChangeReason::TriggerPress => Self::TriggerPress,
            _ => Self::Imperative,
        }
    }
}

/// Receives a cancelable payload proposal.
pub type OnMenuPayloadChange = dyn Fn(
    Option<&crate::lists::Value>,
    &mut crate::kernel::ChangeDetails<MenuPayloadChangeReason, crate::kernel::InputEvent>,
);

/// State supplied to the optional menu arrow.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MenuArrowState {
    /// Whether the popup is open.
    pub open: bool,
    /// Edge selected after collision resolution.
    pub side: crate::platform::PhysicalSide,
}

/// Places an app-rendered decoration on each popover panel. The arrow
/// is hidden from assistive technology and skipped by menu navigation.
/// Use non-focusable artwork. Sheets omit the arrow.
#[derive(Clone)]
pub struct MenuArrow(Rc<dyn Fn(MenuArrowState) -> gpui::AnyElement>);

impl MenuArrow {
    pub(crate) fn render(
        &self,
        open: bool,
        side: crate::platform::PhysicalSide,
    ) -> gpui::AnyElement {
        (self.0)(MenuArrowState { open, side })
    }

    /// Creates an arrow renderer. Its side is resolved during layout.
    /// Before the first placement, kept content uses the requested side.
    pub fn new(render: impl Fn(MenuArrowState) -> gpui::AnyElement + 'static) -> Self {
        Self(Rc::new(render))
    }
}

impl std::fmt::Debug for MenuArrow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MenuArrow").finish_non_exhaustive()
    }
}

/// Options for an application icon in a menu item.
#[derive(Clone, Debug, Default)]
pub struct MenuItemIconProps {
    /// Restricts the icon to a specific item value.
    pub item: Option<SharedString>,
    /// Whether to mirror the icon in a right-to-left layout.
    pub mirror: bool,
}

/// Render state of a menu item icon.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MenuItemIconState {
    /// Whether the renderer should flip this artwork in right-to-left text.
    pub mirror: bool,
}

/// Binds a decorative item icon to the current rendered row.
#[derive(Debug)]
pub struct MenuItemIcon;

impl MenuItemIcon {
    /// Renders the icon when it matches the current row.
    pub fn bind(
        state: &MenuItemState,
        props: MenuItemIconProps,
        render: impl FnOnce(MenuItemIconState) -> gpui::AnyElement,
    ) -> Option<gpui::AnyElement> {
        use gpui::prelude::*;
        props
            .item
            .as_ref()
            .is_none_or(|item| item == &state.item.value)
            .then(|| {
                let artwork = render(MenuItemIconState {
                    mirror: props.mirror,
                });
                crate::lists::icons::graphic("menu-item-icon", gpui::div().child(artwork))
                    .into_any_element()
            })
    }
}

/// Options for a checkmark indicator.
#[derive(Clone, Copy, Debug, Default)]
pub struct MenuItemIndicatorProps {
    /// Whether to keep the unchecked indicator hidden and mounted.
    #[doc(alias = "keepMounted")]
    pub keep_mounted: bool,
}

/// Render state of a checkbox or radio indicator.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MenuItemIndicatorState {
    /// Whether the owning item is checked.
    pub checked: bool,
    /// Whether the owning item is disabled.
    pub disabled: bool,
}

/// The indicator rendered inside a checkable menu item.
#[derive(Debug)]
pub struct MenuItemIndicator;

impl MenuItemIndicator {
    /// Mounts the indicator according to the owning item's checked state.
    pub fn bind(
        state: &MenuItemState,
        props: MenuItemIndicatorProps,
        render: impl FnOnce(MenuItemIndicatorState) -> Div,
    ) -> Option<gpui::AnyElement> {
        use gpui::prelude::*;
        let checked = state.checked?;
        (checked || props.keep_mounted).then(|| {
            render(MenuItemIndicatorState {
                checked,
                disabled: state.disabled,
            })
            .when(!checked, |element| element.hidden())
            .into_any_element()
        })
    }
}

/// Overrides the shortcut text inherited from the item.
#[derive(Clone, Debug, Default)]
pub struct MenuShortcutProps {
    /// Keyboard chord displayed as a hint.
    pub shortcut: Option<SharedString>,
}

/// Text to render in the shortcut hint.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MenuShortcutState {
    /// Shortcut formatted for the current platform.
    pub text: String,
}

/// Renders the item's shortcut hint without adding another binding.
#[derive(Debug)]
pub struct MenuShortcut;

impl MenuShortcut {
    /// An explicit value takes precedence over the item's shortcut.
    pub fn bind(
        item: &MenuItem,
        props: MenuShortcutProps,
        cx: &gpui::App,
        render: impl FnOnce(MenuShortcutState) -> gpui::AnyElement,
    ) -> Option<gpui::AnyElement> {
        let keys = props.shortcut.as_ref().or(item.shortcut.as_ref())?;
        let platform = if crate::platform::is_apple(cx) {
            crate::platform::ShortcutPlatform::Apple
        } else {
            crate::platform::ShortcutPlatform::Other
        };
        Some(render(MenuShortcutState {
            text: crate::platform::format_shortcut(keys, platform),
        }))
    }
}

impl MenuController {
    /// Entity identity of the mounted menu.
    #[must_use]
    pub fn id(&self) -> Option<gpui::EntityId> {
        self.entity().map(|menu| menu.entity_id())
    }

    /// Whether this popup is open or retained for its closing animation.
    /// Hidden content kept between openings does not count as mounted.
    #[must_use]
    #[doc(alias = "isMounted")]
    pub fn is_mounted(&self) -> bool {
        self.state()
            .is_some_and(|state| state.scoped_mounted(&self.1))
    }

    /// Focuses the native menu trigger.
    #[doc(alias = "focusTrigger")]
    pub fn focus_trigger(&self, window: &mut gpui::Window, cx: &mut gpui::App) {
        self.focus(window, cx);
    }

    /// Whether the key or native item path is pending.
    #[must_use]
    #[doc(alias = "isPending")]
    pub fn is_pending<'a>(&self, key: impl Into<MenuWaitKey<'a>>, cx: &gpui::App) -> bool {
        self.entity()
            .is_some_and(|menu| menu.read(cx).wait_pending(&self.1, key.into()))
    }

    /// Clears the latest failure if it belongs to the key or native item path.
    #[doc(alias = "clearError")]
    pub fn clear_error<'a>(&self, key: impl Into<MenuWaitKey<'a>>, cx: &mut gpui::App) {
        if let Some(menu) = self.entity() {
            menu.update(cx, |menu, cx| {
                menu.clear_wait_error(&self.1, key.into(), cx)
            });
        }
    }

    /// Whether a window point falls in this panel or a descendant, including
    /// arrows and closing panels. Hidden content and clipped sheet rows have
    /// no hit area. A closing panel no longer accepts input.
    #[must_use]
    #[doc(alias = "treeContains")]
    pub fn tree_contains(&self, point: gpui::Point<gpui::Pixels>, cx: &gpui::App) -> bool {
        let menu = self.entity();
        menu.is_some_and(|menu| menu.read(cx).contains_panel(&self.1, point))
    }

    /// The controller's anchor or the current trigger bounds. The content
    /// renderer can use a separate placement anchor.
    #[must_use]
    pub fn anchor(&self) -> Option<gpui::Bounds<gpui::Pixels>> {
        let state = self.state()?;
        state.scoped_anchor(&self.1)
    }

    /// Presentation resolved for this open session.
    #[must_use]
    pub fn presentation(&self, cx: &gpui::App) -> Option<crate::popups::Presentation> {
        let menu = self.entity()?;
        Some(menu.read(cx).presentation())
    }

    /// The bound menu's resolved modality. A submenu reports the default for
    /// its presentation. Use `root().modal_setting(cx)` for the setting that
    /// governs outside interaction across the tree.
    #[must_use]
    #[doc(alias = "modalSetting")]
    pub fn modal_setting(&self, cx: &gpui::App) -> Option<crate::menubar::MenubarModal> {
        let entity = self.entity()?;
        let menu = entity.read(cx);
        Some(if self.1.is_empty() {
            menu.effective_modal()
        } else {
            menu.default_modal()
        })
    }

    /// Reads the current state of a checkbox by path.
    #[must_use]
    #[doc(alias = "checkboxValue")]
    pub fn checkbox_value(&self, path: &[&str], cx: &gpui::App) -> Option<bool> {
        let menu = self.entity()?;
        menu.read(cx).checkbox_value(path)
    }

    /// Replaces a checkbox state and notifies the mounted menu.
    #[doc(alias = "setCheckbox")]
    pub fn set_checkbox(&self, path: &[&str], checked: bool, cx: &mut gpui::App) -> bool {
        let menu = self.target();
        menu.is_some_and(|menu| {
            menu.update(cx, |menu, cx| menu.set_checkbox(path, checked, cx))
                .unwrap_or(false)
        })
    }

    /// Returns the selected value from the group containing the named item.
    #[must_use]
    #[doc(alias = "radioValue")]
    pub fn radio_value(&self, path: &[&str], cx: &gpui::App) -> Option<SharedString> {
        let menu = self.entity()?;
        menu.read(cx).radio_value(path)
    }

    /// Selects an item in its radio group or clears the group.
    #[doc(alias = "setRadio")]
    pub fn set_radio(&self, path: &[&str], selected: bool, cx: &mut gpui::App) -> bool {
        let menu = self.target();
        menu.is_some_and(|menu| {
            menu.update(cx, |menu, cx| menu.set_radio(path, selected, cx))
                .unwrap_or(false)
        })
    }

    /// Opens the menu and returns the same close result as [`Self::open`].
    /// An event without a reason implies a trigger press here.
    /// `open_reason` overrides the open proposal while leaving the payload reason intact.
    pub fn show(
        &self,
        options: MenuOpenOptions,
        open_reason: Option<MenuOpenChangeReason>,
        window: &mut gpui::Window,
        cx: &mut gpui::App,
    ) -> impl Future<Output = PopupResult<SharedString, PopupResultReason<MenuOpenChangeReason>>>
    + crate::kernel::ActionResult
    + use<> {
        let (send, receive) = futures_channel::oneshot::channel();
        if let Some(menu) = self.target() {
            _ = menu.update(cx, |menu, cx| {
                menu.open_for_result(&self.1, options, open_reason, send, window, cx)
            });
        }
        MenuClosed(receive)
    }

    /// Returns whether the close request was accepted. A controlled menu
    /// stays open until its owner applies the change.
    pub fn hide(&self, cx: &mut gpui::App) -> bool {
        self.close(Default::default(), cx)
    }
}

/// Options and slots implemented by the native menu.
#[derive(Debug)]
pub struct MenuPrimitive;

impl MenuPrimitive {
    /// Root configuration schema.
    #[must_use]
    pub fn options() -> crate::kernel::PropSchema {
        use crate::kernel::PropKind;
        crate::kernel::PropSchema::default()
            .with("debug", PropKind::Boolean)
            .with("open", PropKind::Boolean)
            .with("defaultOpen", PropKind::Boolean)
            .with("onOpenChange", PropKind::Callback)
            .with("onOpenChangeComplete", PropKind::Callback)
            .with("onPayloadChange", PropKind::Callback)
            .with("onAction", PropKind::Callback)
            .with("onCheckedChange", PropKind::Callback)
            .with("onValueChange", PropKind::Callback)
            .with("items", PropKind::Value)
            .with("pendingAnnouncement", PropKind::String)
            .with("itemShortcuts", PropKind::Boolean)
            .with("loop", PropKind::Boolean)
            .with("delay", PropKind::Number)
            .with("presentation", PropKind::Value)
            .with("controller", PropKind::Value)
            .with("modal", PropKind::Value)
            .with("dismissible", PropKind::Boolean)
            .with("onDismissAttempt", PropKind::Callback)
    }

    /// Names of the menu's native slots.
    #[must_use]
    pub const fn slots() -> [&'static str; 16] {
        [
            "trigger",
            "context-trigger",
            "content",
            "arrow",
            "item",
            "group",
            "group-label",
            "separator",
            "checkbox-item",
            "radio-group",
            "radio-item",
            "item-icon",
            "item-indicator",
            "shortcut",
            "viewport",
            "sub-trigger",
        ]
    }
}

/// Chooses the group named by a menu label.
#[derive(Clone, Debug, Default)]
pub struct MenuGroupLabelProps {
    /// The group's label, overriding the inherited text.
    pub group: Option<SharedString>,
}

/// Renders the label for a data-defined group.
#[derive(Debug)]
pub struct MenuGroupLabel;

impl MenuGroupLabel {
    /// Uses the explicit group label before its inherited value.
    pub fn bind(
        inherited: SharedString,
        props: MenuGroupLabelProps,
        render: impl FnOnce(SharedString) -> Div,
    ) -> Div {
        render(props.group.unwrap_or(inherited))
    }
}

/// Options for the item that triggers a nested menu.
#[derive(Clone, Copy, Debug, Default)]
pub struct MenuSubTriggerProps {
    /// Prevents entering the nested menu.
    pub disabled: bool,
}

/// The root sheet's viewport. Popovers omit this part. A sheet reuses it
/// as the user enters or leaves submenus.
#[derive(Clone)]
pub struct MenuViewport(pub(crate) Rc<dyn Fn(MenuContentState) -> Div>);

impl MenuViewport {
    /// Creates a renderer that receives the root menu's state. Use
    /// [`MenuParts::content`] for the active panel's depth and payload.
    pub fn new(render: impl Fn(MenuContentState) -> Div + 'static) -> Self {
        Self(Rc::new(render))
    }
}

impl std::fmt::Debug for MenuViewport {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MenuViewport").finish_non_exhaustive()
    }
}

/// Slots installed by one native menu feature.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MenuFeature {
    /// Names of the slots in this feature.
    pub slots: &'static [&'static str],
}

/// The menu's measured placement arrow.
#[doc(alias = "menuArrow")]
pub const MENU_ARROW: MenuFeature = MenuFeature { slots: &["arrow"] };
/// Checkboxes, radio groups, choices and their indicators.
#[doc(alias = "menuCheckable")]
pub const MENU_CHECKABLE: MenuFeature = MenuFeature {
    slots: &[
        "checkbox-item",
        "radio-group",
        "radio-item",
        "item-indicator",
    ],
};
/// Context gestures on the app's context area.
#[doc(alias = "menuContextTrigger")]
pub const MENU_CONTEXT_TRIGGER: MenuFeature = MenuFeature {
    slots: &["context-trigger"],
};
/// Native rendering for a menu item's icon.
#[doc(alias = "menuItemIcons")]
pub const MENU_ITEM_ICONS: MenuFeature = MenuFeature {
    slots: &["item-icon"],
};

/// Native focus and measured bounds of a menu part.
#[derive(Clone, Debug)]
pub struct MenuNativePart {
    /// Native focus owner for this part.
    pub focus: gpui::FocusHandle,
    /// Last measured rectangle for this part.
    pub bounds: gpui::Bounds<gpui::Pixels>,
}

impl MenuController {
    fn state(&self) -> Option<Rc<crate::menus::MenuState>> {
        let state = self.0.borrow().upgrade()?;
        state.scope_attached(&self.1).then_some(state)
    }

    pub(crate) fn binding(&self) -> std::rc::Weak<crate::menus::MenuState> {
        self.state()
            .as_ref()
            .map_or_else(std::rc::Weak::new, Rc::downgrade)
    }

    pub(crate) fn target(&self) -> Option<gpui::WeakEntity<Menu>> {
        Some(self.state()?.entity.clone())
    }

    fn entity(&self) -> Option<gpui::Entity<Menu>> {
        self.target()?.upgrade()
    }

    /// Looks up a submenu by its full data path, even before the parent opens.
    /// The handle follows the submenu while its parent's content is mounted,
    /// including during exit and while retained. Between mounts calls do nothing,
    /// reads return false or None, and open results resolve with `Unmount`.
    #[must_use]
    pub fn submenu(&self, path: &[&str], cx: &gpui::App) -> Option<Self> {
        if !self.root().entity()?.read(cx).is_submenu(path) {
            return None;
        }
        Some(Self(
            self.0.clone(),
            path.iter()
                .map(|id| SharedString::from((*id).to_owned()))
                .collect(),
        ))
    }

    /// Returns a controller scoped to the root of the menu tree.
    #[must_use]
    pub fn root(&self) -> Self {
        Self(self.0.clone(), Vec::new())
    }

    /// Returns the containing menu of this submenu.
    #[must_use]
    #[doc(alias = "parentMenu")]
    pub fn parent_menu(&self) -> Option<Self> {
        let path = self.1.get(..self.1.len().checked_sub(1)?)?.to_vec();
        Some(Self(
            self.0.clone(),
            if path.len() < 2 { Vec::new() } else { path },
        ))
    }

    /// Focuses the item that opened this submenu.
    #[doc(alias = "focusTriggerItem")]
    pub fn focus_trigger_item(&self, window: &mut gpui::Window, cx: &mut gpui::App) {
        if let Some(menu) = self.entity() {
            menu.update(cx, |menu, cx| menu.focus_trigger_item(&self.1, window, cx));
        }
    }

    /// Reads configuration shared by the root and all of its submenus.
    #[must_use]
    pub fn options(&self, cx: &gpui::App) -> Option<MenuOptions> {
        Some(self.entity()?.read(cx).options_snapshot())
    }

    /// Reads one item's data properties by its fully qualified path.
    #[must_use]
    #[doc(alias = "itemProps")]
    pub fn item_props(&self, path: &[&str], cx: &gpui::App) -> Option<MenuItem> {
        self.entity()?.read(cx).item_props(path).cloned()
    }

    /// Reads the native element bounds and focus handle for this trigger.
    #[must_use]
    #[doc(alias = "triggerElement")]
    pub fn trigger_element(&self, cx: &gpui::App) -> Option<MenuNativePart> {
        self.entity()?.read(cx).native_trigger(&self.1, cx)
    }

    /// Reads this panel's measured bounds and shared focus handle, including
    /// during exit. An open popup can be awaiting layout or hidden by a parent.
    #[must_use]
    #[doc(alias = "popupElement")]
    pub fn popup_element(&self, cx: &gpui::App) -> Option<MenuNativePart> {
        self.entity()?.read(cx).native_panel(&self.1)
    }

    /// The containing menubar's primitive, when mounted in a bar.
    #[must_use]
    pub fn menubar(
        &self,
        cx: &gpui::App,
    ) -> Option<Rc<crate::kernel::PrimitiveInstance<crate::menubar::MenubarApi>>> {
        self.entity()?.read(cx).menubar_scope()
    }

    /// Forgets a stored radio choice that no longer appears in its group.
    #[doc(alias = "forgetOtherPlace")]
    pub fn forget_other_place(&self, group: &str, cx: &mut gpui::App) {
        if let Some(menu) = self.entity() {
            menu.update(cx, |menu, cx| menu.forget_other_place(group, cx));
        }
    }

    /// Calls this menu's action callback without changing the open state.
    /// Data submenus have no local callback. Use [`Self::root`] to call the
    /// callback configured on the root.
    #[doc(alias = "runAction")]
    pub fn run_action(
        &self,
        value: impl Into<SharedString>,
        event: Option<crate::kernel::InputEvent>,
        cx: &gpui::App,
    ) -> Option<gpui::Task<Result<(), SharedString>>> {
        if !self.1.is_empty() {
            return None;
        }
        self.entity()?.read(cx).run_action(&value.into(), event)
    }

    /// Runs a command and requests closing the menu tree.
    pub fn action(
        &self,
        value: Option<SharedString>,
        event: Option<crate::kernel::InputEvent>,
        cx: &mut gpui::App,
    ) {
        if let Some(menu) = self.entity() {
            menu.update(cx, |menu, cx| menu.run_and_close(value, event, cx));
        }
    }

    /// Marks a key in this menu pending. Each wait can complete independently
    /// and the first settlement clears the pending state for that key.
    /// Success runs `done` after pending observers if the menu did not close.
    ///
    /// A native item path can also be passed to wait on a specific row.
    /// Detached controllers ignore waits. An unknown or already pending
    /// native path does not start another action.
    pub fn wait<'a>(
        &self,
        key: impl Into<MenuWaitKey<'a>>,
        task: gpui::Task<Result<(), SharedString>>,
        done: impl FnOnce(&mut gpui::App) + 'static,
        cx: &mut gpui::App,
    ) {
        if let Some(menu) = self.entity() {
            menu.update(cx, |menu, cx| {
                menu.wait_for_item(&self.1, key.into(), task, done, cx)
            });
        }
    }
}
