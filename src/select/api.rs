//! Typed writes and adapter metadata for the Select primitive.
use super::*;
use crate::kernel::{InputEvent, PropKind, PropSchema};

/// Create a controller for a typed root. The root infers both type arguments.
#[must_use]
#[doc(alias = "createSelectController")]
pub fn create_select_controller<T: 'static, M: 'static>() -> SelectController<T, M> {
    SelectController::new()
}

/// Initiating input and optional cancellation for a single open request.
#[derive(Debug, Default)]
pub struct SelectOpenOptions {
    /// Override the default imperative reason.
    pub reason: Option<SelectOpenChangeReason>,
    /// Input responsible for this request.
    pub event: Option<InputEvent>,
    /// Sending requests an imperative close. Dropping the sender does nothing.
    pub signal: Option<futures_channel::oneshot::Receiver<()>>,
}

/// Overrides for an imperative write.
#[derive(Clone, Debug)]
pub struct SelectChangeOptions<R> {
    /// Override the default imperative reason.
    pub reason: Option<R>,
    /// Input responsible for the write.
    pub event: Option<InputEvent>,
}
impl<R> Default for SelectChangeOptions<R> {
    fn default() -> Self {
        Self {
            reason: None,
            event: None,
        }
    }
}
impl<R: Into<ChangeReason>> SelectChangeOptions<R> {
    fn interaction(self) -> Interaction {
        how(
            self.reason.map_or(ChangeReason::Imperative, Into::into),
            self.event,
        )
    }
}
/// The dismissals `dismissible` refuses that `onDismissAttempt` hears about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectDismissReason {
    /// back.
    #[doc(alias = "back")]
    Back,
    /// escape-key.
    #[doc(alias = "escape-key")]
    EscapeKey,
    /// outside-press.
    #[doc(alias = "outside-press")]
    OutsidePress,
    /// swipe.
    #[doc(alias = "swipe")]
    Swipe,
}
impl From<SelectDismissReason> for ChangeReason {
    fn from(reason: SelectDismissReason) -> Self {
        match reason {
            SelectDismissReason::Back => Self::Back,
            SelectDismissReason::EscapeKey => Self::EscapeKey,
            SelectDismissReason::OutsidePress => Self::OutsidePress,
            SelectDismissReason::Swipe => Self::Swipe,
        }
    }
}
/// Why a select opened or closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectOpenChangeReason {
    /// anchor-hidden.
    #[doc(alias = "anchor-hidden")]
    AnchorHidden,
    /// back.
    #[doc(alias = "back")]
    Back,
    /// close-press.
    #[doc(alias = "close-press")]
    ClosePress,
    /// escape-key.
    #[doc(alias = "escape-key")]
    EscapeKey,
    /// focus-out.
    #[doc(alias = "focus-out")]
    FocusOut,
    /// imperative.
    #[doc(alias = "imperative")]
    Imperative,
    /// item-press.
    #[doc(alias = "item-press")]
    ItemPress,
    /// outside-press.
    #[doc(alias = "outside-press")]
    OutsidePress,
    /// swipe.
    #[doc(alias = "swipe")]
    Swipe,
    /// trigger-press.
    #[doc(alias = "trigger-press")]
    TriggerPress,
    /// window-blur.
    #[doc(alias = "window-blur")]
    WindowBlur,
}
impl From<SelectOpenChangeReason> for ChangeReason {
    fn from(reason: SelectOpenChangeReason) -> Self {
        match reason {
            SelectOpenChangeReason::AnchorHidden => Self::AnchorHidden,
            SelectOpenChangeReason::Back => Self::Back,
            SelectOpenChangeReason::ClosePress => Self::ClosePress,
            SelectOpenChangeReason::EscapeKey => Self::EscapeKey,
            SelectOpenChangeReason::FocusOut => Self::FocusOut,
            SelectOpenChangeReason::Imperative => Self::Imperative,
            SelectOpenChangeReason::ItemPress => Self::ItemPress,
            SelectOpenChangeReason::OutsidePress => Self::OutsidePress,
            SelectOpenChangeReason::Swipe => Self::Swipe,
            SelectOpenChangeReason::TriggerPress => Self::TriggerPress,
            SelectOpenChangeReason::WindowBlur => Self::WindowBlur,
        }
    }
}
/// Why the text in a select's search field wants to change. Closing the list empties it, with the reason it closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectQueryChangeReason {
    /// back.
    #[doc(alias = "back")]
    Back,
    /// close-press.
    #[doc(alias = "close-press")]
    ClosePress,
    /// escape-key.
    #[doc(alias = "escape-key")]
    EscapeKey,
    /// focus-out.
    #[doc(alias = "focus-out")]
    FocusOut,
    /// imperative.
    #[doc(alias = "imperative")]
    Imperative,
    /// input-change.
    #[doc(alias = "input-change")]
    InputChange,
    /// item-press.
    #[doc(alias = "item-press")]
    ItemPress,
    /// outside-press.
    #[doc(alias = "outside-press")]
    OutsidePress,
    /// swipe.
    #[doc(alias = "swipe")]
    Swipe,
    /// trigger-press.
    #[doc(alias = "trigger-press")]
    TriggerPress,
    /// window-blur.
    #[doc(alias = "window-blur")]
    WindowBlur,
}
impl From<SelectQueryChangeReason> for ChangeReason {
    fn from(reason: SelectQueryChangeReason) -> Self {
        match reason {
            SelectQueryChangeReason::Back => Self::Back,
            SelectQueryChangeReason::ClosePress => Self::ClosePress,
            SelectQueryChangeReason::EscapeKey => Self::EscapeKey,
            SelectQueryChangeReason::FocusOut => Self::FocusOut,
            SelectQueryChangeReason::Imperative => Self::Imperative,
            SelectQueryChangeReason::InputChange => Self::InputChange,
            SelectQueryChangeReason::ItemPress => Self::ItemPress,
            SelectQueryChangeReason::OutsidePress => Self::OutsidePress,
            SelectQueryChangeReason::Swipe => Self::Swipe,
            SelectQueryChangeReason::TriggerPress => Self::TriggerPress,
            SelectQueryChangeReason::WindowBlur => Self::WindowBlur,
        }
    }
}
/// Why a select's value wants to change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectValueChangeReason {
    /// clear-press.
    #[doc(alias = "clear-press")]
    ClearPress,
    /// imperative.
    #[doc(alias = "imperative")]
    Imperative,
    /// item-press.
    #[doc(alias = "item-press")]
    ItemPress,
    /// list-navigation.
    #[doc(alias = "list-navigation")]
    ListNavigation,
    /// reset.
    #[doc(alias = "reset")]
    Reset,
    /// restore.
    #[doc(alias = "restore")]
    Restore,
}
impl From<SelectValueChangeReason> for ChangeReason {
    fn from(reason: SelectValueChangeReason) -> Self {
        match reason {
            SelectValueChangeReason::ClearPress => Self::ClearPress,
            SelectValueChangeReason::Imperative => Self::Imperative,
            SelectValueChangeReason::ItemPress => Self::ItemPress,
            SelectValueChangeReason::ListNavigation => Self::ListNavigation,
            SelectValueChangeReason::Reset => Self::Reset,
            SelectValueChangeReason::Restore => Self::Restore,
        }
    }
}

