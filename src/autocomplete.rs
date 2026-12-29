//! Upstream `packages/core/src/components/autocomplete/autocomplete.ts`.
//!
//! Mount `Autocomplete::new(options, cx)` in a GPUI entity. The editable
//! native Input owns the text, and suggestions share the popup and filtered
//! list behavior with Combobox.

mod agent;
mod parts;
use crate::{
    combobox::{
        Combobox, ComboboxController, ComboboxOptions, ComboboxParts, create_combobox_controller,
    },
    kernel::{ChangeDetails, ChangeOptions, ChangeReason, InputEvent},
    lists::{ListData, ListFilter, ListHighlightDetails, SearchFilter},
};
use gpui::{App, AppContext, Context, Entity, Render, SharedString, Window};
pub use parts::*;
use std::{fmt, rc::Rc};

/// Native write details for text and open state.
/// A text reset cannot open the popup.
///
/// ```compile_fail,E0308
/// use gpui_ui_sdk::autocomplete::*;
/// # fn change(window: &mut gpui::Window, cx: &mut gpui::App) {
/// create_autocomplete_controller().set_open(true, AutocompleteChangeOptions {
///     reason: Some(AutocompleteValueChangeReason::Reset),
///     event: None,
/// }, window, cx);
/// # }
/// ```
#[derive(Debug, Clone)]
pub struct AutocompleteChangeOptions<R> {
    /// Override the reason for this request.
    pub reason: Option<R>,
    /// Input associated with this request.
    pub event: Option<InputEvent>,
}
impl<R> Default for AutocompleteChangeOptions<R> {
    fn default() -> Self {
        Self {
            reason: None,
            event: None,
        }
    }
}
impl<R: Into<ChangeReason>> From<AutocompleteChangeOptions<R>> for ChangeOptions<ChangeReason> {
    fn from(options: AutocompleteChangeOptions<R>) -> Self {
        Self {
            reason: options.reason.map(Into::into),
            event: options.event,
        }
    }
}
/// Input event that submitted the current text.
#[derive(Debug, Clone, Default)]
pub struct AutocompleteSubmitDetails {
    /// A key or pointer event if this was a user action.
    pub event: Option<InputEvent>,
    prevented: Rc<std::cell::Cell<bool>>,
}

impl AutocompleteSubmitDetails {
    /// Skip the surrounding form's submission. GPUI input events are snapshots,
    /// so this carries the DOM event's cancellation back to the control.
    #[doc(alias = "preventDefault")]
    pub fn prevent_default(&self) {
        self.prevented.set(true);
    }
}
/// A chosen suggestion. The value distinguishes entries with the same label.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AutocompleteSuggestion {
    /// Public key of the suggestion.
    pub value: SharedString,
    /// Text inserted in the editor.
    pub label: SharedString,
}

/// Cancelable text change, including IME state and the chosen suggestion.
#[derive(Clone, Debug)]
pub struct AutocompleteValueChangeDetails {
    pub(crate) change: ChangeDetails<AutocompleteValueChangeReason, InputEvent>,
    /// Whether the native input still holds marked text.
    pub composing: bool,
    /// The chosen suggestion for an item press.
    pub item: Option<AutocompleteSuggestion>,
}

impl std::ops::Deref for AutocompleteValueChangeDetails {
    type Target = ChangeDetails<AutocompleteValueChangeReason, InputEvent>;
    fn deref(&self) -> &Self::Target {
        &self.change
    }
}
impl std::ops::DerefMut for AutocompleteValueChangeDetails {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.change
    }
}
type Submit = Rc<dyn Fn(&SharedString, AutocompleteSubmitDetails)>;
type Announcement = dyn Fn(&crate::lists::ListAnnouncement) -> Option<SharedString>;

pub(crate) type ValueChange = Rc<dyn Fn(&SharedString, &mut AutocompleteValueChangeDetails)>;
pub(crate) type OpenChange =
    Rc<dyn Fn(&bool, &mut ChangeDetails<AutocompleteOpenChangeReason, InputEvent>)>;
type HighlightChange = Rc<dyn Fn(Option<&str>, ListHighlightDetails)>;

/// Text, suggestions, popup options and callbacks.
#[derive(Clone)]
pub struct AutocompleteOptions {
    /// A controller for the mounted field.
    pub controller: Option<AutocompleteController>,
    /// The controlled text.
    pub value: Option<SharedString>,
    /// The text initially, while uncontrolled.
    #[doc(alias = "defaultValue")]
    pub default_value: Option<SharedString>,
    /// The owner's controlled open state.
    pub open: Option<bool>,
    /// Whether suggestions initially show.
    #[doc(alias = "defaultOpen")]
    pub default_open: bool,
    /// Suggestions to filter.
    pub items: ListData,
    /// Suggestions to show when the field is empty.
    #[doc(alias = "emptyItems")]
    pub empty_items: Option<ListData>,
    /// The matcher for suggestions.
    pub filter: SearchFilter,
    /// Whether typing previews the matching suffix.
    #[doc(alias = "inlineComplete")]
    pub inline_complete: bool,
    /// Whether focusing the editor opens suggestions.
    #[doc(alias = "openOnFocus")]
    pub open_on_focus: bool,
    /// Whether a form requires nonempty text.
    pub required: bool,
    /// The native form submission name.
    pub name: Option<SharedString>,
    /// ID of the native form this field belongs to.
    pub form: Option<SharedString>,
    /// Whether typing highlights the first enabled match.
    #[doc(alias = "autoHighlight")]
    pub auto_highlight: bool,
    /// Whether arrow movement wraps across the ends of the list.
    pub r#loop: bool,
    /// Disables input and selection.
    pub disabled: bool,
    /// Keeps focus while preventing edits.
    #[doc(alias = "readOnly")]
    pub read_only: bool,
    /// The field's accessible name.
    pub label: Option<SharedString>,
    /// What to show while the field is empty.
    pub placeholder: Option<SharedString>,
    /// Customizes what screen readers hear when the result count changes.
    pub announcement: Option<Rc<Announcement>>,
    /// Status of application-owned loading.
    pub status: crate::lists::AsyncOptionsStatus,
    /// Selects pointer or full modal behavior.
    pub modal: Option<crate::combobox::ComboboxModal>,
    /// Sheet, popover or adaptive presentation.
    pub presentation: Option<crate::combobox::ComboboxPresentation>,
    /// Whether dismissal by outside press or Escape is allowed.
    pub dismissible: Option<bool>,
    /// Called at the end of open or close presentation.
    #[doc(alias = "onOpenChangeComplete")]
    pub on_open_change_complete: Option<Rc<dyn Fn(bool)>>,
    /// Notifies the app when the last enabled result is reached.
    #[doc(alias = "onLoadMore")]
    pub on_load_more: Option<Rc<dyn Fn()>>,
    /// Called when a dismissal is refused.
    #[doc(alias = "onDismissAttempt")]
    pub on_dismiss_attempt: Option<Rc<dyn Fn(crate::kernel::DismissAttemptDetails)>>,
    /// Subject to native primitive diagnostics.
    pub debug: bool,
    /// Submit the selected label after a successful choice.
    #[doc(alias = "submitOnSelect")]
    pub submit_on_select: bool,
    /// Runs on free Enter or a submitted suggestion.
    #[doc(alias = "onSubmit")]
    pub on_submit: Option<Submit>,
    /// May veto a proposed change to the input text.
    #[doc(alias = "onValueChange")]
    pub on_value_change: Option<ValueChange>,
    /// May veto opening or closing the suggestions.
    #[doc(alias = "onOpenChange")]
    pub on_open_change: Option<OpenChange>,
    /// Observe movement through the visible suggestions.
    #[doc(alias = "onHighlight")]
    pub on_highlight: Option<HighlightChange>,
}

