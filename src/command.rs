//! Command from `components/command/command.ts`.
//! Use `create_command_controller()` to control a native command palette.
//! A GPUI entity retains the search editor, scroll handle and pending actions.
//! Render callbacks replace DOM children and provide owned match segments.
//!
//! For shortcuts outside the editor, bind the window root with
//! [`crate::shortcuts::bind_shortcuts`] and [`crate::shortcuts::SHORTCUTS`].
//!
//! The insertion policy belongs to Trigger Menu suggestions.
//!
//! ```compile_fail,E0560
//! use gpui_ui_sdk::{command::CommandDataItem, trigger_menu::TriggerAfter};
//! let copy = CommandDataItem {
//!     after: TriggerAfter::Submit,
//!     ..CommandDataItem::new("Copy")
//! };
//! ```

mod window_shortcuts;

use crate::{
    kernel::{
        ChangeDetails, ChangeReason, ChangeSource, EventDetails, InputEvent, TextChangeDetails,
        dispatch, with_source,
    },
    lists::{
        AsyncOptionsStatus, ListAnnouncement, ListFilter, ListItem, SearchFilter, describe_list,
    },
    platform::{ShortcutPlatform, format_shortcut},
    search::{self, SearchEvent, SearchItem},
    text::{MatchMode, match_ranges, match_segments},
};
use gpui::{prelude::*, *};
use std::{cell::RefCell, future::Future, pin::Pin, rc::Rc};

#[cfg(all(test, debug_assertions, any(not(sdk_focus), sdk_focus = "command")))]
mod diagnostic_tests;
#[cfg(debug_assertions)]
mod diagnostics;
mod schema;

type Engine = search::Command<String>;

/// A command or command page.
#[derive(Debug, Clone, Default)]
pub struct CommandDataItem {
    /// Key sent to the action.
    pub value: String,
    /// Searchable label.
    pub label: SharedString,
    /// Additional search terms.
    pub keywords: Vec<String>,
    /// Skip this item during navigation.
    pub disabled: bool,
    /// Accelerator, for example `mod+p`.
    pub shortcut: Option<String>,
    /// Child page if any.
    pub items: Option<CommandData>,
}
impl CommandDataItem {
    /// A command whose label also serves as its value.
    #[must_use]
    pub fn new(value: impl Into<String>) -> Self {
        let value = value.into();
        Self {
            label: value.clone().into(),
            value,
            ..Default::default()
        }
    }
}
/// The group discriminator in a command data source.
#[derive(Clone, Copy, Debug, Default)]
pub enum CommandGroupType {
    /// A labelled group.
    #[default]
    Group,
}
/// A group of commands at one level.
#[derive(Debug, Clone, Default)]
pub struct CommandDataGroup {
    /// Group discriminator.
    pub r#type: CommandGroupType,
    /// Heading.
    pub label: SharedString,
    /// Children, in source order.
    pub items: Vec<CommandDataItem>,
}
/// An entry at a level of the palette.
#[derive(Debug, Clone)]
pub enum CommandEntry {
    /// Command or page.
    Item(CommandDataItem),
    /// Labelled section.
    Group(CommandDataGroup),
    /// Boundary between adjacent commands.
    Separator,
}
impl From<&str> for CommandEntry {
    fn from(value: &str) -> Self {
        Self::Item(CommandDataItem::new(value))
    }
}
impl From<CommandDataItem> for CommandEntry {
    fn from(value: CommandDataItem) -> Self {
        Self::Item(value)
    }
}
/// Page data, in source order.
pub type CommandData = Vec<CommandEntry>;
fn commands(
    data: &[CommandEntry],
) -> impl Iterator<Item = (&CommandDataItem, Option<&SharedString>)> {
    indexed_commands(data).map(|(_, _, item, group)| (item, group))
}

fn indexed_commands(
    data: &[CommandEntry],
) -> impl Iterator<Item = (usize, usize, &CommandDataItem, Option<&SharedString>)> {
    data.iter().enumerate().flat_map(|(index, entry)| {
        let (items, group): (&[CommandDataItem], _) = match entry {
            CommandEntry::Item(item) => (std::slice::from_ref(item), None),
            CommandEntry::Group(g) => (&g.items, Some(&g.label)),
            CommandEntry::Separator => (&[], None),
        };
        items
            .iter()
            .enumerate()
            .map(move |(child, item)| (index, child, item, group))
    })
}

fn displayed_entries(
    source: &[CommandEntry],
    rows: &[&SearchItem<String>],
    filtering: bool,
) -> CommandData {
    if !filtering {
        return source.to_vec();
    }
    // Ranking within one group leaves its boundaries intact. Moving a top-level
    // entry discards all separators, as they describe the original order.
    let ordered = rows.windows(2).all(|pair| pair[0].entry <= pair[1].entry);
    let mut entries = Vec::new();
    let mut start = 0;
    for batch in rows.chunk_by(|a, b| a.entry == b.entry) {
        let index = batch[0].entry;
        if ordered
            && start > 0
            && source[start..index]
                .iter()
                .any(|entry| matches!(entry, CommandEntry::Separator))
        {
            entries.push(CommandEntry::Separator);
        }
        let entry = match &source[index] {
            CommandEntry::Group(group) => CommandEntry::Group(CommandDataGroup {
                label: group.label.clone(),
                r#type: group.r#type,
                items: batch
                    .iter()
                    .map(|row| group.items[row.child].clone())
                    .collect(),
            }),
            item => item.clone(),
        };
        entries.push(entry);
        start = index + 1;
    }
    entries
}

/// Resolve the page stack one level at a time, searching within groups.
/// Missing pages leave rendering to composed parts.
#[must_use]
#[doc(alias = "pageItems")]
pub fn page_items<'a>(
    mut items: Option<&'a CommandData>,
    pages: &[String],
) -> Option<&'a CommandData> {
    for key in pages {
        items = commands(items?)
            .filter(|(item, _)| item.value == *key)
            .last()?
            .0
            .items
            .as_ref();
    }
    items
}
fn flatten(data: &CommandData) -> Vec<SearchItem<String>> {
    flatten_page(data, &mut |key| {
        crate::kernel::warn(
            format_args!("Two items have the value {key:?}"),
            Some(("command", None)),
        );
    })
}

fn flatten_page(
    data: &CommandData,
    warn_duplicate: &mut dyn FnMut(&str),
) -> Vec<SearchItem<String>> {
    #[cfg(debug_assertions)]
    let mut keys = std::collections::HashSet::new();
    indexed_commands(data)
        .map(|(entry, child, item, group)| {
            #[cfg(debug_assertions)]
            if !keys.insert(item.value.as_str()) {
                warn_duplicate(&item.value);
            }
            SearchItem {
                key: item.value.clone(),
                label: item.label.clone(),
                keywords: item.keywords.clone(),
                group: group.cloned(),
                entry,
                child,
                disabled: item.disabled,
                shortcut: item.shortcut.clone(),
                page: item
                    .items
                    .as_ref()
                    .map(|page| flatten_page(page, warn_duplicate)),
            }
        })
        .collect()
}

/// An initiating event and a typed reason.
#[derive(Debug, Clone)]
pub struct CommandChangeOptions<R> {
    /// Reason override.
    pub reason: Option<R>,
    /// Native event.
    pub event: Option<InputEvent>,
}
impl<R> Default for CommandChangeOptions<R> {
    fn default() -> Self {
        Self {
            reason: None,
            event: None,
        }
    }
}
/// Information accompanying a command invocation.
#[derive(Debug, Clone)]
pub struct CommandActionDetails {
    /// Original input if available.
    pub event: Option<InputEvent>,
    /// Initiating device or caller.
    pub source: ChangeSource,
}
/// The highlighted command and its position in the ranked list.
#[derive(Debug, Clone)]
pub struct CommandValueChangeDetails {
    /// Visible position. None when no command is highlighted.
    pub index: Option<usize>,
    /// What moved the highlight.
    pub reason: CommandValueChangeReason,
    /// Original event.
    pub event: Option<InputEvent>,
    /// What initiated the highlight proposal.
    pub source: ChangeSource,
    canceled: bool,
}

impl CommandValueChangeDetails {
    /// Refuse this highlight.
    pub fn cancel(&mut self) {
        self.canceled = true;
    }

    /// Whether the highlight was refused.
    #[must_use]
    pub fn canceled(&self) -> bool {
        self.canceled
    }
}
/// Why the stack of pages changed: a command opened one, or Backspace or Escape went back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandPagesChangeReason {
    /// back.
    #[doc(alias = "back")]
    Back,
    /// escape-key.
    #[doc(alias = "escape-key")]
    EscapeKey,
    /// imperative.
    #[doc(alias = "imperative")]
    Imperative,
    /// item-press.
    #[doc(alias = "item-press")]
    ItemPress,
    /// shortcut.
    #[doc(alias = "shortcut")]
    Shortcut,
}
/// Why the search text changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandQueryChangeReason {
    /// back.
    #[doc(alias = "back")]
    Back,
    /// escape-key.
    #[doc(alias = "escape-key")]
    EscapeKey,
    /// imperative.
    #[doc(alias = "imperative")]
    Imperative,
    /// input-change.
    #[doc(alias = "input-change")]
    InputChange,
    /// item-press.
    #[doc(alias = "item-press")]
    ItemPress,
    /// shortcut.
    #[doc(alias = "shortcut")]
    Shortcut,
}
/// Why the highlighted command changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandValueChangeReason {
    /// back.
    #[doc(alias = "back")]
    Back,
    /// escape-key.
    #[doc(alias = "escape-key")]
    EscapeKey,
    /// imperative.
    #[doc(alias = "imperative")]
    Imperative,
    /// input-change.
    #[doc(alias = "input-change")]
    InputChange,
    /// item-hover.
    #[doc(alias = "item-hover")]
    ItemHover,
    /// item-press.
    #[doc(alias = "item-press")]
    ItemPress,
    /// item-removed.
    #[doc(alias = "item-removed")]
    ItemRemoved,
    /// list-navigation.
    #[doc(alias = "list-navigation")]
    ListNavigation,
    /// shortcut.
    #[doc(alias = "shortcut")]
    Shortcut,
}
impl CommandValueChangeReason {
    fn query_reason(self) -> CommandQueryChangeReason {
        use CommandQueryChangeReason as Query;
        match self {
            Self::Back => Query::Back,
            Self::EscapeKey => Query::EscapeKey,
            Self::Imperative => Query::Imperative,
            Self::ItemPress => Query::ItemPress,
            Self::Shortcut => Query::Shortcut,
            _ => Query::InputChange,
        }
    }

    fn pages_reason(self) -> CommandPagesChangeReason {
        use CommandPagesChangeReason as Pages;
        match self {
            Self::Back => Pages::Back,
            Self::EscapeKey => Pages::EscapeKey,
            Self::Imperative => Pages::Imperative,
            Self::Shortcut => Pages::Shortcut,
            _ => Pages::ItemPress,
        }
    }
}

impl From<CommandValueChangeReason> for ChangeReason {
    fn from(reason: CommandValueChangeReason) -> Self {
        match reason {
            CommandValueChangeReason::Back => ChangeReason::Back,
            CommandValueChangeReason::EscapeKey => ChangeReason::EscapeKey,
            CommandValueChangeReason::Imperative => ChangeReason::Imperative,
            CommandValueChangeReason::InputChange => ChangeReason::InputChange,
            CommandValueChangeReason::ItemHover => ChangeReason::ItemHover,
            CommandValueChangeReason::ItemPress => ChangeReason::ItemPress,
            CommandValueChangeReason::ItemRemoved => ChangeReason::ItemRemoved,
            CommandValueChangeReason::ListNavigation => ChangeReason::ListNavigation,
            CommandValueChangeReason::Shortcut => ChangeReason::Shortcut,
        }
    }
}