impl SelectApi {
    /// The mounted primitive identity.
    #[must_use]
    pub fn id(&self) -> &SharedString {
        self.context.id()
    }
    /// Selected payloads in selection order.
    #[must_use]
    #[doc(alias = "getValue")]
    pub fn get_value(&self) -> Vec<Value> {
        self.value()
    }
    /// Search text, including an externally controlled query.
    #[must_use]
    #[doc(alias = "getQuery")]
    pub fn get_query(&self) -> SharedString {
        self.query()
    }
    /// Set the search text and highlight the first result.
    #[doc(alias = "setQuery")]
    pub fn set_query(
        &self,
        query: impl Into<SharedString>,
        options: SelectChangeOptions<SelectQueryChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.request_query(query.into(), options.interaction(), window, cx)
    }
    /// Propose a selection. Only Reset can write while locked. A listener may still cancel.
    #[doc(alias = "setValue")]
    pub fn set_value(
        &self,
        value: Vec<Value>,
        options: SelectChangeOptions<SelectValueChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        if !self.options().multiple && value.len() > 1 {
            return false;
        }
        self.request_value(value, options.interaction(), window, cx)
    }
    /// Propose the empty selection.
    pub fn clear(
        &self,
        options: SelectChangeOptions<SelectValueChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.set_value(Vec::new(), options, window, cx)
    }
    /// Open or close the list.
    #[doc(alias = "setOpen")]
    pub fn set_open(
        &self,
        open: bool,
        options: SelectChangeOptions<SelectOpenChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        if open {
            self.show(
                InitialHighlight::Selected,
                options.interaction(),
                window,
                cx,
            )
        } else {
            self.hide(options.interaction(), true, window, cx)
        }
    }
    /// Open now and resolve when the list closes or unmounts.
    pub fn open(
        &self,
        options: SelectOpenOptions,
        window: &mut Window,
        cx: &mut App,
    ) -> impl Future<Output = (ChangeReason, ChangeSource)> + ActionResult + use<> {
        self.open_result(options, window, cx)
    }