impl Default for AutocompleteOptions {
    fn default() -> Self {
        Self {
            controller: None,
            value: None,
            default_value: None,
            open: None,
            default_open: false,
            items: Rc::from([]),
            empty_items: None,
            filter: SearchFilter::List(ListFilter::Contains),
            auto_highlight: false,
            inline_complete: false,
            open_on_focus: false,
            required: false,
            name: None,
            form: None,
            r#loop: true,
            disabled: false,
            read_only: false,
            label: None,
            placeholder: None,
            announcement: Default::default(),
            status: Default::default(),
            modal: Default::default(),
            presentation: Default::default(),
            dismissible: Default::default(),
            on_open_change_complete: Default::default(),
            on_load_more: Default::default(),
            on_dismiss_attempt: Default::default(),
            debug: Default::default(),
            submit_on_select: Default::default(),
            on_submit: Default::default(),
            on_value_change: None,
            on_open_change: None,
            on_highlight: None,
        }
    }
}

impl fmt::Debug for AutocompleteOptions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AutocompleteOptions")
            .field("open", &self.open)
            .field("disabled", &self.disabled)
            .finish_non_exhaustive()
    }
}

impl AutocompleteOptions {
    /// Handles a proposed text change and may veto it.
    #[must_use]
    pub fn on_value_change(
        mut self,
        listener: impl Fn(&SharedString, &mut AutocompleteValueChangeDetails) + 'static,
    ) -> Self {
        self.on_value_change = Some(Rc::new(listener));
        self
    }

    /// Handles an opening or closing request and may veto it.
    #[must_use]
    pub fn on_open_change(
        mut self,
        listener: impl Fn(&bool, &mut ChangeDetails<AutocompleteOpenChangeReason, InputEvent>) + 'static,
    ) -> Self {
        self.on_open_change = Some(Rc::new(listener));
        self
    }

    /// Handles a suggestion highlight, including its index.
    #[must_use]
    pub fn on_highlight(
        mut self,
        listener: impl Fn(Option<&str>, ListHighlightDetails) + 'static,
    ) -> Self {
        self.on_highlight = Some(Rc::new(listener));
        self
    }
}

/// The unstyled Autocomplete root.
#[derive(Debug)]
pub struct Autocomplete {
    suggestions: Entity<Combobox>,
    label: SharedString,
    snapshot: agent::Snapshot,
    window: Option<gpui::AnyWindowHandle>,
    _changes: gpui::Subscription,
}

impl Autocomplete {
    /// Makes an autocomplete with shared popup navigation and native text editing.
    pub fn new(options: AutocompleteOptions, cx: &mut Context<Self>) -> Self {
        let combo = Self::suggestion_options(options);
        let label = combo.label.clone().unwrap_or_default();
        let suggestions = cx.new(|cx| Combobox::new(combo, cx));
        let snapshot = agent::Snapshot::read(suggestions.read(cx));
        let changes = cx.observe(&suggestions, |input, editor, cx| {
            let editor = editor.read(cx);
            let next = agent::Snapshot::read(editor);
            if editor.take_text_proposal() || next != input.snapshot {
                input.snapshot = next;
                cx.notify();
            }
        });
        Self {
            suggestions,
            label,
            snapshot,
            window: None,
            _changes: changes,
        }
    }

    fn suggestion_options(options: AutocompleteOptions) -> ComboboxOptions {
        let mut combo = ComboboxOptions::default();
        combo.controller = options.controller.map(|controller| controller.0);
        combo.submit = options.on_submit.map(|callback| {
            Rc::new(move |text: &SharedString, event| {
                let details = AutocompleteSubmitDetails {
                    event,
                    ..Default::default()
                };
                let prevented = details.prevented.clone();
                callback(text, details);
                !prevented.get()
            }) as Rc<crate::combobox::SubmitText>
        });
        combo.announcement = options.announcement;
        combo.status = options.status;
        combo.modal = options.modal;
        combo.presentation = options.presentation;
        combo.dismissible = options.dismissible;
        combo.on_open_change_complete = options.on_open_change_complete;
        combo.on_load_more = options.on_load_more;
        combo.on_dismiss_attempt = options.on_dismiss_attempt;
        combo.debug = options.debug;
        combo.submit_on_select = options.submit_on_select;

        combo.query = options.value;
        combo.default_query = options.default_value;
        combo.open = options.open;
        combo.default_open = options.default_open;
        combo.items = options.items;
        combo.empty_items = options.empty_items;
        combo.filter = match options.filter {
            SearchFilter::List(filter) => filter,
            SearchFilter::Fuzzy => ListFilter::Rank(Rc::new(|item, query| {
                crate::text::fuzzy_score(&item.label, query)
            })),
        };
        combo.text_value = true;
        combo.auto_highlight = options.auto_highlight.into();
        combo.inline_complete = options.inline_complete;
        combo.open_on_focus = options.open_on_focus;
        combo.required = options.required;
        combo.name = options.name;
        combo.form = options.form;
        combo.r#loop = options.r#loop;
        combo.disabled = options.disabled;
        combo.read_only = options.read_only;
        combo.label = options.label;
        combo.placeholder = options.placeholder;
        combo.on_text_change = options.on_value_change;
        combo.on_text_open_change = options.on_open_change;
        if let Some(listener) = options.on_highlight {
            combo = combo.on_highlight(move |value, details| {
                listener(
                    value
                        .and_then(|value| value.get::<SharedString>())
                        .map(AsRef::as_ref),
                    details,
                );
            });
        }
        combo
    }