impl From<CommandQueryChangeReason> for CommandValueChangeReason {
    fn from(reason: CommandQueryChangeReason) -> Self {
        use CommandQueryChangeReason as Query;
        match reason {
            Query::Back => Self::Back,
            Query::EscapeKey => Self::EscapeKey,
            Query::Imperative => Self::Imperative,
            Query::InputChange => Self::InputChange,
            Query::ItemPress => Self::ItemPress,
            Query::Shortcut => Self::Shortcut,
        }
    }
}

impl From<CommandPagesChangeReason> for CommandValueChangeReason {
    fn from(reason: CommandPagesChangeReason) -> Self {
        use CommandPagesChangeReason as Pages;
        match reason {
            Pages::Back => Self::Back,
            Pages::EscapeKey => Self::EscapeKey,
            Pages::Imperative => Self::Imperative,
            Pages::ItemPress => Self::ItemPress,
            Pages::Shortcut => Self::Shortcut,
        }
    }
}

/// Result of an asynchronous command. Failure is exposed on the row.
pub type CommandTask = Pin<Box<dyn Future<Output = Result<(), SharedString>>>>;
type Action = Rc<dyn Fn(&str, &CommandActionDetails) -> CommandTask>;
type OnValue = Rc<dyn Fn(Option<&str>, &mut CommandValueChangeDetails)>;
type OnQuery = Rc<dyn Fn(&str, &mut TextChangeDetails<CommandQueryChangeReason>)>;
type OnPages = Rc<dyn Fn(&[String], &mut ChangeDetails<CommandPagesChangeReason, InputEvent>)>;
type Announce = Rc<dyn Fn(&ListAnnouncement) -> Option<SharedString>>;
type Select = Rc<dyn Fn(&mut CommandSelectEvent, &CommandActionDetails) -> Option<CommandTask>>;

/// Cancelable selection passed to an item's `on_select` callback.
/// The initiating input, when available, is in [`CommandActionDetails`].
#[derive(Debug)]
pub struct CommandSelectEvent {
    prevented: bool,
}

impl CommandSelectEvent {
    /// Skip the page change or root action. Returned work still runs.
    pub fn prevent_default(&mut self) {
        self.prevented = true;
    }

    /// Whether the default action has been canceled.
    #[must_use]
    pub fn default_prevented(&self) -> bool {
        self.prevented
    }
}

/// Command configuration. Omitted policies use the upstream defaults.
#[derive(Default, Clone)]
pub struct CommandOptions {
    /// Controlled highlight, including an explicit absence.
    pub value: Option<Option<String>>,
    /// Initial highlighted key.
    #[doc(alias = "defaultValue")]
    pub default_value: Option<Option<String>>,
    /// Highlight requests.
    #[doc(alias = "onValueChange")]
    pub on_value_change: Option<OnValue>,
    /// Controlled search text.
    pub query: Option<String>,
    /// Initial search text.
    #[doc(alias = "defaultQuery")]
    pub default_query: String,
    /// Search text requests.
    #[doc(alias = "onQueryChange")]
    pub on_query_change: Option<OnQuery>,
    /// Controlled page path.
    pub pages: Option<Vec<String>>,
    /// Initial path.
    #[doc(alias = "defaultPages")]
    pub default_pages: Vec<String>,
    /// Page navigation requests.
    #[doc(alias = "onPagesChange")]
    pub on_pages_change: Option<OnPages>,
    /// Run the selected command.
    #[doc(alias = "onAction")]
    pub on_action: Option<Action>,
    /// Accessible label for a slow action.
    #[doc(alias = "pendingAnnouncement")]
    pub pending_announcement: Option<SharedString>,
    /// Root data.
    pub items: CommandData,
    /// Suggestions for an empty query.
    #[doc(alias = "emptyItems")]
    pub empty_items: Option<CommandData>,
    /// Fuzzy by default. A custom predicate can inspect the command's string
    /// key, label, keywords and disabled state. Positive ranks sort highest first.
    pub filter: Option<SearchFilter>,
    /// Highlight the first enabled result by default.
    #[doc(alias = "autoHighlight")]
    pub auto_highlight: Option<bool>,
    /// Wrap at the ends by default.
    pub r#loop: Option<bool>,
    /// Async result state.
    pub status: AsyncOptionsStatus,
    /// Request the next page.
    #[doc(alias = "onLoadMore")]
    pub on_load_more: Option<Rc<dyn Fn()>>,
    /// Localized result announcements.
    pub announcement: Option<Announce>,
    /// External control.
    pub controller: Option<CommandController>,
    /// Enable diagnostics.
    pub debug: bool,
}
impl std::fmt::Debug for CommandOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CommandOptions")
            .field("items", &self.items)
            .field("status", &self.status)
            .finish_non_exhaustive()
    }
}
/// State shared by root and page renderers.
#[derive(Debug, Clone)]
pub struct CommandState {
    /// Current page, absent at the root.
    pub page: Option<String>,
    /// Results are loading.
    pub loading: bool,
}
/// Editor state.
#[derive(Debug, Clone)]
pub struct CommandInputState {
    /// Active page.
    pub page: Option<String>,
}
/// List state for rendering ranked results.
#[derive(Debug, Clone)]
pub struct CommandListState {
    /// Current data after filtering.
    pub items: CommandData,
    /// Loading or failure status.
    pub status: AsyncOptionsStatus,
}
/// Current command state.
#[derive(Debug, Clone)]
pub struct CommandItemState {
    /// Active keyboard or pointer target.
    pub highlighted: bool,
    /// Unavailable command.
    pub disabled: bool,
    /// An action is in flight.
    pub pending: bool,
    /// The latest action failure.
    pub error: Option<SharedString>,
}
/// A command's composition props.
#[derive(Clone, Default)]
pub struct CommandItemProps {
    /// Command key.
    pub value: String,
    /// Display text.
    pub label: SharedString,
    /// Additional search terms.
    pub keywords: Vec<String>,
    /// Unavailable command.
    pub disabled: bool,
    /// Keyboard shortcut.
    pub shortcut: Option<String>,
    /// Destination page.
    pub page: Option<String>,
    /// Owning page.
    #[doc(alias = "inPage")]
    pub in_page: Option<String>,
    /// Group identity.
    pub group: Option<SharedString>,
    /// Visible index.
    pub index: Option<usize>,
    /// Original command data.
    pub data: Option<CommandDataItem>,
    /// Runs before the default action. Return a task to keep this item pending.
    #[doc(alias = "onSelect")]
    pub on_select: Option<Select>,
}
impl std::fmt::Debug for CommandItemProps {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CommandItemProps")
            .field("value", &self.value)
            .field("label", &self.label)
            .finish_non_exhaustive()
    }
}
/// The search matches inside a label.
#[derive(Debug, Clone)]
pub struct CommandItemTextState {
    /// Whether a search term matched.
    pub matched: bool,
    /// Runs paired with their match flags.
    pub segments: Vec<(String, bool)>,
}
/// Icon configuration.
#[derive(Debug, Default, Clone)]
pub struct CommandItemIconProps {
    /// Mirror in right-to-left layouts.
    pub mirror: bool,
}
/// Icon state.
#[derive(Debug, Default, Clone)]
pub struct CommandItemIconState {
    /// Whether the icon should be mirrored.
    pub mirror: bool,
}
/// Current result count.
#[derive(Debug, Clone)]
pub struct CommandStatusState {
    /// Number of matches.
    pub count: usize,
    /// Loading another page.
    pub loading: bool,
    /// Status of the last request.
    pub status: AsyncOptionsStatus,
}
/// State for an empty result.
#[derive(Debug, Clone)]
pub struct CommandEmptyState {
    /// No results match.
    pub empty: bool,
    /// More results are pending.
    pub loading: bool,
    /// Search text.
    pub query: SharedString,
}
/// A named page.
#[derive(Debug, Default, Clone)]
pub struct CommandPageProps {
    /// None denotes the root.
    pub value: Option<String>,
}
/// A group's accessible heading.
#[derive(Debug, Clone)]
pub struct CommandGroupLabelProps {
    /// Group identity.
    pub group: SharedString,
}
/// Override or inherit a command's shortcut.
#[derive(Debug, Clone, Default)]
pub struct CommandShortcutProps {
    /// Explicit shortcut, before inheritance.
    pub shortcut: Option<String>,
}
/// Platform-specific shortcut hint.
#[derive(Debug, Clone)]
pub struct CommandShortcutState {
    /// Formatted shortcut.
    pub text: String,
}
/// The shortcut part.
#[derive(Debug)]
pub struct CommandShortcut;
impl CommandShortcut {
    /// An explicit shortcut overrides the item shortcut, including an empty string.
    #[must_use]
    pub fn state(
        props: &CommandShortcutProps,
        item: &CommandItemProps,
        platform: ShortcutPlatform,
    ) -> CommandShortcutState {
        CommandShortcutState {
            text: props
                .shortcut
                .as_deref()
                .or(item.shortcut.as_deref())
                .map_or_else(String::new, |keys| format_shortcut(keys, platform)),
        }
    }
}
/// The matched-text part.
#[derive(Debug)]
pub struct CommandItemText;
impl CommandItemText {
    /// Project an item label into matched and unmatched segments.
    #[must_use]
    pub fn state(label: &str, query: &str, mode: MatchMode) -> CommandItemTextState {
        let ranges = match_ranges(label, query, mode);
        CommandItemTextState {
            matched: !ranges.is_empty(),
            segments: match_segments(label, &ranges)
                .into_iter()
                .map(|s| (s.text.to_owned(), s.r#match))
                .collect(),
        }
    }
}
/// A composable command item.
#[derive(Debug, Clone)]
pub struct CommandItem(pub CommandItemProps);
/// A page with its own items.
#[derive(Debug, Default, Clone)]
pub struct CommandPage(pub CommandPageProps, pub Vec<CommandItem>);
/// A group of commands.
#[derive(Debug, Clone)]
pub struct CommandGroup(pub CommandGroupLabel, pub Vec<CommandItem>);
/// Heading part.
#[derive(Debug, Clone)]
pub struct CommandGroupLabel(pub CommandGroupLabelProps);
/// Icon part.
#[derive(Debug, Default)]
pub struct CommandItemIcon(pub CommandItemIconProps);
impl CommandItemIcon {
    /// Render decorative artwork. Flip a directional icon when mirror is set and the layout is RTL.
    #[must_use]
    pub fn bind(&self, render: impl FnOnce(CommandItemIconState) -> Div) -> Div {
        let artwork = render(CommandItemIconState {
            mirror: self.0.mirror,
        });
        gpui::div().child(crate::lists::icons::graphic("command-item-icon", artwork))
    }
}
/// A separator between adjacent rows.
#[derive(Debug)]
pub struct CommandSeparator;
impl CommandSeparator {
    /// The application supplies the separator's appearance.
    #[must_use]
    pub fn bind(host: Div) -> impl IntoElement {
        crate::lists::icons::graphic("command-separator", host)
    }
}
type Slot<T> = Rc<dyn Fn(&T) -> Div>;
type RowSlot = Rc<dyn Fn(&CommandItemProps, &CommandItemState) -> AnyElement>;
type InputSlot = Rc<dyn Fn(&CommandInputState, Entity<crate::text::TextInput>) -> AnyElement>;
/// List host.
#[derive(Clone, Default)]
pub struct CommandList(Option<Slot<CommandListState>>);
/// A live region outside the list. The renderer runs even when there are
/// results. Show a message when `state.empty` and, for async results, check
/// `state.loading` before reporting no matches.
#[derive(Clone, Default)]
pub struct CommandEmpty(Option<Slot<CommandEmptyState>>);
/// Status renderer.
#[derive(Clone, Default)]
pub struct CommandStatus(Option<Slot<CommandStatusState>>);
/// Search editor host.
#[derive(Clone, Default)]
pub struct CommandInput {
    render: Option<InputSlot>,
    placeholder: Option<Prompt>,
}
type Prompt = Rc<dyn Fn(&CommandInputState) -> SharedString>;
macro_rules! host {
    ($part:ident,$state:ty) => {
        impl std::fmt::Debug for $part {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.debug_tuple(stringify!($part))
                    .field(&self.0.is_some())
                    .finish()
            }
        }
        impl $part {
            /// Supply a host for this part.
            #[must_use]
            pub fn new(render: impl Fn(&$state) -> Div + 'static) -> Self {
                Self(Some(Rc::new(render)))
            }
        }
    };
}
host!(CommandList, CommandListState);
host!(CommandEmpty, CommandEmptyState);
host!(CommandStatus, CommandStatusState);
impl std::fmt::Debug for CommandInput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CommandInput")
            .field("render", &self.render.is_some())
            .field("placeholder", &self.placeholder.is_some())
            .finish()
    }
}
impl CommandInput {
    /// Place the native editor inside an application host.
    #[must_use]
    pub fn new<E: IntoElement>(
        render: impl Fn(&CommandInputState, Entity<crate::text::TextInput>) -> E + 'static,
    ) -> Self {
        Self {
            render: Some(Rc::new(move |s, e| render(s, e).into_any_element())),
            placeholder: None,
        }
    }