    pub(super) fn open_result(
        &self,
        options: SelectOpenOptions,
        window: &mut Window,
        cx: &mut App,
    ) -> SelectClosed {
        let SelectOpenOptions {
            reason,
            event,
            mut signal,
        } = options;
        if signal
            .as_mut()
            .is_some_and(|rx| matches!(rx.try_recv(), Ok(Some(()))))
        {
            let (send, receive) = futures_channel::oneshot::channel();
            let _ = send.send(how(ChangeReason::Imperative, None));
            return SelectClosed(Some(receive));
        }
        let request = SelectChangeOptions { reason, event }.interaction();
        self.show(InitialHighlight::Selected, request.clone(), window, cx);
        if self.is_open()
            && let Some(signal) = signal
        {
            self.abort_on(signal, window, cx);
        }
        SelectClosed(Some(self.wait(request)))
    }
    /// Close and return focus to the trigger.
    pub fn close(
        &self,
        options: SelectChangeOptions<SelectOpenChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.set_open(false, options, window, cx)
    }
    /// Switch the current open state.
    pub fn toggle(
        &self,
        options: SelectChangeOptions<SelectOpenChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.set_open(!self.is_open(), options, window, cx)
    }
}

/// Select adapter metadata.
#[derive(Debug)]
pub struct SelectPrimitive;
impl SelectPrimitive {
    /// Option schema used by kernel reflection.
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
            .with("multiple", PropKind::Boolean)
            .with("items", PropKind::Value)
            .with("emptyItems", PropKind::Value)
            .with("query", PropKind::String)
            .with("defaultQuery", PropKind::String)
            .with("onQueryChange", PropKind::Callback)
            .with("filter", PropKind::String)
            .with("status", PropKind::String)
            .with("onLoadMore", PropKind::Callback)
            .with("announcement", PropKind::Value)
            .with("placeholder", PropKind::String)
            .with("itemToValue", PropKind::Value)
            .with("itemToLabel", PropKind::Value)
            .with("isItemEqualToValue", PropKind::Value)
            .with("onHighlight", PropKind::Callback)
            .with("loop", PropKind::Boolean)
            .with("virtualFocus", PropKind::Boolean)
            .with("modal", PropKind::String)
            .with("presentation", PropKind::String)
            .with("disabled", PropKind::Boolean)
            .with("readOnly", PropKind::Boolean)
            .with("required", PropKind::Boolean)
            .with("name", PropKind::String)
            .with("form", PropKind::String)
            .with("autoComplete", PropKind::String)
            .with("controller", PropKind::Value)
            .with("dismissible", PropKind::Boolean)
            .with("onDismissAttempt", PropKind::Callback)
    }
    /// Registered slot definitions, including feature parts.
    #[must_use]
    pub fn slots() -> crate::kernel::SlotFactory<SelectApi> {
        declared_slots()
    }
}
/// Install the arrow feature on a slot factory.
#[doc(alias = "selectArrow")]
pub const SELECT_ARROW: fn(
    crate::kernel::SlotFactory<SelectApi>,
) -> crate::kernel::SlotFactory<SelectApi> = |slots| slots.slot(slots::arrow());
/// Install the clear feature on a slot factory.
#[doc(alias = "selectClear")]
pub const SELECT_CLEAR: fn(
    crate::kernel::SlotFactory<SelectApi>,
) -> crate::kernel::SlotFactory<SelectApi> = |slots| slots.slot(slots::clear());
/// Install the empty feature on a slot factory.
#[doc(alias = "selectEmpty")]
pub const SELECT_EMPTY: fn(
    crate::kernel::SlotFactory<SelectApi>,
) -> crate::kernel::SlotFactory<SelectApi> = |slots| slots.slot(slots::empty());
/// Install the item icons feature on a slot factory.
#[doc(alias = "selectItemIcons")]
pub const SELECT_ITEM_ICONS: fn(
    crate::kernel::SlotFactory<SelectApi>,
) -> crate::kernel::SlotFactory<SelectApi> =
    |slots| slots.slot(slots::item_icon()).slot(slots::value_icon());
/// Install the item indicator feature on a slot factory.
#[doc(alias = "selectItemIndicator")]
pub const SELECT_ITEM_INDICATOR: fn(
    crate::kernel::SlotFactory<SelectApi>,
) -> crate::kernel::SlotFactory<SelectApi> = |slots| slots.slot(slots::item_indicator());
/// Install the item text feature on a slot factory.
#[doc(alias = "selectItemText")]
pub const SELECT_ITEM_TEXT: fn(
    crate::kernel::SlotFactory<SelectApi>,
) -> crate::kernel::SlotFactory<SelectApi> = |slots| slots.slot(slots::item_text());
/// Install the search feature on a slot factory.
#[doc(alias = "selectSearch")]
pub const SELECT_SEARCH: fn(
    crate::kernel::SlotFactory<SelectApi>,
) -> crate::kernel::SlotFactory<SelectApi> = |slots| slots.slot(slots::input());
/// Install the select all feature on a slot factory.
#[doc(alias = "selectSelectAll")]
pub const SELECT_SELECT_ALL: fn(
    crate::kernel::SlotFactory<SelectApi>,
) -> crate::kernel::SlotFactory<SelectApi> = |slots| slots.slot(slots::select_all());
/// Install the status feature on a slot factory.
#[doc(alias = "selectStatus")]
pub const SELECT_STATUS: fn(
    crate::kernel::SlotFactory<SelectApi>,
) -> crate::kernel::SlotFactory<SelectApi> = |slots| slots.slot(slots::status());