    /// Replaces a mounted field's complete options while keeping its editor and API.
    /// Uncontrolled text stays in place until edited or reset.
    #[doc(alias = "setOptions")]
    pub fn set_options(
        &mut self,
        options: AutocompleteOptions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.label = options.label.clone().unwrap_or_default();
        let next = Self::suggestion_options(options);
        self.suggestions
            .update(cx, |combo, cx| combo.set_options(next, window, cx));
        self.snapshot = agent::Snapshot::read(self.suggestions.read(cx));
        cx.notify();
    }

    /// Supplies presentation for the editor and suggestion rows.
    pub fn set_parts(&mut self, parts: ComboboxParts, cx: &mut Context<Self>) {
        self.suggestions
            .update(cx, |combo, cx| combo.set_parts(parts, cx));
    }

    /// Returns the current text.
    #[must_use]
    pub fn get_value(&self, cx: &App) -> SharedString {
        self.suggestions.read(cx).input_value()
    }

    /// Returns the highlighted suggestion string.
    #[must_use]
    pub fn get_highlighted(&self, cx: &App) -> Option<SharedString> {
        self.suggestions
            .read(cx)
            .get_highlighted(cx)?
            .get::<SharedString>()
            .cloned()
    }

    /// Proposes a value, respecting the owner's callback.
    pub fn set_value(
        &mut self,
        value: impl Into<SharedString>,
        options: AutocompleteChangeOptions<AutocompleteValueChangeReason>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.suggestions.update(cx, |combo, cx| {
            combo.search(value, options.into(), window, cx)
        })
    }

    /// Enables or disables editing and excludes a disabled field from form submission.
    pub fn set_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        self.suggestions
            .update(cx, |combo, cx| combo.set_disabled(disabled, cx));
        self.snapshot = agent::Snapshot::read(self.suggestions.read(cx));
        cx.notify();
    }

    /// Clears the text.
    pub fn clear(
        &mut self,
        options: AutocompleteChangeOptions<AutocompleteValueChangeReason>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.set_value(SharedString::default(), options, window, cx)
    }

    /// Moves focus to the text editor.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        let input = self.suggestions.read(cx).input_controller();
        input.focus(window, cx);
    }

    /// Whether the suggestion popup is open.
    #[must_use]
    pub fn is_open(&self, cx: &App) -> bool {
        self.suggestions.read(cx).is_open()
    }

    /// Opens or closes the suggestion popup.
    pub fn set_open(
        &self,
        open: bool,
        options: AutocompleteChangeOptions<AutocompleteOpenChangeReason>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.suggestions.update(cx, |combo, cx| {
            combo.change_open(open, options.into(), window, cx)
        })
    }

    /// Applies the owner's controlled values without issuing a request.
    pub fn sync(
        &mut self,
        value: Option<SharedString>,
        open: Option<bool>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.suggestions
            .update(cx, |combo, cx| combo.sync(None, value, open, window, cx));
    }
}

/// Reads and writes the mounted autocomplete.
#[derive(Clone, Debug, Default)]
pub struct AutocompleteController(ComboboxController);

/// Creates a handle to pass into autocomplete options.
#[must_use]
#[doc(alias = "createAutocompleteController")]
pub fn create_autocomplete_controller() -> AutocompleteController {
    AutocompleteController(create_combobox_controller())
}

/// API of one mounted autocomplete, including its stable entity ID.
#[derive(Clone, Debug)]
pub struct AutocompleteApi(ComboboxController, gpui::EntityId);
impl Autocomplete {
    /// Get a handle that does not keep the field alive.
    #[must_use]
    pub fn api(&self) -> AutocompleteApi {
        AutocompleteApi(
            ComboboxController::for_root(&self.suggestions),
            self.suggestions.entity_id(),
        )
    }
}
impl AutocompleteApi {
    /// Identity of the shared popup and editor owner.
    #[must_use]
    pub fn id(&self) -> gpui::EntityId {
        self.1
    }
}
macro_rules! autocomplete_methods {
    ($name:ident) => {
        impl $name {
            /// Reads the text when mounted.
            #[must_use]
            #[doc(alias = "getValue")]
            pub fn get_value(&self, cx: &App) -> Option<SharedString> {
                self.0.get_query(cx)
            }

            /// Reads the highlighted suggestion.
            #[must_use]
            #[doc(alias = "getHighlighted")]
            pub fn get_highlighted(&self, cx: &App) -> Option<SharedString> {
                self.0.get_highlighted(cx)?.get::<SharedString>().cloned()
            }

            /// Reads the popup state.
            #[must_use]
            #[doc(alias = "isOpen")]
            pub fn is_open(&self, cx: &App) -> bool {
                self.0.is_open(cx)
            }

            /// Focuses the editor.
            pub fn focus(&self, window: &mut Window, cx: &mut App) {
                self.0.focus(window, cx);
            }

            /// Proposes a text change.
            #[doc(alias = "setValue")]
            pub fn set_value(
                &self,
                value: impl Into<SharedString>,
                options: AutocompleteChangeOptions<AutocompleteValueChangeReason>,
                window: &mut Window,
                cx: &mut App,
            ) -> bool {
                self.0.search(value, options.into(), window, cx)
            }

            /// Clears the text.
            pub fn clear(
                &self,
                options: AutocompleteChangeOptions<AutocompleteValueChangeReason>,
                window: &mut Window,
                cx: &mut App,
            ) -> bool {
                self.set_value(SharedString::default(), options, window, cx)
            }

            /// Requests a popup state change.
            #[doc(alias = "setOpen")]
            pub fn set_open(
                &self,
                open: bool,
                options: AutocompleteChangeOptions<AutocompleteOpenChangeReason>,
                window: &mut Window,
                cx: &mut App,
            ) -> bool {
                self.0.change_open(open, options.into(), window, cx)
            }

            /// Opens the popup and resolves on its next dismissal.
            pub fn open(
                &self,
                options: crate::lists::ListOpenOptions<AutocompleteOpenChangeReason>,
                window: &mut Window,
                cx: &mut App,
            ) -> impl std::future::Future<Output = crate::popups::PopupResult<()>> + use<> {
                self.0.open_popup(options.into_popup(), window, cx)
            }

            /// Dismisses suggestions.
            pub fn close(
                &self,
                options: AutocompleteChangeOptions<AutocompleteOpenChangeReason>,
                window: &mut Window,
                cx: &mut App,
            ) -> bool {
                self.set_open(false, options, window, cx)
            }

            /// Requests the opposite open state.
            pub fn toggle(
                &self,
                options: AutocompleteChangeOptions<AutocompleteOpenChangeReason>,
                window: &mut Window,
                cx: &mut App,
            ) -> bool {
                self.set_open(!self.is_open(cx), options, window, cx)
            }

            /// Highlights the suggestion matching a value.
            pub fn highlight(
                &self,
                value: Option<SharedString>,
                window: &mut Window,
                cx: &mut App,
            ) -> bool {
                self.0
                    .highlight(value.map(crate::lists::Value::from).as_ref(), window, cx)
            }
        }
    };
}
autocomplete_methods!(AutocompleteController);
autocomplete_methods!(AutocompleteApi);