    /// Show a prompt for the active page without changing the field's accessible name.
    #[must_use]
    pub fn placeholder(
        mut self,
        prompt: impl Fn(&CommandInputState) -> SharedString + 'static,
    ) -> Self {
        self.placeholder = Some(Rc::new(prompt));
        self
    }
}

struct PageRequest {
    path: Vec<String>,
    reason: CommandPagesChangeReason,
    details: CommandActionDetails,
}

type PendingPage = Rc<std::cell::Cell<Option<PageRequest>>>;

/// Command root and native interaction owner.
pub struct Command {
    #[cfg(debug_assertions)]
    id: SharedString,
    label: SharedString,
    // Control::inspect has no App. Keep just the active path and query here,
    // and read choices from the app's existing data on inspection.
    agent_query: String,
    agent_pages: Vec<String>,
    agent_highlight: Option<String>,
    engine: Entity<Engine>,
    options: CommandOptions,
    composed: Rc<Vec<ComposedPage>>,
    input: CommandInput,
    list: CommandList,
    separator: Rc<dyn Fn() -> Div>,
    empty: CommandEmpty,
    status: CommandStatus,
    item: Option<RowSlot>,
    details: Rc<RefCell<CommandActionDetails>>,
    cause: Rc<std::cell::Cell<CommandValueChangeReason>>,
    pending_page: PendingPage,
    modality: Option<ChangeSource>,
    pointer_position: Option<Point<Pixels>>,
    requested_more: bool,
    virtual_height: Option<Pixels>,
    virtual_scroll: UniformListScrollHandle,
    revealed: Option<(usize, String)>,
    _subscriptions: Vec<Subscription>,
}
impl std::fmt::Debug for Command {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Command")
            .field("options", &self.options)
            .finish_non_exhaustive()
    }
}
struct ComposedPage {
    name: Option<String>,
    entries: CommandData,
    props: std::collections::HashMap<String, CommandItemProps>,
}

impl ComposedPage {
    fn new(CommandPage(page, commands): CommandPage, owner: EntityId, page_index: usize) -> Self {
        let mut entries = Vec::new();
        let mut props = std::collections::HashMap::new();
        for (index, CommandItem(mut item)) in commands.into_iter().enumerate() {
            if item.value.is_empty() {
                item.value = format!("command-{owner:?}-{page_index}-{index}");
            }
            item.in_page.clone_from(&page.value);
            let entry = CommandDataItem {
                value: item.value.clone(),
                label: item.label.clone(),
                keywords: item.keywords.clone(),
                shortcut: item.shortcut.clone(),
                disabled: item.disabled,
                items: None,
            };
            if let Some(label) = &item.group {
                if let Some(CommandEntry::Group(group)) = entries.last_mut()
                    && group.label == *label
                {
                    group.items.push(entry);
                } else {
                    entries.push(CommandEntry::Group(CommandDataGroup {
                        label: label.clone(),
                        items: vec![entry],
                        ..Default::default()
                    }));
                }
            } else {
                entries.push(CommandEntry::Item(entry));
            }
            props.insert(item.value.clone(), item);
        }
        Self {
            name: page.value,
            entries,
            props,
        }
    }
}

impl CommandOptions {
    fn search_options(&self) -> search::SearchOptions<String> {
        let mut score: Option<Rc<search::Filter<String>>> = None;
        let filter = match self.filter.as_ref() {
            None | Some(SearchFilter::Fuzzy) => MatchMode::Fuzzy,
            Some(SearchFilter::List(ListFilter::Contains)) => MatchMode::Contains,
            Some(SearchFilter::List(ListFilter::StartsWith)) => MatchMode::StartsWith,
            Some(SearchFilter::List(ListFilter::Off)) => MatchMode::Unfiltered,
            Some(SearchFilter::List(custom)) => {
                let custom = custom.clone();
                score = Some(Rc::new(move |row, query| {
                    let item = ListItem {
                        value: row.key.clone().into(),
                        label: row.label.clone(),
                        keywords: row.keywords.iter().cloned().map(Into::into).collect(),
                        disabled: row.disabled,
                    };
                    custom.scorer(query)(&item)
                }));
                MatchMode::Fuzzy
            }
        };
        search::SearchOptions {
            filter: Some(filter),
            score,
            auto_highlight: Some(if self.auto_highlight.unwrap_or(true) {
                search::AutoHighlight::Always
            } else {
                search::AutoHighlight::None
            }),
            empty_items: self.empty_items.as_ref().map(flatten),
            looping: self.r#loop.unwrap_or(true),
            ..Default::default()
        }
    }

    fn install_handlers(
        &self,
        engine: &mut Engine,
        details: &Rc<RefCell<CommandActionDetails>>,
        cause: &Rc<std::cell::Cell<CommandValueChangeReason>>,
        pending_page: &PendingPage,
        #[cfg(debug_assertions)] id: &SharedString,
    ) {
        if let Some(action) = self.on_action.clone() {
            let details = details.clone();
            engine.set_action(move |key| action(&key, &details.borrow()));
        }
        #[cfg(debug_assertions)]
        let field = |key, controlled| diagnostics::Field {
            id: id.clone(),
            key,
            debug: self.debug,
            controlled,
        };
        engine.set_proposals(search::CommandProposals {
            shortcut: Box::new({
                let cause = cause.clone();
                move || cause.set(CommandValueChangeReason::Shortcut)
            }),
            query: Box::new({
                let cause = cause.clone();
                let details = details.clone();
                let notify = self.on_query_change.clone();
                #[cfg(debug_assertions)]
                let diagnostic = field("query", self.query.is_some());
                move |query, composing, from_editor| {
                    let current = details.borrow().clone();
                    let reason = if from_editor {
                        CommandQueryChangeReason::InputChange
                    } else {
                        cause.get().query_reason()
                    };
                    #[cfg(debug_assertions)]
                    let report = diagnostic
                        .proposal(reason.into(), current.source, || serde_json::json!(query));
                    let canceled = notify.as_ref().is_some_and(|notify| {
                        TextChangeDetails::dispatch(
                            EventDetails {
                                reason,
                                event: current.event,
                                source: current.source,
                            },
                            composing,
                            |details| notify(query, details),
                        )
                    });
                    #[cfg(debug_assertions)]
                    report(canceled);
                    !canceled
                }
            }),
            pages: Box::new({
                let cause = cause.clone();
                let details = details.clone();
                let notify = self.on_pages_change.clone();
                let pending = pending_page.clone();
                let controlled = self.pages.is_some();
                #[cfg(debug_assertions)]
                let diagnostic = field("pages", self.pages.is_some());
                move |pages| {
                    let current = details.borrow().clone();
                    let reason = cause.get().pages_reason();
                    #[cfg(debug_assertions)]
                    let report = diagnostic
                        .proposal(reason.into(), current.source, || serde_json::json!(pages));
                    let canceled = notify.as_ref().is_some_and(|notify| {
                        dispatch(
                            pages,
                            EventDetails {
                                reason,
                                event: current.event,
                                source: current.source,
                            },
                            |pages, details| notify(pages, details),
                        )
                    });
                    #[cfg(debug_assertions)]
                    report(canceled);
                    if controlled && !canceled {
                        pending.set(Some(PageRequest {
                            path: pages.to_vec(),
                            reason,
                            details: details.borrow().clone(),
                        }));
                    }
                    !canceled
                }
            }),
            highlight: Box::new({
                let cause = cause.clone();
                let details = details.clone();
                let notify = self.on_value_change.clone();
                #[cfg(debug_assertions)]
                let diagnostic = field("value", self.value.is_some());
                move |key, index| {
                    let current = details.borrow().clone();
                    let mut details = CommandValueChangeDetails {
                        index,
                        reason: cause.get(),
                        event: current.event,
                        source: current.source,
                        canceled: false,
                    };
                    #[cfg(debug_assertions)]
                    let report = diagnostic
                        .proposal(details.reason, current.source, || serde_json::json!(key));
                    if let Some(notify) = &notify {
                        with_source(current.source, || {
                            notify(key.map(String::as_str), &mut details)
                        });
                    }
                    #[cfg(debug_assertions)]
                    report(details.canceled());
                    !details.canceled()
                }
            }),
        });
    }
}

impl Command {
    /// Create a palette from application data.
    pub fn new(
        label: impl Into<SharedString>,
        options: CommandOptions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        #[cfg(debug_assertions)]
        let id: SharedString = format!("command-{:?}", cx.entity_id()).into();
        #[cfg(debug_assertions)]
        options.instance(&id, "create");
        let label = label.into();
        let details = Rc::new(RefCell::new(CommandActionDetails {
            event: None,
            source: ChangeSource::Programmatic,
        }));
        let cause = Rc::new(std::cell::Cell::new(CommandValueChangeReason::InputChange));
        let pending_page = PendingPage::default();
        let engine = cx.new(|cx| {
            let mut engine = Engine::new(
                label.clone(),
                flatten(&options.items),
                search::CommandOptions {
                    query: options
                        .query
                        .clone()
                        .unwrap_or_else(|| options.default_query.clone()),
                    pages: Vec::new(),
                    search: options.search_options(),
                },
                window,
                cx,
            );
            engine.sync_pages(
                options.pages.as_deref().unwrap_or(&options.default_pages),
                cx,
            );
            engine.controlled_pages = options.pages.is_some();
            engine.set_status(options.status, options.on_load_more.is_some(), cx);
            if let Some(query) = options.query.clone() {
                engine.set_controlled_query(query, cx);
            }
            if let Some(value) = options.value.clone() {
                engine.set_controlled_highlight(value, cx);
            } else if let Some(value) = options.default_value.clone() {
                engine.highlighted = value;
            }
            options.install_handlers(
                &mut engine,
                &details,
                &cause,
                &pending_page,
                #[cfg(debug_assertions)]
                &id,
            );
            engine
        });
        let observe = cx.observe(&engine, |this, engine, cx| {
            this.sync_agent(engine.read(cx));
            cx.notify();
        });
        let listen = cx.subscribe(
            &engine,
            |this, e, event: &SearchEvent<String>, cx| match event {
                SearchEvent::QueryChanged(query) if query == e.read(cx).query() => {
                    this.agent_query.clone_from(query);
                }
                SearchEvent::PagesChanged(pages) if pages == e.read(cx).pages() => {
                    this.agent_pages.clone_from(pages);
                }
                SearchEvent::HighlightChanged(key) => {
                    if key.as_ref().is_some_and(|key| {
                        e.read(cx)
                            .visible()
                            .last()
                            .is_some_and(|row| &row.key == key)
                    }) {
                        this.request_more();
                    }
                }
                SearchEvent::LoadMore => this.request_more(),
                _ => {}
            },
        );
        if let Some(controller) = &options.controller {
            controller.0.replace(Some(cx.weak_entity()));
        }
        let focus = engine.read(cx).focus.clone();
        let enter = cx.on_focus_in(&focus, window, |command, window, _| {
            let source = crate::kernel::source_of(None, window);
            command.modality = Some(if crate::kernel::pointer_modality(source, None) {
                ChangeSource::Mouse
            } else {
                ChangeSource::Keyboard
            });
        });
        let leave = cx.on_focus_out(&focus, window, |command, _, _, _| {
            command.modality = None;
            command.pointer_position = None;
        });
        Self {
            label,
            #[cfg(debug_assertions)]
            id,
            agent_query: engine.read(cx).query().to_owned(),
            agent_pages: engine.read(cx).pages().to_vec(),
            agent_highlight: engine.read(cx).highlighted().cloned(),
            engine,
            options,
            composed: Rc::default(),
            input: CommandInput::default(),
            list: CommandList::default(),
            separator: Rc::new(div),
            empty: CommandEmpty::default(),
            status: CommandStatus::default(),
            item: None,
            details,
            cause,
            pending_page,
            modality: None,
            pointer_position: None,
            requested_more: false,
            virtual_height: None,
            virtual_scroll: UniformListScrollHandle::new(),
            revealed: None,
            _subscriptions: vec![observe, listen, enter, leave],
        }
    }
    /// Choose the editor host.
    #[must_use]
    pub fn input(mut self, input: CommandInput) -> Self {
        self.input = input;
        self
    }
    /// Choose a list host, including its sizing and layout.
    #[must_use]
    pub fn list(mut self, list: CommandList) -> Self {
        self.list = list;
        self
    }
    /// Supply the appearance of separators retained in the filtered data.
    #[must_use]
    pub fn separator(mut self, render: impl Fn() -> Div + 'static) -> Self {
        self.separator = Rc::new(render);
        self
    }
    /// Supply the result message.
    #[must_use]
    pub fn empty(mut self, empty: CommandEmpty) -> Self {
        self.empty = empty;
        self
    }
    /// Supply the live status.
    #[must_use]
    pub fn status(mut self, status: CommandStatus) -> Self {
        self.status = status;
        self
    }
    /// Supply application-owned row contents.
    #[must_use]
    pub fn item<E: IntoElement>(
        mut self,
        render: impl Fn(&CommandItemProps, &CommandItemState) -> E + 'static,
    ) -> Self {
        self.item = Some(Rc::new(move |p, s| render(p, s).into_any_element()));
        self
    }
    /// Keep authored commands registered by page name. A destination can be
    /// shared by several commands or opened directly through the controller.
    #[must_use]
    pub fn compose(mut self, pages: Vec<CommandPage>, cx: &mut Context<Self>) -> Self {
        let pages: Rc<Vec<_>> = Rc::new(
            pages
                .into_iter()
                .enumerate()
                .map(|(index, page)| ComposedPage::new(page, cx.entity_id(), index))
                .collect(),
        );
        let rows = pages
            .iter()
            .map(|page| (page.name.clone(), flatten(&page.entries)))
            .collect();
        let details = self.details.clone();
        self.composed = pages.clone();
        self.engine.update(cx, |engine, cx| {
            engine.set_composed(rows, self.options.default_value.is_none(), cx);
            engine.set_select_listener(move |event| {
                let props = pages
                    .iter()
                    .find(|page| page.name.as_ref() == event.in_page)?
                    .props
                    .get(event.key())?;
                event.target.clone_from(&props.page);
                let select = props.on_select.as_ref()?;
                let mut selection = CommandSelectEvent { prevented: false };
                let work = select(&mut selection, &details.borrow());
                if selection.default_prevented() {
                    event.prevent_default();
                }
                work
            });
        });
        let engine = self.engine.clone();
        self.sync_agent(engine.read(cx));
        self
    }

    fn composed_page(&self, pages: &[String]) -> Option<&ComposedPage> {
        self.composed
            .iter()
            .find(|page| page.name.as_ref() == pages.last())
    }

    fn entries(&self, pages: &[String], empty: bool) -> Option<&CommandData> {
        if empty && let Some(items) = &self.options.empty_items {
            return Some(items);
        }
        self.composed_page(pages)
            .map(|page| &page.entries)
            .or_else(|| page_items(Some(&self.options.items), pages))
    }
    /// Render only the visible commands in a fixed-height viewport.
    /// Give each item the same height. Grouped commands use their normal layout.
    #[must_use]
    pub fn virtualized(mut self, height: Pixels) -> Self {
        self.virtual_height = Some(height);
        self
    }

    /// Update the accessible name shared by the search field and its results.
    pub fn set_label(&mut self, label: impl Into<SharedString>, cx: &mut Context<Self>) {
        let label = label.into();
        if self.label != label {
            self.label = label.clone();
            let input = self.engine.read(cx).input.clone();
            input.update(cx, |input, cx| input.set_label(label, cx));
            cx.notify();
        }
    }

    /// Replace asynchronous results while retaining the active command if possible.
    pub fn set_items(
        &mut self,
        items: CommandData,
        status: AsyncOptionsStatus,
        cx: &mut Context<Self>,
    ) {
        self.requested_more = false;
        self.options.status = status;
        self.options.items = items;
        let rows = flatten(&self.options.items);
        self.input_event(None);
        self.cause.set(CommandValueChangeReason::ItemRemoved);
        self.engine.update(cx, |engine, cx| {
            engine.set_status(status, self.options.on_load_more.is_some(), cx);
            engine.set_items(rows, cx);
        });
        cx.notify();
    }
    /// Apply a complete option set to this palette. Omitted controlled fields
    /// keep their current values. Defaults apply only at construction.
    #[doc(alias = "setOptions")]
    pub fn set_options(&mut self, options: CommandOptions, cx: &mut Context<Self>) {
        let owner = cx.weak_entity();
        if let Some(old) = &self.options.controller {
            old.0.borrow_mut().take_if(|current| *current == owner);
        }
        if let Some(next) = &options.controller {
            next.0.replace(Some(owner));
        }
        self.requested_more = false;
        self.input_event(None);
        if options
            .pages
            .as_deref()
            .is_none_or(|pages| pages == self.engine.read(cx).pages())
            && options
                .query
                .as_deref()
                .is_none_or(|text| text == self.engine.read(cx).query())
        {
            self.cause.set(CommandValueChangeReason::ItemRemoved);
        }
        self.page_cause(options.pages.as_deref(), cx);
        self.options = options;
        self.engine.update(cx, |engine, cx| {
            engine.configure(
                flatten(&self.options.items),
                self.options.search_options(),
                self.options.status,
                self.options.on_load_more.is_some(),
            );
            self.options.install_handlers(
                engine,
                &self.details,
                &self.cause,
                &self.pending_page,
                #[cfg(debug_assertions)]
                &self.id,
            );
            engine.apply_owner(
                self.options.pages.as_deref(),
                self.options.query.as_deref(),
                self.options.value.clone(),
                true,
                cx,
            );
        });
    }

    // An owner may acknowledge a page after another action has changed the
    // current input event. Keep the reason attached to the requested path.
    fn page_cause(&self, pages: Option<&[String]>, cx: &App) {
        let Some(pages) = pages else {
            self.pending_page.take();
            return;
        };
        if pages == self.engine.read(cx).pages() {
            return;
        }
        if let Some(request) = self
            .pending_page
            .take()
            .filter(|request| request.path == pages)
        {
            self.cause.set(request.reason.into());
            self.details.replace(request.details);
        } else {
            self.input_event(None);
        }
    }

    /// Apply owner values without replaying their proposals. A newly accepted
    /// page can request its own best match.
    pub fn sync(
        &mut self,
        value: Option<String>,
        query: String,
        pages: Vec<String>,
        cx: &mut Context<Self>,
    ) {
        self.page_cause(self.options.pages.as_ref().map(|_| pages.as_slice()), cx);
        if let Some(owner) = &mut self.options.pages {
            *owner = pages;
        }
        if let Some(owner) = &mut self.options.query {
            *owner = query;
        }
        if let Some(owner) = &mut self.options.value {
            *owner = value;
        }
        self.engine.update(cx, |engine, cx| {
            engine.apply_owner(
                self.options.pages.as_deref(),
                self.options.query.as_deref(),
                self.options.value.clone(),
                false,
                cx,
            );
        });
    }
    fn request_more(&mut self) {
        if !self.requested_more
            && self.options.status != AsyncOptionsStatus::Loading
            && let Some(load) = &self.options.on_load_more
        {
            self.requested_more = true;
            load();
        }
    }
    fn sync_agent(&mut self, engine: &Engine) {
        engine.query().clone_into(&mut self.agent_query);
        engine.pages().clone_into(&mut self.agent_pages);
        self.agent_highlight = engine.highlighted().cloned();
    }

    fn agent_items(&self) -> impl Iterator<Item = &CommandDataItem> {
        self.entries(
            &self.agent_pages,
            self.agent_query.trim().is_empty() && self.agent_pages.is_empty(),
        )
        .into_iter()
        .flat_map(|page| commands(page).map(|(item, _)| item))
    }

    fn input_event(&self, event: Option<InputEvent>) {
        self.cause.set(match &event {
            None => CommandValueChangeReason::Imperative,
            Some(InputEvent::Key(event)) => {
                let mods = event.keystroke.modifiers;
                match event.keystroke.key.as_str() {
                    "escape" => CommandValueChangeReason::EscapeKey,

                    "enter" => CommandValueChangeReason::ItemPress,
                    "up" | "down" | "home" | "end" | "pageup" | "pagedown" => {
                        CommandValueChangeReason::ListNavigation
                    }
                    _ if mods.platform || mods.control || mods.alt => {
                        CommandValueChangeReason::Shortcut
                    }
                    _ => CommandValueChangeReason::InputChange,
                }
            }
            _ => CommandValueChangeReason::ItemPress,
        });
        self.details.replace(CommandActionDetails {
            source: ChangeReason::InputChange
                .source(event.as_ref().map(InputEvent::source), Default::default()),
            event,
        });
    }
}
impl Focusable for Command {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.engine.read(cx).focus_handle(cx)
    }
}

fn live_region(id: &'static str, host: Div) -> AnyElement {
    host.id(id)
        .role(Role::Status)
        .a11y_synthetic_children(|tree| {
            let node = tree.parent_node();
            node.set_live(gpui::accesskit::Live::Polite);
            node.set_live_atomic();
        })
        .into_any_element()
}