impl Render for Autocomplete {
    fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl gpui::IntoElement {
        self.window = Some(window.window_handle());
        Combobox::bind(&self.suggestions)
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "autocomplete")))]
mod disabled;

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "autocomplete")))]
mod inline;

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "autocomplete")))]
mod live_options;

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "autocomplete")))]
mod projections;

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "autocomplete")))]
mod tests {
    use super::*;
    use crate::lists::ListItem;
    use gpui::TestAppContext;

    #[test]
    fn authored_content_reaches_the_shared_popup_including_presence_and_anchor() {
        use crate::platform::{Align, Anchor, Side, VirtualAnchor};
        use gpui::{point, px};
        let origin = point(px(22.), px(38.));
        let parts = ComboboxParts {
            content_props: AutocompleteContent(AutocompleteContentProps {
                align: Some(Align::End),
                align_offset: Some(px(-5.)),
                anchor: Some(Anchor::Virtual(VirtualAnchor::Point(origin))),
                arrow_padding: Some(px(3.)),
                collision_padding: Some(px(12.)),
                keep_mounted: true,
                side: Some(Side::Top),
                side_offset: Some(px(0.)),
            })
            .into(),
            ..Default::default()
        };
        let props = parts.content_props;
        assert!(props.keep_mounted);
        assert_eq!(props.anchor.unwrap().rect().unwrap().origin, origin);
        assert_eq!(props.side, Some(Side::Top));
        assert_eq!(props.side_offset, Some(px(0.)));
        assert_eq!(props.align, Some(Align::End));
        assert_eq!(props.align_offset, Some(px(-5.)));
        assert_eq!(props.arrow_padding, Some(px(3.)));
        assert_eq!(props.collision_padding, Some(px(12.)));
        let defaults: crate::combobox::ComboboxContentProps =
            AutocompleteContent(Default::default()).into();
        assert!(!defaults.keep_mounted);
        assert!(defaults.anchor.is_none());
        assert_eq!(defaults.side_offset, Some(px(4.)));
    }