impl Render for Command {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.bind_shortcuts(window, cx);
        let engine = self.engine.read(cx);
        let page = engine.pages().last().cloned();
        let input_state = CommandInputState { page: page.clone() };
        if let Some(prompt) = &self.input.placeholder {
            let text = prompt(&input_state);
            if engine.input.read(cx).placeholder() != text.as_ref() {
                engine
                    .input
                    .clone()
                    .update(cx, |editor, cx| editor.set_placeholder(text, cx));
            }
        }
        let engine = self.engine.read(cx);
        let rows = engine.visible();
        let count = rows.len();
        let platform = ShortcutPlatform::current(cx);
        let loading = self.options.status == AsyncOptionsStatus::Loading;
        let level = self.entries(engine.pages(), engine.showing_empty_items());
        let composed = self
            .composed_page(engine.pages())
            .filter(|_| !engine.showing_empty_items());
        let state = CommandListState {
            items: displayed_entries(level.map_or(&[], Vec::as_slice), &rows, engine.filtering()),
            status: self.options.status,
        };
        let input = self.input.render.as_ref().map_or_else(
            || engine.input.clone().into_any_element(),
            |render| render(&input_state, engine.input.clone()),
        );
        let list = self
            .list
            .0
            .as_ref()
            .map_or_else(div, |render| render(&state));
        let mut list = list
            .id("command-list")
            .role(Role::ListBox)
            .when(loading, |list| {
                list.a11y_synthetic_children(|tree| tree.parent_node().set_busy())
            })
            .when(!self.label.is_empty(), |list| {
                list.aria_label(self.label.clone())
            });
        let virtual_height = self.virtual_height.filter(|_| {
            count > 0
                && state
                    .items
                    .iter()
                    .all(|entry| matches!(entry, CommandEntry::Item(_)))
        });
        let mut reveal = None;
        let mut items = Vec::with_capacity(count);
        let mut sections = Vec::new();
        let mut separator = false;
        for entry in state.items {
            let (group, single, children) = match entry {
                CommandEntry::Separator => {
                    separator = true;
                    continue;
                }
                CommandEntry::Group(group) => (Some(group.label), None, group.items),
                CommandEntry::Item(item) => (None, Some(item), Vec::new()),
            };
            let start = items.len();
            for data in single.into_iter().chain(children) {
                let index = items.len();
                let key = &data.value;
                let pending = engine.is_pending(key);
                let state = CommandItemState {
                    highlighted: engine.highlighted() == Some(key),
                    disabled: data.disabled || pending,
                    pending,
                    error: engine
                        .action_error()
                        .filter(|(k, _)| *k == key)
                        .map(|(_, e)| e.to_string().into()),
                };
                if state.highlighted {
                    reveal = Some((index, key.clone()));
                }
                let props = if let Some(authored) = composed.and_then(|page| page.props.get(key)) {
                    CommandItemProps {
                        index: Some(index),
                        ..authored.clone()
                    }
                } else {
                    CommandItemProps {
                        value: key.clone(),
                        label: data.label.clone(),
                        keywords: data.keywords.clone(),
                        disabled: data.disabled,
                        shortcut: data.shortcut.clone(),
                        group: group.clone(),
                        in_page: page.clone(),
                        page: data.items.as_ref().map(|_| key.clone()),
                        index: Some(index),
                        data: Some(data),
                        on_select: None,
                    }
                };
                items.push((props, state));
            }
            if virtual_height.is_none() && items.len() > start {
                sections.push((group, start..items.len(), std::mem::take(&mut separator)));
            }
        }
        let requested = engine.reveal.take();
        let scroll = engine.scroll.clone();
        let owner = cx.weak_entity();
        let renderer = self.item.clone();
        let draw = move |index: usize| {
            let (props, state) = &items[index];
            let key = props.value.clone();
            let owner = owner.clone();
            let click = owner.clone();
            let content = renderer.as_ref().map_or_else(
                || props.label.clone().into_any_element(),
                |render| render(props, state),
            );
            let hover = key.clone();
            div()
                .when(
                    virtual_height.is_none() && requested && state.highlighted,
                    |row| {
                        let scroll = scroll.clone();
                        row.on_children_prepainted(move |children, window, cx| {
                            if let Some(bounds) = children.first() {
                                let before = scroll.offset();
                                crate::lists::reveal_scroll_row(&scroll, *bounds);
                                if scroll.offset() != before {
                                    window.defer(cx, |window, _| window.refresh());
                                }
                            }
                        })
                    },
                )
                .id(("command-row", index))
                .child(
                    div()
                        .id(("command-item", index))
                        .role(Role::ListBoxOption)
                        .aria_label(props.label.clone())
                        .aria_position_in_set(index + 1)
                        .aria_size_of_set(count)
                        .when_some(
                            props
                                .shortcut
                                .as_deref()
                                .filter(|keys| !keys.trim().is_empty()),
                            |row, keys| {
                                row.aria_keyshortcuts(crate::platform::aria_keyshortcuts(
                                    keys, platform,
                                ))
                            },
                        )
                        .aria_selected(state.highlighted)
                        .when(state.disabled, |row| {
                            let pending = state.pending;
                            row.a11y_synthetic_children(move |tree| {
                                let option = tree.parent_node();
                                option.set_disabled();
                                if pending {
                                    option.set_busy();
                                }
                            })
                        })
                        .when(state.highlighted, |d| d.aria_active_descendant())
                        .when(!state.disabled, |d| {
                            d.on_mouse_move(move |event, _, cx| {
                                let _ = owner.update(cx, |this, cx| {
                                    this.details.replace(CommandActionDetails {
                                        source: ChangeSource::Mouse,
                                        event: Some(InputEvent::MouseMove(event.clone())),
                                    });
                                    this.cause.set(CommandValueChangeReason::ItemHover);
                                    this.engine.update(cx, |engine, cx| {
                                        engine.highlight(Some(hover.clone()), cx)
                                    });
                                });
                            })
                            .on_click(
                                move |event: &ClickEvent, w, cx| {
                                    let _ = click.update(cx, |this, cx| {
                                        this.input_event(Some(InputEvent::Click(event.clone())));
                                        this.engine
                                            .update(cx, |e, cx| e.press_command(&key, w, cx));
                                    });
                                },
                            )
                        })
                        .child(content),
                )
        };
        if let Some(height) = virtual_height {
            if self.revealed != reveal
                && let Some((index, _)) = &reveal
            {
                self.virtual_scroll
                    .scroll_to_item(*index, ScrollStrategy::Nearest);
            }
            self.revealed = reveal;
            list = list.child(
                uniform_list("command-virtual", count, move |range, _, _| {
                    range.map(&draw).collect()
                })
                .track_scroll(&self.virtual_scroll)
                .w_full()
                .h(height),
            );
        } else {
            self.revealed = None;
            list = list.overflow_y_scroll().track_scroll(&engine.scroll);
            for (label, range, separator) in sections {
                if separator {
                    list = list.child(CommandSeparator::bind((self.separator)()));
                }
                if let Some(label) = label {
                    let group = div()
                        .id(("command-group", range.start))
                        .role(Role::Group)
                        .when(!label.is_empty(), |host| {
                            host.aria_label(label.clone()).child(label)
                        })
                        .children(range.map(&draw));
                    list = list.child(group);
                } else {
                    list = list.children(range.map(&draw));
                }
            }
        }
        let empty = self.empty.0.as_ref().map(|render| {
            live_region(
                "command-empty",
                render(&CommandEmptyState {
                    empty: count == 0,
                    loading,
                    query: engine.query().to_owned().into(),
                }),
            )
        });
        let pending = engine
            .announce_pending
            .then(|| {
                self.options
                    .pending_announcement
                    .clone()
                    .unwrap_or_else(|| "Loading".into())
            })
            .filter(|text| !text.is_empty());
        let status = if let Some(render) = &self.status.0 {
            Some(live_region(
                "command-status",
                render(&CommandStatusState {
                    count,
                    loading,
                    status: self.options.status,
                }),
            ))
        } else {
            let change = ListAnnouncement::Results {
                count,
                loading,
                query: engine.query().to_owned().into(),
            };
            self.options
                .announcement
                .as_ref()
                .map_or_else(|| describe_list(&change), |say| say(&change))
                .map(|message| {
                    crate::foundation::forms::announcement("command-status", message)
                        .into_any_element()
                })
        };
        div()
            .id("command")
            .track_focus(&engine.focus)
            .capture_any_mouse_down(cx.listener(|this, _, _, _| {
                if this.modality.is_some() {
                    this.modality = Some(ChangeSource::Mouse);
                }
            }))
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, _| {
                if this.modality.is_some()
                    && crate::kernel::pointer_moved(
                        this.pointer_position.replace(event.position),
                        event.position,
                    )
                {
                    this.modality = Some(ChangeSource::Mouse);
                }
            }))
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, w, cx| {
                let stroke = &event.keystroke;
                if this.modality.is_some() && crate::kernel::modality_key(stroke) {
                    this.modality = Some(ChangeSource::Keyboard);
                }
                this.input_event(Some(InputEvent::Key(event.clone())));
                if event.keystroke.key == "backspace" {
                    this.cause.set(if this.engine.read(cx).query().is_empty() {
                        CommandValueChangeReason::Back
                    } else {
                        CommandValueChangeReason::InputChange
                    });
                }
                this.engine.update(cx, |e, cx| e.key_down(event, w, cx));
            }))
            .child(input)
            .children(status)
            .children(empty)
            .child(list)
            .children(
                pending.map(|text| crate::foundation::forms::announcement("command-pending", text)),
            )
    }
}

/// A weak connection to a palette.
#[derive(Debug, Clone, Default)]
pub struct CommandController(Rc<RefCell<Option<WeakEntity<Command>>>>);
/// Create a controller for use inside or outside the palette.
#[must_use]
#[doc(alias = "createCommandController")]
pub fn create_command_controller() -> CommandController {
    CommandController::default()
}
/// API for a mounted palette.
#[derive(Debug, Clone)]
pub struct CommandApi(WeakEntity<Command>);
impl CommandApi {
    /// Bind an existing palette.
    #[must_use]
    pub fn new(command: &Entity<Command>) -> Self {
        Self(command.downgrade())
    }
    /// Stable native identity.
    #[must_use]
    pub fn id(&self) -> EntityId {
        self.0.entity_id()
    }
    fn root(&self) -> Option<Entity<Command>> {
        self.0.upgrade()
    }
}
impl CommandController {
    fn root(&self) -> Option<Entity<Command>> {
        self.0.borrow().as_ref()?.upgrade()
    }
}
macro_rules! methods {
    ($ty:ty) => {
        impl $ty {
            fn engine(&self, cx: &App) -> Option<Entity<Engine>> {
                let root = self.root()?;
                Some(root.read(cx).engine.clone())
            }
            fn write_target(
                &self,
                reason: CommandValueChangeReason,
                event: Option<InputEvent>,
                cx: &App,
            ) -> Option<Entity<Engine>> {
                let root = self.root()?;
                let command = root.read(cx);
                command.cause.set(reason);
                let change = if reason == CommandValueChangeReason::Imperative {
                    ChangeReason::Imperative
                } else {
                    ChangeReason::InputChange
                };
                let source =
                    change.source(event.as_ref().map(InputEvent::source), Default::default());
                command
                    .details
                    .replace(CommandActionDetails { event, source });
                Some(command.engine.clone())
            }
            /// Read the highlighted value.
            #[must_use]
            #[doc(alias = "getValue")]
            pub fn get_value(&self, cx: &App) -> Option<String> {
                self.engine(cx)?.read(cx).highlighted().cloned()
            }
            /// Highlight a command or clear the highlight.
            #[doc(alias = "setValue")]
            pub fn set_value(
                &self,
                key: Option<String>,
                options: CommandChangeOptions<CommandValueChangeReason>,
                cx: &mut App,
            ) -> bool {
                let reason = options
                    .reason
                    .unwrap_or(CommandValueChangeReason::Imperative);
                self.write_target(reason, options.event, cx)
                    .is_some_and(|e| e.update(cx, |e, cx| e.highlight(key, cx)))
            }
            /// Read the current search text.
            #[must_use]
            #[doc(alias = "getQuery")]
            pub fn get_query(&self, cx: &App) -> String {
                self.engine(cx)
                    .map(|e| e.read(cx).query().to_owned())
                    .unwrap_or_default()
            }
            /// Update the search and reconcile the highlight.
            #[doc(alias = "setQuery")]
            pub fn set_query(
                &self,
                text: impl Into<String>,
                options: CommandChangeOptions<CommandQueryChangeReason>,
                cx: &mut App,
            ) -> bool {
                let reason = options
                    .reason
                    .unwrap_or(CommandQueryChangeReason::Imperative);
                self.write_target(reason.into(), options.event, cx)
                    .is_some_and(|e| e.update(cx, |e, cx| e.request_query(text.into(), cx)))
            }
            /// Read the stack of page keys.
            #[must_use]
            #[doc(alias = "getPages")]
            pub fn get_pages(&self, cx: &App) -> Vec<String> {
                self.engine(cx)
                    .map(|e| e.read(cx).pages().to_vec())
                    .unwrap_or_default()
            }
            /// Replace the page path, allowing the application to supply its data later.
            #[doc(alias = "setPages")]
            pub fn set_pages(
                &self,
                pages: &[String],
                options: CommandChangeOptions<CommandPagesChangeReason>,
                cx: &mut App,
            ) -> bool {
                let reason = options
                    .reason
                    .unwrap_or(CommandPagesChangeReason::Imperative);
                self.write_target(reason.into(), options.event, cx)
                    .is_some_and(|e| e.update(cx, |e, cx| e.replace_pages(pages, cx)))
            }
            /// Open a child page.
            pub fn push(
                &self,
                page: impl Into<String>,
                options: CommandChangeOptions<CommandPagesChangeReason>,
                cx: &mut App,
            ) -> bool {
                let reason = options
                    .reason
                    .unwrap_or(CommandPagesChangeReason::Imperative);
                self.write_target(reason.into(), options.event, cx)
                    .is_some_and(|e| e.update(cx, |e, cx| e.push_page(page.into(), cx)))
            }
            /// Return to the previous page.
            pub fn pop(
                &self,
                options: CommandChangeOptions<CommandPagesChangeReason>,
                cx: &mut App,
            ) -> bool {
                let reason = options
                    .reason
                    .unwrap_or(CommandPagesChangeReason::Imperative);
                self.write_target(reason.into(), options.event, cx)
                    .is_some_and(|e| e.update(cx, Engine::pop_page))
            }
            /// Run a command even when filtered out. With no key, run the highlight.
            pub fn run(&self, key: Option<&str>, cx: &mut App) {
                if let Some(engine) =
                    self.write_target(CommandValueChangeReason::ItemPress, None, cx)
                {
                    engine.update(cx, |engine, cx| {
                        if let Some(key) = key
                            .map(str::to_owned)
                            .or_else(|| engine.highlighted().cloned())
                        {
                            engine.run(&key, cx);
                        }
                    });
                }
            }
            /// Move focus to the editor.
            pub fn focus(&self, window: &mut Window, cx: &mut App) {
                if let Some(e) = self.engine(cx) {
                    e.read(cx).focus_handle(cx).focus(window, cx);
                }
            }
        }
    };
}
methods!(CommandApi);
methods!(CommandController);
/// Adapter metadata.
#[derive(Debug)]
pub struct CommandPrimitive;
impl CommandPrimitive {
    /// Slot names.
    #[must_use]
    pub const fn slots() -> [&'static str; 13] {
        [
            "root",
            "input",
            "list",
            "item",
            "item-text",
            "item-icon",
            "page",
            "group",
            "group-label",
            "shortcut",
            "separator",
            "empty",
            "status",
        ]
    }
}