    #[test]
    fn renderer_metadata_and_native_group_order_survive_composition() {
        use crate::lists::ListEntry;
        let item = AutocompleteItem(AutocompleteItemProps {
            value: "pear".into(),
            label: Some("Pear".into()),
            keywords: vec!["green".into()],
            disabled: true,
            group: Some("Fruit".into()),
            index: Some(19),
        });
        let meta: crate::renderer::AutocompleteItemMeta = item.clone().into();
        assert_eq!(meta.index, Some(19));
        assert_eq!(meta.group.as_deref(), Some("Fruit"));
        let group = AutocompleteGroup(
            AutocompleteGroupLabel(AutocompleteGroupLabelProps {
                group: Some("Fruit".into()),
            }),
            vec![
                item,
                AutocompleteItem(AutocompleteItemProps {
                    value: "Apple".into(),
                    ..Default::default()
                }),
            ],
        );
        let ListEntry::Group { label, items } = group.into() else {
            panic!("missing group")
        };
        assert_eq!(label, "Fruit");
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].label, "Pear");
        assert_eq!(items[0].value, "pear".into());
        assert!(items[0].disabled);
        assert_eq!(items[0].keywords[0], "green");
        assert_eq!(items[1].label, "Apple");
    }

    #[cfg(debug_assertions)]
    #[gpui::test]
    fn diagnostics_report_controlled_text_as_value_even_without_debug(cx: &mut TestAppContext) {
        use crate::kernel::dev::events::take;
        take("autocomplete");
        let (view, cx) = cx.add_window_view(|_, cx| {
            Autocomplete::new(
                AutocompleteOptions {
                    value: Some("initial".into()),
                    ..Default::default()
                }
                .on_value_change(|value, details| {
                    if value == "reject" {
                        details.cancel();
                    }
                }),
                cx,
            )
        });
        view.update_in(cx, |field, window, cx| {
            assert!(!field.set_value("reject", Default::default(), window, cx));
            assert!(field.set_value("accept", Default::default(), window, cx));
            assert_eq!(field.get_value(cx), "initial");
            assert!(field.set_open(true, Default::default(), window, cx));
        });
        let events = take("autocomplete");
        if !crate::kernel::dev::enabled() {
            assert!(events.is_empty());
            return;
        }
        assert_eq!(events.len(), 4, "{events:?}");
        assert_eq!(events[0]["controlled"], serde_json::json!(["value"]));
        for (event, (value, canceled)) in events[1..3]
            .iter()
            .zip([("reject", true), ("accept", false)])
        {
            assert_eq!(event["id"], events[0]["id"]);
            assert_eq!(event["key"], "value");
            assert_eq!(event["value"], value);
            assert_eq!(event["canceled"], canceled);
            assert_eq!(event["controlled"], true);
        }
        assert_eq!(events[3]["id"], events[0]["id"]);
        assert_eq!(events[3]["key"], "open");
        assert_eq!(events[3]["controlled"], false);
        view.update_in(cx, |field, window, cx| {
            assert!(field.set_open(false, Default::default(), window, cx));
        });
        assert!(take("popover").is_empty());
    }

    #[gpui::test]
    fn autocomplete_empty_receives_only_searches_without_matches(cx: &mut TestAppContext) {
        let latest = Rc::new(std::cell::RefCell::new(None));
        let (view, cx) = cx.add_window_view(|_, cx| {
            let mut input = Autocomplete::new(
                AutocompleteOptions {
                    items: Rc::from([ListItem::new("fruit", "Pear").disabled(true).into()]),
                    status: crate::lists::AsyncOptionsStatus::Loading,
                    ..Default::default()
                },
                cx,
            );
            let mut parts = ComboboxParts::default();
            let latest = latest.clone();
            AutocompleteEmpty::render(&mut parts, move |state: AutocompleteEmptyState| {
                latest.replace(Some((state.empty, state.loading, state.query)));
                gpui::div()
            });
            input.set_parts(parts, cx);
            input
        });
        view.update_in(cx, |input, window, cx| {
            input.set_value("plum", Default::default(), window, cx);
            input.set_open(true, Default::default(), window, cx);
        });
        crate::testing::settle(cx);
        assert_eq!(latest.take(), Some((true, true, "plum".into())));
        view.update_in(cx, |input, window, cx| {
            input.set_value("pear", Default::default(), window, cx);
        });
        crate::testing::settle(cx);
        assert!(latest.take().is_none());
    }

    #[gpui::test]
    fn autocomplete_controller_reports_only_distinct_value_writes(cx: &mut TestAppContext) {
        let controller = create_autocomplete_controller();
        let captured = Rc::new(std::cell::RefCell::new(Vec::new()));
        let (view, cx) = cx.add_window_view(|_, cx| {
            let observed = captured.clone();
            Autocomplete::new(
                AutocompleteOptions {
                    controller: Some(controller.clone()),
                    ..Default::default()
                }
                .on_value_change(move |text, details| {
                    let Some(InputEvent::Key(event)) = &details.event else {
                        panic!("missing originating key event");
                    };
                    assert_eq!(event.keystroke.key, "enter");
                    assert!(!details.composing);
                    observed.borrow_mut().push(text.clone());
                }),
                cx,
            )
        });
        crate::testing::settle(cx);
        let options = AutocompleteChangeOptions {
            reason: Some(AutocompleteValueChangeReason::Imperative),
            event: Some(InputEvent::Key(gpui::KeyDownEvent {
                keystroke: gpui::Keystroke::parse("enter").unwrap(),
                is_held: false,
                prefer_character_input: false,
            })),
        };
        cx.update(|window, cx| {
            assert!(controller.set_value("a", options.clone(), window, cx));
            assert!(!controller.set_value("a", options.clone(), window, cx));
            assert!(controller.clear(options.clone(), window, cx));
            assert!(!controller.clear(options, window, cx));
        });
        assert_eq!(*captured.borrow(), ["a", ""]);
        view.read_with(cx, |input, cx| assert!(input.get_value(cx).is_empty()));
    }

    #[gpui::test]
    fn autocomplete_trigger_focus_can_be_vetoed_without_blocking_typing(cx: &mut TestAppContext) {
        let heard = Rc::new(std::cell::RefCell::new(Vec::new()));
        let events = heard.clone();
        let (view, cx) = cx.add_window_view(|_, cx| {
            Autocomplete::new(
                AutocompleteOptions {
                    open_on_focus: true,
                    items: Rc::from([ListItem::new("astro", "Astro").into()]),
                    ..Default::default()
                }
                .on_open_change(move |open, details| {
                    let mut events = events.borrow_mut();
                    events.push((*open, details.reason));
                    if events.len() == 1 {
                        details.cancel();
                    }
                }),
                cx,
            )
        });
        cx.update(|window, _| window.activate_window());
        crate::testing::settle(cx);
        view.update_in(cx, |input, window, cx| input.focus(window, cx));
        crate::testing::settle(cx);
        assert_eq!(
            *heard.borrow(),
            [(true, AutocompleteOpenChangeReason::TriggerFocus)]
        );
        view.read_with(cx, |input, cx| assert!(!input.is_open(cx)));
        cx.simulate_keystrokes("a");
        view.read_with(cx, |input, cx| assert!(input.is_open(cx)));
        assert_eq!(
            *heard.borrow(),
            [
                (true, AutocompleteOpenChangeReason::TriggerFocus),
                (true, AutocompleteOpenChangeReason::InputChange)
            ]
        );
    }

    #[gpui::test]
    #[cfg(debug_assertions)]
    fn autocomplete_press_reopens_suggestions_after_escape_only_for_open_on_focus(
        cx: &mut TestAppContext,
    ) {
        use gpui::{div, prelude::*, px};
        for open_on_focus in [true, false] {
            let heard = Rc::new(std::cell::RefCell::new(Vec::new()));
            let events = heard.clone();
            let (view, cx) = cx.add_window_view(|_, cx| {
                let mut input = Autocomplete::new(
                    AutocompleteOptions {
                        open_on_focus,
                        items: Rc::from([ListItem::new("astro", "Astro").into()]),
                        ..Default::default()
                    }
                    .on_open_change(move |open, details| {
                        events
                            .borrow_mut()
                            .push((*open, details.reason, details.event.clone()));
                    }),
                    cx,
                );
                input.set_parts(
                    ComboboxParts {
                        input: Rc::new(|input| {
                            div()
                                .debug_selector(|| "search-editor".into())
                                .w(px(180.))
                                .child(input)
                        }),
                        ..Default::default()
                    },
                    cx,
                );
                input
            });
            cx.update(|window, _| window.activate_window());
            view.update_in(cx, |input, window, cx| input.focus(window, cx));
            crate::testing::settle(cx);
            if open_on_focus {
                view.read_with(cx, |input, cx| assert!(input.is_open(cx)));
                cx.simulate_keystrokes("escape");
                crate::testing::settle(cx);
            }
            view.read_with(cx, |input, cx| assert!(!input.is_open(cx)));
            heard.borrow_mut().clear();
            let field = cx.debug_bounds("search-editor").unwrap().center();
            cx.simulate_click(field, Default::default());
            crate::testing::settle(cx);
            view.read_with(cx, |input, cx| assert_eq!(input.is_open(cx), open_on_focus));
            if open_on_focus {
                assert!(matches!(
                    heard.borrow().as_slice(),
                    [(
                        true,
                        AutocompleteOpenChangeReason::TriggerPress,
                        Some(InputEvent::MouseDown(_))
                    )]
                ));
            } else {
                assert!(heard.borrow().is_empty());
            }
        }
    }

    #[gpui::test]
    fn inline_completion_selects_a_suffix_and_keeps_the_typed_query(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| {
            Autocomplete::new(
                AutocompleteOptions {
                    items: Rc::from([
                        ListItem::new("black", "blackberry").into(),
                        ListItem::new("blue", "blueberry").into(),
                    ]),
                    inline_complete: true,
                    ..Default::default()
                },
                cx,
            )
        });
        view.update_in(cx, |input, window, cx| input.focus(window, cx));
        let editor = view.read_with(cx, |input, cx| {
            input
                .suggestions
                .read(cx)
                .input_controller()
                .editor()
                .unwrap()
        });
        cx.simulate_keystrokes("b l");
        view.read_with(cx, |input, cx| {
            assert_eq!(input.get_value(cx), "blackberry");
            assert_eq!(editor.read(cx).value(), "blackberry");
        });
        cx.simulate_keystrokes("backspace");
        editor.read_with(cx, |editor, _| assert_eq!(editor.value(), "bl"));
        cx.simulate_keystrokes("down");
        editor.read_with(cx, |editor, _| assert_eq!(editor.value(), "blueberry"));
        cx.simulate_keystrokes("end");
        view.read_with(cx, |input, cx| assert_eq!(input.get_value(cx), "blueberry"));
        view.update_in(cx, |input, window, cx| {
            input.set_value("", Default::default(), window, cx);
        });
        cx.simulate_keystrokes("b escape");
        editor.read_with(cx, |editor, _| assert_eq!(editor.value(), "b"));
    }

    #[gpui::test]
    fn mounted_autocomplete_keeps_highlight_and_rows_current_across_query_and_data_changes(
        cx: &mut TestAppContext,
    ) {
        let controller = create_autocomplete_controller();
        let data = |more| {
            let mut items = vec![
                ListItem::new("apple", "Apple").into(),
                ListItem::new("banana", "Banana").into(),
                ListItem::new("grape", "Grape").into(),
                ListItem::new("mango", "Mango").into(),
            ];
            if more {
                items.push(ListItem::new("tangerine", "Tangerine").into());
            }
            Rc::from(items)
        };
        let mut view = crate::testing::mount(cx, |_, cx| {
            Autocomplete::new(
                AutocompleteOptions {
                    controller: Some(controller.clone()),
                    items: data(false),
                    ..Default::default()
                },
                cx,
            )
        });
        let root = view.root().clone();
        let labels = |view: &mut crate::testing::Mounted<Autocomplete>| {
            let tree = view.accessibility_tree().unwrap();
            let mut labels: Vec<_> = tree["nodes"]
                .as_object()
                .unwrap()
                .values()
                .filter(|node| node["aria"]["role"] == "ListBoxOption")
                .filter_map(|node| node["aria"]["label"].as_str().map(str::to_owned))
                .collect();
            labels.sort_unstable();
            labels
        };

        view.context().update(|window, cx| {
            controller.focus(window, cx);
            assert!(controller.set_open(true, Default::default(), window, cx));
            assert!(controller.highlight(Some("grape".into()), window, cx));
            assert_eq!(controller.get_highlighted(cx).as_deref(), Some("grape"));
            assert!(controller.highlight(Some("apple".into()), window, cx));
            assert_eq!(controller.get_highlighted(cx).as_deref(), Some("apple"));
        });
        assert_eq!(labels(&mut view), ["Apple", "Banana", "Grape", "Mango"]);

        view.context().update(|window, cx| {
            assert!(controller.set_value("a", Default::default(), window, cx));
            assert_eq!(controller.get_highlighted(cx).as_deref(), Some("apple"));
            assert!(controller.set_value("an", Default::default(), window, cx));
            assert!(controller.get_highlighted(cx).is_none());
        });
        assert_eq!(labels(&mut view), ["Banana", "Mango"]);
        view.context().update(|window, cx| {
            root.update(cx, |input, cx| {
                AutocompleteList(data(true)).apply(input, window, cx)
            });
        });
        assert_eq!(labels(&mut view), ["Banana", "Mango", "Tangerine"]);
        view.context().update(|window, cx| {
            assert_eq!(controller.get_value(cx).as_deref(), Some("an"));
            assert!(!controller.highlight(Some("apple".into()), window, cx));
            assert!(controller.highlight(Some("tangerine".into()), window, cx));
            assert_eq!(controller.get_highlighted(cx).as_deref(), Some("tangerine"));
        });
    }

    #[cfg(debug_assertions)]
    #[gpui::test]
    fn autocomplete_owner_close_unmounts_content_and_completes_once(cx: &mut TestAppContext) {
        use gpui::prelude::*;
        use std::cell::RefCell;

        let completed = Rc::new(RefCell::new(Vec::new()));
        let proposals = Rc::new(RefCell::new(Vec::new()));
        let (view, cx) = cx.add_window_view(|_, cx| {
            let (heard, proposed) = (completed.clone(), proposals.clone());
            let mut autocomplete = Autocomplete::new(
                AutocompleteOptions {
                    open: Some(false),
                    items: Rc::from([ListItem::new("apple", "Apple").into()]),
                    on_open_change_complete: Some(Rc::new(move |open| {
                        heard.borrow_mut().push(open)
                    })),
                    ..Default::default()
                }
                .on_open_change(move |open, _| proposed.borrow_mut().push(*open)),
                cx,
            );
            autocomplete.set_parts(
                ComboboxParts {
                    content: Rc::new(|| {
                        gpui::div().debug_selector(|| "autocomplete-owner-content".into())
                    }),
                    ..Default::default()
                },
                cx,
            );
            autocomplete
        });
        crate::testing::settle(cx);
        assert!(cx.debug_bounds("autocomplete-owner-content").is_none());
        for open in [true, false, false] {
            view.update_in(cx, |autocomplete, window, cx| {
                autocomplete.sync(None, Some(open), window, cx);
            });
            crate::testing::settle(cx);
            assert_eq!(
                view.read_with(cx, |autocomplete, cx| autocomplete.is_open(cx)),
                open
            );
            assert_eq!(
                cx.debug_bounds("autocomplete-owner-content").is_some(),
                open
            );
        }
        assert_eq!(*completed.borrow(), [true, false]);
        assert!(proposals.borrow().is_empty());
    }

    #[gpui::test]
    fn autocomplete_applies_controlled_replacements_and_rejects_edits(cx: &mut TestAppContext) {
        let changes = Rc::new(std::cell::RefCell::new(Vec::new()));
        let accepted = changes.clone();
        let (view, cx) = cx.add_window_view(move |_, cx| {
            Autocomplete::new(
                AutocompleteOptions {
                    items: Rc::from([
                        ListItem::new("apple", "Apple").into(),
                        ListItem::new("banana", "Banana").into(),
                    ]),
                    value: Some("".into()),
                    ..Default::default()
                }
                .on_value_change(move |text, details| {
                    if text == "a" {
                        accepted.borrow_mut().push(SharedString::from("ban"));
                    } else {
                        details.cancel();
                    }
                }),
                cx,
            )
        });
        view.update_in(cx, |input, window, cx| input.focus(window, cx));
        cx.simulate_keystrokes("a");
        assert_eq!(*changes.borrow(), ["ban"]);
        view.update_in(cx, |input, window, cx| {
            input.sync(changes.borrow().last().cloned(), Some(true), window, cx);
        });
        crate::testing::settle(cx);
        cx.simulate_keystrokes("x down");
        view.read_with(cx, |input, cx| {
            let editor = input
                .suggestions
                .read(cx)
                .input_controller()
                .editor()
                .unwrap();
            assert_eq!(input.get_value(cx), "ban");
            assert_eq!(editor.read(cx).value(), "ban");
            assert_eq!(input.get_highlighted(cx), Some("banana".into()));
        });
        assert_eq!(*changes.borrow(), ["ban"]);
    }

    #[gpui::test]
    fn autocomplete_submits_the_chosen_suggestion_with_its_key(cx: &mut TestAppContext) {
        let picked = Rc::new(std::cell::RefCell::new(Vec::new()));
        let selection = picked.clone();
        let submitted = Rc::new(std::cell::RefCell::new(Vec::new()));
        let output = submitted.clone();
        let (view, cx) = cx.add_window_view(|_, cx| {
            Autocomplete::new(
                AutocompleteOptions {
                    items: Rc::from([
                        ListItem::new("site-1", "Example").into(),
                        ListItem::new("site-2", "Example").into(),
                    ]),
                    submit_on_select: true,
                    on_submit: Some(Rc::new(move |text, details| {
                        output.borrow_mut().push((text.clone(), details.event))
                    })),
                    ..Default::default()
                }
                .on_value_change(move |text, d| {
                    selection.borrow_mut().push((
                        text.clone(),
                        d.reason,
                        d.item.clone(),
                        d.event.clone(),
                    ))
                }),
                cx,
            )
        });
        view.update_in(cx, |input, w, cx| input.focus(w, cx));
        cx.simulate_keystrokes("e x down down enter");
        let events = picked.borrow();
        assert_eq!(events[1].0, "ex");
        assert_eq!(events[1].1, AutocompleteValueChangeReason::InputChange);
        assert!(events[1].2.is_none());
        let (text, reason, item, event) = events.last().unwrap();
        assert_eq!(text, "Example");
        assert_eq!(*reason, AutocompleteValueChangeReason::ItemPress);
        assert_eq!(
            item.as_ref(),
            Some(&AutocompleteSuggestion {
                value: "site-2".into(),
                label: "Example".into()
            })
        );
        assert!(matches!(event, Some(InputEvent::Key(e)) if e.keystroke.key == "enter"));
        let submitted = submitted.borrow();
        assert_eq!(submitted.len(), 1);
        assert_eq!(submitted[0].0, "Example");
        assert!(matches!(&submitted[0].1, Some(InputEvent::Key(e)) if e.keystroke.key == "enter"));
    }
    #[gpui::test]
    fn autocomplete_sheet_keeps_the_agent_field_name(cx: &mut TestAppContext) {
        use crate::agent::Control;
        let (view, cx) = cx.add_window_view(|_, cx| {
            Autocomplete::new(
                AutocompleteOptions {
                    label: Some("Fruit".into()),
                    default_open: true,
                    presentation: Some(crate::combobox::ComboboxPresentation::Sheet),
                    ..Default::default()
                },
                cx,
            )
        });
        crate::testing::settle(cx);
        view.update_in(cx, |input, window, cx| {
            assert_eq!(input.name(), ("autocomplete", "Fruit"));
            assert!(input.is_open(cx));
            assert_eq!(input.inspect().properties["open"], true);
            input
                .apply_in("setValue", &["Pear".into()], window, cx)
                .unwrap();
            assert_eq!(input.inspect().value, "Pear");
            assert_eq!(input.get_value(cx), "Pear");
        });
    }
    #[gpui::test]
    fn autocomplete_disabled_deletion_escape_and_external_edit(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| {
            Autocomplete::new(
                AutocompleteOptions {
                    items: Rc::from([
                        ListItem::new("banana", "Banana").into(),
                        ListItem::new("cherry", "Cherry").disabled(true).into(),
                    ]),
                    inline_complete: true,
                    auto_highlight: true,
                    ..Default::default()
                },
                cx,
            )
        });
        view.update_in(cx, |input, w, cx| input.focus(w, cx));
        for (keys, expected) in [
            ("c h", "ch"),
            ("ctrl-a b a n backspace", "ban"),
            ("a escape", "bana"),
        ] {
            cx.simulate_keystrokes(keys);
            view.read_with(cx, |input, cx| {
                let editor = input
                    .suggestions
                    .read(cx)
                    .input_controller()
                    .editor()
                    .unwrap();
                assert_eq!(input.get_value(cx), expected, "{keys}");
                assert_eq!(editor.read(cx).value(), expected, "{keys}");
            });
        }
        view.update_in(cx, |input, w, cx| {
            assert!(input.set_value("nana", Default::default(), w, cx));
            assert_eq!(input.get_value(cx), "nana");
        });
    }
    #[gpui::test]
    fn inline_completion_waits_for_the_controlled_value_owner(cx: &mut TestAppContext) {
        let proposals = Rc::new(std::cell::RefCell::new(Vec::new()));
        let recorded = proposals.clone();
        let (view, cx) = cx.add_window_view(move |_, cx| {
            let options = AutocompleteOptions {
                items: Rc::from([ListItem::new("blue", "blueberry").into()]),
                inline_complete: true,
                default_open: true,
                value: Some("bl".into()),
                ..Default::default()
            };
            Autocomplete::new(
                options.on_value_change(move |value, _| recorded.borrow_mut().push(value.clone())),
                cx,
            )
        });
        view.update_in(cx, |input, window, cx| input.focus(window, cx));
        cx.simulate_keystrokes("down");
        view.read_with(cx, |input, cx| {
            let editor = input
                .suggestions
                .read(cx)
                .input_controller()
                .editor()
                .unwrap();
            assert_eq!(editor.read(cx).value(), "blueberry");
        });
        cx.simulate_keystrokes("end");
        cx.run_until_parked();
        view.read_with(cx, |input, cx| {
            let editor = input
                .suggestions
                .read(cx)
                .input_controller()
                .editor()
                .unwrap();
            assert_eq!(input.get_value(cx), "bl");
            assert_eq!(editor.read(cx).value(), "bl");
        });
        assert_eq!(*proposals.borrow(), [SharedString::from("blueberry")]);
    }

    #[gpui::test]
    fn inserting_inside_a_query_never_autocompletes(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| {
            Autocomplete::new(
                AutocompleteOptions {
                    items: Rc::from([ListItem::new("Aplomb", "Aplomb").into()]),
                    inline_complete: true,
                    ..Default::default()
                },
                cx,
            )
        });
        view.update_in(cx, |input, window, cx| {
            input.set_value("al", Default::default(), window, cx);
            input.focus(window, cx);
        });
        cx.simulate_keystrokes("end left p");
        view.read_with(cx, |input, cx| {
            let editor = input
                .suggestions
                .read(cx)
                .input_controller()
                .editor()
                .unwrap();
            assert_eq!(editor.read(cx).value(), "apl");
            assert!(!editor.read(cx).has_preview());
        });
    }

    #[gpui::test]
    fn accepting_inline_completion_keeps_its_value_on_escape(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| {
            Autocomplete::new(
                AutocompleteOptions {
                    items: Rc::from([ListItem::new("Vancouver", "Vancouver").into()]),
                    inline_complete: true,
                    ..Default::default()
                },
                cx,
            )
        });
        view.update_in(cx, |input, window, cx| input.focus(window, cx));
        cx.simulate_keystrokes("v a");
        cx.run_until_parked();
        view.read_with(cx, |input, cx| {
            assert_eq!(input.get_value(cx), "vancouver");
            let editor = input
                .suggestions
                .read(cx)
                .input_controller()
                .editor()
                .unwrap();
            assert!(editor.read(cx).has_preview());
            assert_eq!(editor.read(cx).value(), "vancouver");
        });
        cx.simulate_keystrokes("right escape");
        cx.run_until_parked();
        view.read_with(cx, |input, cx| assert_eq!(input.get_value(cx), "vancouver"));
    }

    #[gpui::test]
    fn accepting_a_suggestion_can_fill_without_submitting(cx: &mut TestAppContext) {
        let submissions = Rc::new(std::cell::RefCell::new(Vec::new()));
        let recorded = submissions.clone();
        let (view, cx) = cx.add_window_view(move |_, cx| {
            Autocomplete::new(
                AutocompleteOptions {
                    items: Rc::from([ListItem::new("rio", "Rio de Janeiro").into()]),
                    submit_on_select: false,
                    on_submit: Some(Rc::new(move |text, _| {
                        recorded.borrow_mut().push(text.clone());
                    })),
                    ..Default::default()
                },
                cx,
            )
        });
        view.update_in(cx, |input, window, cx| input.focus(window, cx));
        cx.simulate_keystrokes("x enter");
        assert_eq!(*submissions.borrow(), [SharedString::from("x")]);
        view.update_in(cx, |input, window, cx| {
            input.set_value("rio", Default::default(), window, cx);
        });
        cx.simulate_keystrokes("down enter");
        view.read_with(cx, |input, cx| {
            assert_eq!(input.get_value(cx), "Rio de Janeiro");
            assert!(!input.suggestions.read(cx).is_open());
        });
        assert_eq!(*submissions.borrow(), [SharedString::from("x")]);
    }

    #[gpui::test]
    fn enter_submits_free_text_and_the_label_of_an_accepted_suggestion(cx: &mut TestAppContext) {
        let log = Rc::new(std::cell::RefCell::new(Vec::new()));
        let submitted = log.clone();
        let (root, cx) = cx.add_window_view(|_, cx| {
            Autocomplete::new(
                AutocompleteOptions {
                    items: Rc::from([ListItem::new("yvr", "Vancouver").into()]),
                    auto_highlight: true,
                    submit_on_select: true,
                    on_submit: Some(Rc::new(move |text, details| {
                        assert!(matches!(details.event, Some(InputEvent::Key(_))));
                        submitted.borrow_mut().push(text.to_string());
                    })),
                    ..Default::default()
                },
                cx,
            )
        });
        root.update_in(cx, |input, w, cx| input.focus(w, cx));
        cx.simulate_keystrokes("v a enter");
        cx.run_until_parked();
        root.update_in(cx, |input, w, cx| {
            assert!(input.clear(Default::default(), w, cx));
        });
        cx.simulate_keystrokes("z z enter");
        cx.run_until_parked();
        assert_eq!(*log.borrow(), ["Vancouver", "zz"]);
    }
}