impl crate::agent::Control for Command {
    fn name(&self) -> (&str, &str) {
        ("command", &self.label)
    }
    fn inspect(&self) -> crate::agent::State {
        use serde_json::json;
        let mut state = crate::agent::State {
            value: json!(self.agent_highlight),
            actions: vec!["run", "setValue", "setQuery", "setPages"],
            ..Default::default()
        };
        let mut disabled = Vec::new();
        let mut choices = Vec::new();
        for item in self.agent_items() {
            if item.disabled {
                disabled.push(&item.value);
            }
            choices.push((json!(item.value), item.label.to_string()));
            state.items.push(item.label.to_string());
        }
        state.choice_labels = Some(choices);
        state
            .properties
            .insert("disabledItems".into(), json!(disabled));
        state
            .properties
            .insert("highlighted".into(), json!(self.agent_highlight));
        state
            .properties
            .insert("query".into(), json!(self.agent_query));
        state
            .properties
            .insert("pages".into(), json!(self.agent_pages));
        state
    }
    fn apply(
        &mut self,
        action: &str,
        args: &[serde_json::Value],
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        use serde_json::Value;
        let engine = self.engine.clone();
        if engine.read(cx).input.read(cx).is_composing() {
            return Err("Finish composing before running a command".into());
        }
        self.sync_agent(engine.read(cx));
        self.input_event(None);
        let accepted = match (action, args) {
            ("setQuery", [Value::String(query)]) => engine.update(cx, |engine, cx| {
                engine.query() == query || engine.request_query(query.clone(), cx)
            }),
            ("setValue", [value]) if value.is_string() || value.is_null() => {
                let key = value.as_str().map(str::to_owned);
                engine.update(cx, |engine, cx| {
                    engine.highlighted() == key.as_ref() || engine.highlight(key, cx)
                })
            }
            ("setPages", [Value::Array(path)]) => {
                let pages = path
                    .iter()
                    .map(|key| key.as_str().map(str::to_owned))
                    .collect::<Option<Vec<_>>>()
                    .ok_or("Expected a list of command page names")?;
                engine.update(cx, |engine, cx| {
                    engine.pages() == pages || engine.replace_pages(&pages, cx)
                })
            }
            ("run", [] | [Value::String(_)]) => {
                let key = if let Some(target) = args.first().and_then(Value::as_str) {
                    if let Some(item) = self.agent_items().find(|item| item.value == target) {
                        item.value.clone()
                    } else {
                        let needle = crate::fold(target);
                        let mut choices = self
                            .agent_items()
                            .filter(|item| crate::fold(&item.label) == needle);
                        let item = choices.next().ok_or("Unknown command")?;
                        if choices.next().is_some() {
                            return Err("Ambiguous command label".into());
                        }
                        item.value.clone()
                    }
                } else {
                    engine
                        .read(cx)
                        .highlighted()
                        .cloned()
                        .ok_or("No highlighted command")?
                };
                // Controllers can run hidden data commands. Agent actions must
                // stay within the results whose item marks are on this page.
                if !engine.read(cx).visible().iter().any(|row| row.key == key) {
                    return Err(
                        "Show this command with setQuery or setPages before running it".into(),
                    );
                }
                engine.update(cx, |e, cx| e.run(&key, cx))
            }
            _ => return Err("Invalid command action".into()),
        };
        self.sync_agent(engine.read(cx));
        accepted
            .then_some(())
            .ok_or_else(|| "Command item is unavailable".into())
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "command")))]
mod composed_tests;
#[cfg(all(test, any(not(sdk_focus), sdk_focus = "command")))]
mod delivery_tests;
#[cfg(all(test, any(not(sdk_focus), sdk_focus = "command")))]
mod list_tests;
#[cfg(all(test, any(not(sdk_focus), sdk_focus = "command")))]
mod live_options;
#[cfg(all(test, any(not(sdk_focus), sdk_focus = "command")))]
mod pending_tests;
#[cfg(all(test, any(not(sdk_focus), sdk_focus = "command")))]
mod projections;
#[cfg(all(test, any(not(sdk_focus), sdk_focus = "command")))]
mod window_tests;

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "command")))]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;
    #[gpui::test]
    fn composed_command_tracks_selection_work_even_when_it_cancels_the_default(
        cx: &mut TestAppContext,
    ) {
        for cancel in [true, false] {
            let control = create_command_controller();
            let actions = Rc::new(std::cell::Cell::new(0));
            let (finish, selection) = futures_channel::oneshot::channel();
            let selection = RefCell::new(Some(selection));
            let (finish_action, action) = futures_channel::oneshot::channel();
            let action = RefCell::new(Some(action));
            let (_, cx) = cx.add_window_view(|window, cx| {
                let calls = actions.clone();
                Command::new(
                    "Run",
                    CommandOptions {
                        controller: Some(control.clone()),
                        on_action: Some(Rc::new(move |key, _| {
                            assert_eq!(key, "profile");
                            calls.set(calls.get() + 1);
                            let action = action.borrow_mut().take().unwrap();
                            Box::pin(async move { action.await.unwrap() })
                        })),
                        ..Default::default()
                    },
                    window,
                    cx,
                )
                .compose(
                    vec![CommandPage(
                        Default::default(),
                        vec![CommandItem(CommandItemProps {
                            value: "profile".into(),
                            label: "Profile".into(),
                            on_select: Some(Rc::new(move |event, details| {
                                assert_eq!(details.source, ChangeSource::Programmatic);
                                assert!(details.event.is_none());
                                assert!(!event.default_prevented());
                                if cancel {
                                    event.prevent_default();
                                    assert!(event.default_prevented());
                                }
                                let task = selection.borrow_mut().take().unwrap();
                                Some(Box::pin(async move { task.await.unwrap() }))
                            })),
                            ..Default::default()
                        })],
                    )],
                    cx,
                )
            });
            let key = "profile".to_string();
            let engine = cx.update(|_, cx| {
                control.run(Some(&key), cx);
                control.run(Some(&key), cx);
                control.engine(cx).unwrap()
            });
            assert_eq!(actions.get(), usize::from(!cancel));
            if !cancel {
                finish_action.send(Ok(())).unwrap();
                crate::testing::settle(cx);
            }
            cx.update(|_, cx| assert!(engine.read(cx).is_pending(&key)));
            finish.send(Err("offline".into())).unwrap();
            crate::testing::settle(cx);
            cx.update(|_, cx| {
                assert!(!engine.read(cx).is_pending(&key));
                assert_eq!(engine.read(cx).action_error(), Some((&key, "offline")));
            });
        }
    }

    #[cfg(debug_assertions)]
    #[gpui::test]
    fn command_tracks_focused_keyboard_and_pointer_modality(cx: &mut TestAppContext) {
        let controller = create_command_controller();
        let actions = Rc::new(RefCell::new(Vec::new()));
        let called = actions.clone();
        let mut page = crate::testing::mount(cx, |window, cx| {
            Command::new(
                "Search",
                CommandOptions {
                    controller: Some(controller.clone()),
                    items: ["Calendar", "Emoji"]
                        .into_iter()
                        .map(|label| {
                            CommandEntry::Item(CommandDataItem {
                                value: label.to_ascii_lowercase(),
                                label: label.into(),
                                ..Default::default()
                            })
                        })
                        .collect(),
                    on_action: Some(Rc::new(move |key, details| {
                        called.borrow_mut().push((key.to_owned(), details.source));
                        Box::pin(async { Ok(()) })
                    })),
                    ..Default::default()
                },
                window,
                cx,
            )
            .item(|props, _| {
                let selector = props.value.clone();
                div()
                    .h(px(28.))
                    .debug_selector(move || selector.clone())
                    .child(props.label.clone())
            })
        });
        page.context().update(|window, _| window.activate_window());
        page.settle();
        page.read(|_, window, _| assert!(window.is_window_active()));
        assert_eq!(page.read(|command, _, _| command.modality), None);
        page.keys("tab");
        page.read(|command, window, cx| {
            assert!(command.focus_handle(cx).contains_focused(window, cx));
            assert_eq!(command.modality, Some(ChangeSource::Keyboard));
        });
        let emoji = page.context().debug_bounds("emoji").unwrap().center();
        page.context()
            .simulate_mouse_move(emoji, None, Modifiers::default());
        page.read(|command, _, _| assert_eq!(command.modality, Some(ChangeSource::Keyboard)));
        page.context().simulate_mouse_move(
            point(emoji.x + px(4.), emoji.y),
            None,
            Modifiers::default(),
        );
        page.read(|command, _, cx| {
            assert_eq!(command.modality, Some(ChangeSource::Mouse));
            assert_eq!(controller.get_value(cx).as_deref(), Some("emoji"));
        });
        page.keys("up");
        page.read(|command, _, cx| {
            assert_eq!(command.modality, Some(ChangeSource::Keyboard));
            assert_eq!(controller.get_value(cx).as_deref(), Some("calendar"));
        });
        page.click(emoji, Modifiers::default());
        page.read(|command, window, cx| {
            assert!(command.focus_handle(cx).contains_focused(window, cx));
            assert_eq!(command.modality, Some(ChangeSource::Mouse));
        });
        assert_eq!(*actions.borrow(), [("emoji".into(), ChangeSource::Mouse)]);

        page.context().update(|window, cx| window.blur(cx));
        page.settle();
        assert_eq!(page.read(|command, _, _| command.modality), None);
    }

    #[gpui::test]
    fn enter_in_empty_command_search_does_not_submit_its_enclosing_form(
        cx: &mut gpui::TestAppContext,
    ) {
        use crate::form::{Form, FormController};
        use std::cell::Cell;

        struct Host {
            command: Entity<Command>,
            form: FormController,
            submissions: Rc<Cell<usize>>,
        }

        impl Render for Host {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let form = self.form.clone();
                let submissions = self.submissions.clone();
                Form::new()
                    .controller(&self.form)
                    .on_submit(move |_, _, _| submissions.set(submissions.get() + 1))
                    .child(
                        div()
                            .on_key_down(move |event: &gpui::KeyDownEvent, window, cx| {
                                if event.keystroke.key == "enter" {
                                    form.submit(window, cx);
                                }
                            })
                            .child(self.command.clone()),
                    )
            }
        }

        let controller = create_command_controller();
        let actions = Rc::new(std::cell::Cell::new(0));
        let calls = actions.clone();
        let mut page = crate::testing::mount(cx, |window, cx| Host {
            command: cx.new(|cx| {
                Command::new(
                    "Search",
                    CommandOptions {
                        controller: Some(controller.clone()),
                        items: vec![CommandEntry::Item(CommandDataItem {
                            value: "open".into(),
                            label: "Open".into(),
                            ..Default::default()
                        })],
                        on_action: Some(Rc::new(move |_, _| {
                            calls.set(calls.get() + 1);
                            Box::pin(async { Ok(()) })
                        })),
                        ..Default::default()
                    },
                    window,
                    cx,
                )
            }),
            form: FormController::default(),
            submissions: Rc::default(),
        });
        let (form, submissions) =
            page.read(|host, _, _| (host.form.clone(), host.submissions.clone()));
        page.context()
            .update(|window, cx| controller.focus(window, cx));
        page.context().simulate_input("missing");
        page.settle();
        page.context().update(|_, cx| {
            assert_eq!(controller.get_query(cx), "missing");
            assert_eq!(controller.get_value(cx), None);
        });

        page.keys("enter");
        page.context().simulate_event(KeyDownEvent {
            keystroke: Keystroke::parse("enter").unwrap(),
            is_held: true,
            prefer_character_input: false,
        });
        page.settle();
        assert_eq!(actions.get(), 0);
        assert_eq!(submissions.get(), 0);

        page.context().update(|window, cx| form.submit(window, cx));
        page.settle();
        assert_eq!(submissions.get(), 1);
    }

    #[gpui::test]
    fn agent_runs_a_command_by_label_or_uses_the_highlighted_key(cx: &mut gpui::TestAppContext) {
        use crate::agent::Control;
        let actions = Rc::new(RefCell::new(Vec::new()));
        let calls = actions.clone();
        let (view, cx) = cx.add_window_view(|window, cx| {
            Command::new(
                "Command",
                CommandOptions {
                    items: [
                        ("open", "Open project"),
                        ("other", "open"),
                        ("save", "Save project"),
                    ]
                    .into_iter()
                    .map(|(key, label)| {
                        CommandEntry::Item(CommandDataItem {
                            value: key.to_owned(),
                            label: label.into(),
                            ..Default::default()
                        })
                    })
                    .collect(),
                    on_action: Some(Rc::new(move |key, _| {
                        calls.borrow_mut().push(key.to_owned());
                        Box::pin(async { Ok(()) })
                    })),
                    ..Default::default()
                },
                window,
                cx,
            )
        });
        use crate::{
            agent::{Access, Agent},
            page::AgentStep,
        };
        use serde_json::json;
        let agent = cx.new(|_| Agent::new(10));
        agent.update(cx, |agent, cx| {
            let target = agent.track(&view, Access::Interactive, cx);
            for key in ["save", "open"] {
                agent
                    .confirm_item(&target, json!(key), Some("Check this command".into()), cx)
                    .unwrap();
            }
            for args in [
                vec![],
                vec![json!("Save project")],
                vec![json!(["save"])],
                vec![json!([["open"]])],
                vec![json!({"value":"open"})],
            ] {
                let step = AgentStep {
                    r#ref: target.clone(),
                    action: "run".into(),
                    args,
                };
                assert!(agent.act(&[step], cx).is_err());
            }
            assert!(actions.borrow().is_empty());
        });
        view.update(cx, |command, cx| {
            assert!(
                command
                    .apply("run", &[serde_json::json!(["Open project"])], cx)
                    .is_err()
            );
            command
                .apply("run", &[serde_json::json!("Save project")], cx)
                .unwrap();
            command.apply("run", &[], cx).unwrap();
        });
        assert_eq!(*actions.borrow(), ["save", "open"]);
    }

    fn items() -> CommandData {
        vec![
            CommandEntry::Group(CommandDataGroup {
                label: "Settings".into(),
                items: vec![CommandDataItem {
                    items: Some(vec!["Billing".into(), "Profile".into()]),
                    ..CommandDataItem::new("Account")
                }],
                ..Default::default()
            }),
            "Calendar".into(),
        ]
    }
    #[test]
    fn resolves_grouped_pages_without_searching_unrelated_levels() {
        let data = items();
        assert_eq!(
            page_items(Some(&data), &["Account".into()]).unwrap().len(),
            2
        );
        assert!(page_items(Some(&data), &["Profile".into()]).is_none());
        assert!(page_items(None, &[]).is_none());
    }
    #[test]
    fn shortcuts_prefer_the_explicit_slot_keys() {
        let item = CommandItemProps {
            shortcut: Some("mod+p".into()),
            ..Default::default()
        };
        let explicit = CommandShortcutProps {
            shortcut: Some("mod+b".into()),
        };
        assert_eq!(
            CommandShortcut::state(&explicit, &item, ShortcutPlatform::Apple).text,
            format_shortcut("mod+b", ShortcutPlatform::Apple)
        );
        assert_eq!(
            CommandShortcut::state(&Default::default(), &item, ShortcutPlatform::Other).text,
            format_shortcut("mod+p", ShortcutPlatform::Other)
        );
    }
    #[gpui::test]
    fn changing_a_command_filter_reranks_the_existing_query(cx: &mut TestAppContext) {
        let controller = create_command_controller();
        let (command, cx) = cx.add_window_view(|window, cx| {
            Command::new(
                "Search",
                CommandOptions {
                    items: vec!["Downloads".into(), "New file".into(), "New folder".into()],
                    controller: Some(controller.clone()),
                    ..Default::default()
                },
                window,
                cx,
            )
        });
        cx.update(|_, cx| assert!(controller.set_query("nf", Default::default(), cx)));
        let visible = |root: &Command, cx: &App| {
            root.engine
                .read(cx)
                .visible()
                .into_iter()
                .map(|row| row.label.to_string())
                .collect::<Vec<_>>()
        };
        assert_eq!(command.read_with(cx, visible).len(), 2);
        command.update(cx, |cmd, cx| {
            cmd.set_options(
                CommandOptions {
                    filter: Some(
                        ListFilter::Custom(Rc::new(|item, query| {
                            query == "nf" && item.label == "New folder"
                        }))
                        .into(),
                    ),
                    ..cmd.options.clone()
                },
                cx,
            )
        });
        assert_eq!(command.read_with(cx, visible), ["New folder"]);
        command.update(cx, |cmd, cx| {
            cmd.set_options(
                CommandOptions {
                    filter: Some(ListFilter::Contains.into()),
                    ..cmd.options.clone()
                },
                cx,
            )
        });
        assert!(command.read_with(cx, visible).is_empty());
        cx.update(|_, cx| assert_eq!(controller.get_query(cx), "nf"));
    }

    #[gpui::test]
    fn a_mounted_command_restores_the_parent_search_and_releases_its_controller(
        cx: &mut TestAppContext,
    ) {
        let controller = create_command_controller();
        let (command, cx) = cx.add_window_view(|w, cx| {
            Command::new(
                "Search",
                CommandOptions {
                    items: items(),
                    controller: Some(controller.clone()),
                    ..Default::default()
                },
                w,
                cx,
            )
        });
        cx.update(|w, cx| controller.focus(w, cx));
        cx.simulate_input("acc");
        cx.run_until_parked();
        cx.update(|_, cx| {
            assert_eq!(controller.get_query(cx), "acc");
            controller.run(Some("Account"), cx);
            assert_eq!(controller.get_pages(cx), ["Account"]);
            assert_eq!(controller.get_query(cx), "");
            assert!(controller.pop(Default::default(), cx));
            assert_eq!(controller.get_query(cx), "acc");
            assert!(controller.set_pages(&["missing".into()], Default::default(), cx));
            assert_eq!(CommandApi::new(&command).get_query(cx), "acc");
        });
    }

    #[cfg(debug_assertions)]
    #[test]
    fn command_detects_duplicate_keys_from_distinct_items_on_one_page() {
        let key = "https://example.com/docs";
        let mut parent = CommandDataItem::new(key);
        parent.items = Some(vec![CommandDataItem::new(key).into()]);
        let mut warnings = Vec::new();
        let rows = flatten_page(
            &vec![parent.into(), CommandDataItem::new(key).into()],
            &mut |key| warnings.push(key.to_owned()),
        );
        assert_eq!(rows.len(), 2);
        assert_eq!(warnings, [key]);
    }

    #[gpui::test]
    fn command_new_query_requests_more_even_at_the_same_page_length(cx: &mut TestAppContext) {
        fn page(query: &str, count: usize) -> CommandData {
            (0..count)
                .map(|index| CommandDataItem::new(format!("{query} {index}")).into())
                .collect()
        }

        let calls = Rc::new(std::cell::Cell::new(0));
        let controller = create_command_controller();
        let (view, cx) = cx.add_window_view(|window, cx| {
            Command::new(
                "Search",
                CommandOptions {
                    items: page("the", 12),
                    controller: Some(controller.clone()),
                    on_load_more: Some(Rc::new({
                        let calls = calls.clone();
                        move || calls.set(calls.get() + 1)
                    })),
                    ..Default::default()
                },
                window,
                cx,
            )
        });
        cx.update(|window, cx| controller.focus(window, cx));
        cx.update(|_, cx| assert!(controller.set_query("the", Default::default(), cx)));
        cx.simulate_keystrokes("end");
        cx.run_until_parked();
        assert_eq!(calls.get(), 1);
        view.update(cx, |command, cx| {
            command.set_items(page("the", 22), AsyncOptionsStatus::Idle, cx);
        });
        cx.update(|_, cx| assert!(controller.set_query("for", Default::default(), cx)));
        view.update(cx, |command, cx| {
            command.set_items(page("for", 12), AsyncOptionsStatus::Idle, cx);
        });
        cx.simulate_keystrokes("end");
        cx.run_until_parked();
        assert_eq!(calls.get(), 2);
    }

    #[gpui::test]
    fn a_filtered_command_list_renders_and_reveals_only_its_window(cx: &mut TestAppContext) {
        let drawn = Rc::new(std::cell::RefCell::new(Vec::new()));
        let capture = drawn.clone();
        let control = create_command_controller();
        let (_view, cx) = cx.add_window_view(|window, cx| {
            Command::new(
                "Search",
                CommandOptions {
                    controller: Some(control.clone()),
                    items: (0..10_000)
                        .map(|i| CommandDataItem::new(format!("Command {i}")).into())
                        .collect(),
                    ..Default::default()
                },
                window,
                cx,
            )
            .virtualized(px(160.))
            .item(move |row, _| {
                capture.borrow_mut().push(row.value.clone());
                div().h(px(32.)).child(row.label.clone())
            })
        });
        cx.update(|w, cx| control.focus(w, cx));
        cx.simulate_keystrokes("end");
        cx.run_until_parked();
        assert!(drawn.borrow().len() < 300);
        assert!(drawn.borrow().iter().any(|key| key == "Command 9999"));
        drawn.borrow_mut().clear();
        cx.update(|_, cx| assert!(control.set_query("9999", Default::default(), cx)));
        cx.run_until_parked();
        assert!(drawn.borrow().iter().any(|key| key == "Command 9999"));
    }

    #[gpui::test]
    fn controlled_command_waits_for_owner_and_reports_imperative_writes(cx: &mut TestAppContext) {
        let control = create_command_controller();
        let causes = Rc::new(RefCell::new(Vec::new()));
        let events = causes.clone();
        let (view, cx) = cx.add_window_view(|w, cx| {
            Command::new(
                "Search",
                CommandOptions {
                    controller: Some(control.clone()),
                    query: Some(String::new()),
                    pages: Some(Vec::new()),
                    items: items(),
                    on_query_change: Some(Rc::new(move |query, why| {
                        events.borrow_mut().push((query.to_string(), why.reason))
                    })),
                    ..Default::default()
                },
                w,
                cx,
            )
        });
        cx.update(|_, cx| {
            assert!(control.set_query("acc", Default::default(), cx));
            assert_eq!(control.get_query(cx), "");
            assert!(control.push("Account", Default::default(), cx));
            assert!(control.get_pages(cx).is_empty());
        });
        assert_eq!(
            causes.borrow()[0],
            ("acc".into(), CommandQueryChangeReason::Imperative)
        );
        view.update(cx, |cmd, cx| {
            cmd.sync(None, "bill".into(), vec!["Account".into()], cx)
        });
        cx.update(|_, cx| {
            assert_eq!(control.get_query(cx), "bill");
            assert_eq!(control.get_pages(cx), ["Account"]);
        });
    }

    #[gpui::test]
    fn replacing_command_pages_preserves_searches_saved_by_navigation(cx: &mut TestAppContext) {
        for controlled in [false, true] {
            let (view, cx) = cx.add_window_view(|window, cx| {
                Command::new(
                    "Search",
                    CommandOptions {
                        pages: controlled.then(Vec::new),
                        default_query: "parent".into(),
                        ..Default::default()
                    },
                    window,
                    cx,
                )
            });
            let api = CommandApi::new(&view);
            cx.update(|_, cx| {
                let apply = |pages: &[&str], cx: &mut App| {
                    let path = pages.iter().map(|p| (*p).to_owned()).collect::<Vec<_>>();
                    if controlled {
                        view.update(cx, |cmd, cx| cmd.sync(None, String::new(), path, cx));
                    } else {
                        assert!(api.set_pages(&path, Default::default(), cx));
                    }
                    assert_eq!(api.get_pages(cx), pages);
                };

                assert!(api.push("tools", Default::default(), cx));
                if controlled {
                    apply(&["tools"], cx);
                }
                assert!(api.set_query("child", Default::default(), cx));
                apply(&[], cx);
                apply(&["tools"], cx);
                assert_eq!(api.get_query(cx), "child");
                assert!(api.pop(Default::default(), cx));
                assert_eq!(api.get_query(cx), "parent");

                // Popping consumes the saved query. A replacement does not save a new one.
                if controlled {
                    apply(&[], cx);
                }
                apply(&["other"], cx);
                assert!(api.pop(Default::default(), cx));
                assert_eq!(api.get_query(cx), "");
            });
        }
    }

    #[gpui::test]
    fn command_controller_proposals_preserve_events_veto_and_unloaded_paths(
        cx: &mut TestAppContext,
    ) {
        let control = create_command_controller();
        let changes = Rc::new(RefCell::new(Vec::new()));
        let (_, cx) = cx.add_window_view(|window, cx| {
            let query_changes = changes.clone();
            let page_changes = changes.clone();
            let value_changes = changes.clone();
            Command::new(
                "Command",
                CommandOptions {
                    controller: Some(control.clone()),
                    on_query_change: Some(Rc::new(move |query, details| {
                        if query == "blocked" {
                            details.cancel();
                        }
                        if query == "needle" && details.event.is_some() {
                            assert_eq!(details.reason, CommandQueryChangeReason::InputChange);
                            assert_eq!(details.source, ChangeSource::Keyboard);
                            assert!(matches!(&details.event, Some(InputEvent::Key(event)) if event.keystroke.key == "enter"));
                        }
                        query_changes.borrow_mut().push(format!("query {query}"));
                    })),
                    on_pages_change: Some(Rc::new(move |pages, details| {
                        if pages.last().is_some_and(|page| page == "blocked") {
                            details.cancel();
                        }
                        if pages == ["settings"] {
                            assert_eq!(details.reason, CommandPagesChangeReason::ItemPress);
                            assert!(matches!(&details.event, Some(InputEvent::Key(event)) if event.keystroke.key == "enter"));
                        }
                        page_changes.borrow_mut().push(format!("pages {}", pages.join("/")));
                    })),
                    on_value_change: Some(Rc::new(move |value, details| {
                        if value == Some("blocked") {
                            assert_eq!(details.reason, CommandValueChangeReason::ListNavigation);
                            assert!(matches!(&details.event, Some(InputEvent::Key(event)) if event.keystroke.key == "enter"));
                            value_changes.borrow_mut().push("value blocked".into());
                            details.cancel();
                        }
                    })),
                    ..Default::default()
                },
                window,
                cx,
            )
        });
        let event = InputEvent::Key(gpui::KeyDownEvent {
            keystroke: Keystroke::parse("enter").unwrap(),
            is_held: false,
            prefer_character_input: false,
        });
        cx.update(|_, cx| {
            let query = CommandChangeOptions {
                reason: Some(CommandQueryChangeReason::InputChange),
                event: Some(event.clone()),
            };
            assert!(!control.set_query("blocked", query.clone(), cx));
            assert_eq!(control.get_query(cx), "");
            assert!(control.set_query("needle", query.clone(), cx));
            assert!(!control.set_query("needle", query, cx));
            let page = CommandChangeOptions {
                reason: Some(CommandPagesChangeReason::ItemPress),
                event: Some(event.clone()),
            };
            assert!(!control.push("blocked", page.clone(), cx));
            assert_eq!(control.get_query(cx), "needle");
            assert!(control.push("settings", page, cx));
            assert_eq!(control.get_pages(cx), ["settings"]);
            assert_eq!(control.get_query(cx), "");
            assert!(control.pop(Default::default(), cx));
            assert_eq!(control.get_query(cx), "needle");
            assert!(!control.pop(Default::default(), cx));
            assert!(control.set_pages(&["a".into()], Default::default(), cx));
            assert!(!control.set_pages(&["a".into()], Default::default(), cx));
            assert!(!control.set_value(
                Some("blocked".into()),
                CommandChangeOptions {
                    reason: Some(CommandValueChangeReason::ListNavigation),
                    event: Some(event)
                },
                cx,
            ));
            assert!(control.get_value(cx).is_none());
        });
        assert_eq!(
            *changes.borrow(),
            [
                "query blocked",
                "query needle",
                "pages blocked",
                "pages settings",
                "query ",
                "pages ",
                "query needle",
                "pages a",
                "value blocked",
            ]
        );
    }

    #[test]
    fn command_run_dispatches_without_reporting_an_action_result() {
        let _: fn(&CommandController, Option<&str>, &mut App) = CommandController::run;
        let _: fn(&CommandApi, Option<&str>, &mut App) = CommandApi::run;
    }

    #[gpui::test]
    fn command_run_uses_the_highlight_and_refuses_a_pending_repeat(cx: &mut TestAppContext) {
        let control = create_command_controller();
        let action_count = Rc::new(std::cell::Cell::new(0));
        let (_, cx) = cx.add_window_view(|window, cx| {
            let calls = action_count.clone();
            Command::new(
                "Command",
                CommandOptions {
                    controller: Some(control.clone()),
                    items: vec!["Run".into()],
                    on_action: Some(Rc::new(move |key, details| {
                        assert_eq!(key, "Run");
                        assert_eq!(details.source, ChangeSource::Programmatic);
                        calls.set(calls.get() + 1);
                        Box::pin(std::future::pending())
                    })),
                    ..Default::default()
                },
                window,
                cx,
            )
        });
        cx.update(|_, cx| {
            assert_eq!(control.get_value(cx).as_deref(), Some("Run"));
            assert!(control.set_value(None, Default::default(), cx));
            control.run(None, cx);
            control.run(Some("Missing"), cx);
            assert_eq!(action_count.get(), 0);
            assert!(control.set_value(Some("Run".into()), Default::default(), cx));
            control.run(None, cx);
            assert_eq!(action_count.get(), 1);
            assert_eq!(control.get_value(cx).as_deref(), Some("Run"));
            control.run(None, cx);
            control.run(Some("Run"), cx);
        });
        assert_eq!(action_count.get(), 1);
    }

    #[gpui::test]
    fn command_controlled_ime_reports_the_draft_but_holds_filtering_until_commit(
        cx: &mut TestAppContext,
    ) {
        use gpui::EntityInputHandler as _;

        let control = create_command_controller();
        let reports = Rc::new(RefCell::new(Vec::new()));
        let heard = reports.clone();
        let (view, cx) = cx.add_window_view(|window, cx| {
            Command::new(
                "Command",
                CommandOptions {
                    controller: Some(control.clone()),
                    items: vec!["東京".into(), "大阪".into()],
                    query: Some(String::new()),
                    on_query_change: Some(Rc::new(move |query, details| {
                        heard
                            .borrow_mut()
                            .push((query.to_owned(), details.composing));
                    })),
                    ..Default::default()
                },
                window,
                cx,
            )
        });
        cx.update(|window, cx| control.focus(window, cx));
        let editor = view.read_with(cx, |view, cx| view.engine.read(cx).input.clone());
        editor.update_in(cx, |editor, window, cx| {
            editor.replace_and_mark_text_in_range(None, "東", None, window, cx);
        });
        cx.run_until_parked();
        assert_eq!(*reports.borrow(), [("東".into(), true)]);
        view.update(cx, |command, cx| {
            command.sync(None, "東".into(), Vec::new(), cx);
            assert_eq!(command.engine.read(cx).visible().len(), 2);
        });
        editor.update_in(cx, |editor, window, cx| editor.unmark_text(window, cx));
        cx.run_until_parked();
        assert_eq!(
            *reports.borrow(),
            [("東".into(), true), ("東".into(), false)]
        );
        view.read_with(cx, |command, cx| {
            let engine = command.engine.read(cx);
            assert_eq!(engine.query(), "東");
            assert_eq!(engine.visible()[0].label.as_ref(), "東京");
            assert_eq!(engine.visible().len(), 1);
        });
    }
}
