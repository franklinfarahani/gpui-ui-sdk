//! Upstream `components/pagination/pagination.ts` and `pagination-range.ts`.
//! Compose `Pagination::new().page_count(10)` with a list, numbered links and steps.
//! Counts use whole, nonnegative Rust indices. GPUI opens the captured URL
//! explicitly, so a step never needs to hold the old href through a rerender.
mod range;
use crate::{
    kernel::{
        Attrs, Cause, Change, ChangeDetails, ChangeOptions, ChangeReason, Controller, EventDetails,
        Focusable, InputEvent, Press, Primitive, PrimitiveContext, PrimitiveInstance, PropKind,
        PropSchema, SlotDefinition, SlotFactory, StatePatch, create_change, create_controller,
    },
    parts::{PartElement, PartSpec, Root, RootPart},
};
use gpui::{App, Role, SharedString, Window};
pub use range::*;
use std::{cell::RefCell, rc::Rc};

/// The operation that requested a page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaginationPageChangeReason {
    /// A numbered link.
    #[doc(alias = "item-press")]
    ItemPress,
    /// The previous step.
    #[doc(alias = "previous-press")]
    PreviousPress,
    /// The next step.
    #[doc(alias = "next-press")]
    NextPress,
    /// Jump to the start.
    #[doc(alias = "first-press")]
    FirstPress,
    /// Jump to the end.
    #[doc(alias = "last-press")]
    LastPress,
    /// Controller or API call.
    #[doc(alias = "imperative")]
    Imperative,
}
/// Override the reason or event of a page request.
pub type PaginationChangeOptions = ChangeOptions<PaginationPageChangeReason>;
type Listener = Rc<dyn Fn(usize, &mut ChangeDetails<PaginationPageChangeReason, InputEvent>)>;
/// Options for the pagination root.
#[derive(Default, Clone)]
pub struct PaginationOptions {
    /// Controlled page.
    pub page: Option<usize>,
    /// Initial uncontrolled page.
    #[doc(alias = "defaultPage")]
    pub default_page: Option<usize>,
    /// Receives the proposed page and may cancel it.
    #[doc(alias = "onPageChange")]
    pub on_page_change: Option<Listener>,
    /// Overrides the count computed from total.
    #[doc(alias = "pageCount")]
    pub page_count: Option<usize>,
    /// Item count.
    pub total: Option<usize>,
    /// Items per page, default ten.
    #[doc(alias = "pageSize")]
    pub page_size: Option<usize>,
    /// Visible neighbors on each side.
    pub siblings: Option<usize>,
    /// Visible pages at each end.
    pub boundaries: Option<usize>,
    /// Provide a destination to render links.
    #[doc(alias = "getHref")]
    pub get_href: Option<Rc<dyn Fn(usize) -> SharedString>>,
    /// Block user presses.
    pub disabled: bool,
    /// External API handle.
    pub controller: Option<PaginationController>,
    /// Enable diagnostics.
    pub debug: bool,
}
impl std::fmt::Debug for PaginationOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PaginationOptions")
            .field("page", &self.page)
            .field("page_count", &self.page_count)
            .field("disabled", &self.disabled)
            .finish_non_exhaustive()
    }
}
/// What the root and list show.
#[derive(Clone, Debug, PartialEq)]
pub struct PaginationState {
    /// Clamped page.
    pub page: usize,
    /// Available pages.
    #[doc(alias = "pageCount")]
    pub page_count: usize,
    /// The stable range, including gaps.
    pub items: Rc<[PaginationRangeItem]>,
}
/// List state.
pub type PaginationListState = PaginationState;
/// A numbered link's target.
#[derive(Clone, Copy, Debug)]
pub struct PaginationLinkProps {
    /// One-based page number.
    pub page: usize,
}
/// State of a numbered link.
#[derive(Clone, Copy, Debug)]
pub struct PaginationLinkState {
    /// Target page.
    pub page: usize,
    /// Matches the current page.
    pub current: bool,
}
/// Destination of a step.
#[derive(Clone, Copy, Debug)]
pub struct PaginationStepState {
    /// Target page.
    pub page: usize,
    /// At the boundary or disabled by the owner.
    pub disabled: bool,
}
/// Held page before clamping and current range settings.
#[derive(Clone, Debug, PartialEq)]
pub struct PaginationStore {
    page: usize,
    count: usize,
    siblings: usize,
    boundaries: usize,
    disabled: bool,
}
impl PaginationStore {
    fn current(&self) -> usize {
        clamp_page(self.page, self.count)
    }
    fn target(&self, reason: PaginationPageChangeReason) -> usize {
        use PaginationPageChangeReason::*;
        match reason {
            PreviousPress => self.current().saturating_sub(1).max(1),
            NextPress => self.current().saturating_add(1).min(self.count),
            FirstPress => 1,
            LastPress => self.count,
            _ => self.current(),
        }
    }
    fn step(&self, reason: PaginationPageChangeReason) -> PaginationStepState {
        let page = self.target(reason);
        PaginationStepState {
            page,
            disabled: self.disabled || page == self.current(),
        }
    }
}
/// The pagination API.
#[derive(Debug)]
pub struct PaginationApi {
    context: PrimitiveContext<Self>,
    page: Change<PaginationStore, &'static str, usize>,
    cache: RefCell<Option<(PaginationRangeOptions, Rc<[PaginationRangeItem]>)>>,
}
/// Core definition of pagination.
pub type PaginationPrimitive = PaginationApi;
impl PaginationApi {
    /// The primitive's option schema.
    #[must_use]
    pub fn options() -> PropSchema {
        use PropKind::{Boolean, Callback, Number, Value};
        PropSchema::default()
            .with("page", Number)
            .with("defaultPage", Number)
            .with("onPageChange", Callback)
            .with("pageCount", Number)
            .with("total", Number)
            .with("pageSize", Number)
            .with("siblings", Number)
            .with("boundaries", Number)
            .with("getHref", Value)
            .with("disabled", Boolean)
            .with("controller", Value)
    }
    /// Slot definitions for this primitive.
    #[must_use]
    pub fn slots() -> SlotFactory<Self> {
        SlotFactory::default()
            .slot(Self::slot())
            .slot(PaginationListPart::slot())
            .slot(PaginationItemPart::slot())
            .slot(PaginationEllipsisPart::slot())
            .slot(PaginationLinkPart::slot())
            .slot(PaginationPreviousPart::slot())
            .slot(PaginationNextPart::slot())
            .slot(PaginationFirstPart::slot())
            .slot(PaginationLastPart::slot())
    }
}
impl Primitive for PaginationApi {
    const NAME: &'static str = "pagination";
    type Options = PaginationOptions;
    type State = PaginationStore;
    type Key = &'static str;
    fn options() -> PropSchema {
        Self::options()
    }
    fn slots() -> SlotFactory<Self> {
        Self::slots()
    }
    fn controller(o: &PaginationOptions) -> Option<Controller<Self>> {
        o.controller.as_ref().map(|c| c.0.clone())
    }
    fn controlled(o: &Self::Options, mut visit: impl FnMut(&'static str, bool, bool)) {
        visit("page", o.page.is_some(), o.default_page.is_some());
    }

    fn state(o: &PaginationOptions) -> PaginationStore {
        PaginationStore {
            page: o.page.or(o.default_page).unwrap_or(1),
            count: o
                .page_count
                .unwrap_or_else(|| page_count_of(o.total.unwrap_or(0), o.page_size.unwrap_or(10)))
                .max(1),
            siblings: o.siblings.unwrap_or(1),
            boundaries: o.boundaries.unwrap_or(1),
            disabled: o.disabled,
        }
    }
    fn project(
        o: &PaginationOptions,
        _: &PaginationStore,
    ) -> StatePatch<PaginationStore, Self::Key> {
        let s = Self::state(o);
        let mut p = StatePatch::default();
        if let Some(page) = o.page {
            p.set("page", |s: &mut PaginationStore| &mut s.page, page);
        }
        p.set("pageCount", |s| &mut s.count, s.count);
        p.set("siblings", |s| &mut s.siblings, s.siblings);
        p.set("boundaries", |s| &mut s.boundaries, s.boundaries);
        p.set("disabled", |s| &mut s.disabled, s.disabled);
        p
    }
    fn setup(c: &PrimitiveContext<Self>) -> Self {
        let page = create_change(c.store().clone(), "page", |s| &s.page, |s, p| s.page = p);
        page.sync(c.options().page);
        Self {
            context: c.clone(),
            page,
            cache: Default::default(),
        }
    }
    fn sync(&self, _: &PaginationOptions, c: &PrimitiveContext<Self>) {
        self.page.sync(c.options().page);
        let mut next = Self::state(&c.options());
        c.store().update(
            vec!["pageCount", "siblings", "boundaries", "disabled"],
            false,
            |s| {
                next.page = s.page;
                *s = next
            },
        );
    }
}
impl PaginationApi {
    fn range(&self, s: &PaginationStore) -> PaginationState {
        let options = PaginationRangeOptions {
            page: s.current(),
            page_count: s.count,
            siblings: s.siblings,
            boundaries: s.boundaries,
        };
        let mut cache = self.cache.borrow_mut();
        if let Some((key, items)) = &*cache
            && *key == options
        {
            return PaginationState {
                page: s.current(),
                page_count: s.count,
                items: items.clone(),
            };
        }
        let items: Rc<[_]> = pagination_range(options).into();
        *cache = Some((options, items.clone()));
        PaginationState {
            page: s.current(),
            page_count: s.count,
            items,
        }
    }
    /// Current page.
    #[must_use]
    #[doc(alias = "getPage")]
    pub fn get_page(&self) -> usize {
        self.context.store().get().current()
    }
    /// Number of pages.
    #[must_use]
    #[doc(alias = "getPageCount")]
    pub fn get_page_count(&self) -> usize {
        self.context.store().get().count
    }
    /// Request a page, clamped to the available range.
    #[doc(alias = "setPage")]
    pub fn set_page(&self, page: usize, options: PaginationChangeOptions, cx: &mut App) -> bool {
        let target = clamp_page(page, self.get_page_count());
        if target == self.get_page() {
            return false;
        }
        let reason = options
            .reason
            .unwrap_or(PaginationPageChangeReason::Imperative);
        let source = match reason {
            PaginationPageChangeReason::Imperative => ChangeReason::Imperative,
            _ => ChangeReason::ItemPress,
        }
        .source(
            options.event.as_ref().map(InputEvent::source),
            Cause::current(),
        );
        let changed = self.page.request(
            target,
            EventDetails {
                reason,
                event: options.event,
                source,
            },
            |page, details| {
                if let Some(cb) = &self.context.options().on_page_change {
                    cb(*page, details)
                }
            },
        );
        if changed {
            self.context.notify(cx)
        }
        changed
    }
    fn press(
        &self,
        reason: PaginationPageChangeReason,
        target: PaginationStepState,
        press: Press<'_>,
        window: &mut Window,
        cx: &mut App,
    ) {
        if target.disabled {
            window.prevent_default();
            return;
        }
        let url = self
            .context
            .options()
            .get_href
            .as_ref()
            .map(|href| href(target.page));
        let elsewhere = url.is_some()
            && press.event.is_some_and(|e| {
                let m = e.modifiers();
                m.control || m.platform || m.shift || m.alt
            });
        if !elsewhere && target.page != self.get_page() {
            let focused = window
                .focused(cx)
                .is_some_and(|f| self.context.parts().own(&f));
            if !self.set_page(
                target.page,
                PaginationChangeOptions {
                    reason: Some(reason),
                    event: press.event.cloned().map(InputEvent::Click),
                },
                cx,
            ) {
                window.prevent_default();
                return;
            }
            if focused {
                let context = self.context.clone();
                window.on_next_frame(move |window, cx| {
                    if window.focused(cx).is_some() {
                        return;
                    }
                    use PaginationPageChangeReason::*;
                    let slot = match reason {
                        FirstPress => "first",
                        LastPress => "last",
                        NextPress => "next",
                        PreviousPress => "previous",
                        _ => "link",
                    };
                    let key = if slot == "link" {
                        context.store().get().current().to_string()
                    } else {
                        String::new()
                    };
                    if let Some(handle) = context.parts().get(slot, &key) {
                        handle.focus().focus(window, cx)
                    }
                });
            }
        }
        if let Some(url) = url {
            cx.open_url(&url);
        }
    }
}
/// External pagination handle.
#[derive(Debug, Clone, Default)]
pub struct PaginationController(Controller<PaginationApi>);
/// Create a handle to pass to the root.
#[must_use]
#[doc(alias = "createPaginationController")]
pub fn create_pagination_controller() -> PaginationController {
    PaginationController(create_controller())
}
impl PaginationController {
    /// Current page, when attached.
    #[must_use]
    #[doc(alias = "getPage")]
    pub fn get_page(&self) -> Option<usize> {
        self.0.instance().map(|i| i.get_page())
    }
    /// Number of pages, when attached.
    #[must_use]
    #[doc(alias = "getPageCount")]
    pub fn get_page_count(&self) -> Option<usize> {
        self.0.instance().map(|i| i.get_page_count())
    }
    /// Request a new page.
    #[doc(alias = "setPage")]
    pub fn set_page(&self, page: usize, options: PaginationChangeOptions, cx: &mut App) -> bool {
        self.0
            .for_action("setPage")
            .is_some_and(|i| i.set_page(page, options, cx))
    }
}
fn attrs(api: &PaginationApi, disabled: bool, current: Option<bool>) -> Attrs {
    Attrs {
        role: Some(if api.context.options().get_href.is_some() {
            Role::Link
        } else {
            Role::Button
        }),
        description: disabled.then(|| "Unavailable".into()),
        selected: current,
        ..Default::default()
    }
}
fn focusable(api: &PaginationApi, disabled: bool) -> Focusable {
    if disabled && api.context.options().get_href.is_some() {
        Focusable::No
    } else {
        Focusable::Tab
    }
}
impl PartSpec for PaginationApi {
    type Primitive = Self;
    type Props = ();
    type State = PaginationState;
    fn slot() -> SlotDefinition<Self, (), PaginationState> {
        SlotDefinition::<Self, (), _>::new("root", |s, p| p.instance.range(s))
            .role(Role::Navigation)
    }
}
impl RootPart for PaginationApi {}
/// Navigation root.
pub type Pagination = Root<PaginationApi>;
impl Pagination {
    /// Creates a one-page root.
    #[must_use]
    #[track_caller]
    #[expect(clippy::new_without_default, reason = "the caller identifies the part")]
    pub fn new() -> Self {
        Self::make(Default::default())
    }
    /// Enables diagnostics for this root.
    #[must_use]
    pub fn debug(self, debug: bool) -> Self {
        self.set(|o| o.debug = debug)
    }
    /// Supplies page destinations.
    #[must_use]
    #[doc(alias = "getHref")]
    pub fn get_href(self, href: impl Fn(usize) -> SharedString + 'static) -> Self {
        self.set(|o| o.get_href = Some(Rc::new(href)))
    }
    /// Handles proposed page changes.
    #[must_use]
    #[doc(alias = "onPageChange")]
    pub fn on_page_change(
        self,
        f: impl Fn(usize, &mut ChangeDetails<PaginationPageChangeReason, InputEvent>) + 'static,
    ) -> Self {
        self.set(|o| o.on_page_change = Some(Rc::new(f)))
    }
    /// Controls the current page.
    #[must_use]
    pub fn page(self, value: usize) -> Self {
        self.set(|o| o.page = Some(value))
    }
    /// Sets the initial uncontrolled page.
    #[must_use]
    #[doc(alias = "defaultPage")]
    pub fn default_page(self, value: usize) -> Self {
        self.set(|o| o.default_page = Some(value))
    }
    /// Sets the page size.
    #[must_use]
    #[doc(alias = "pageSize")]
    pub fn page_size(self, value: usize) -> Self {
        self.set(|o| o.page_size = Some(value))
    }
    /// Sets the page count.
    #[must_use]
    #[doc(alias = "pageCount")]
    pub fn page_count(self, value: usize) -> Self {
        self.set(|o| o.page_count = Some(value))
    }
    /// Counts items to determine the number of pages.
    #[must_use]
    pub fn total(self, value: usize) -> Self {
        self.set(|o| o.total = Some(value))
    }
    /// Shows this many pages on either side of the current page.
    #[must_use]
    pub fn siblings(self, value: usize) -> Self {
        self.set(|o| o.siblings = Some(value))
    }
    /// Keeps this many pages at each end of the list.
    #[must_use]
    pub fn boundaries(self, value: usize) -> Self {
        self.set(|o| o.boundaries = Some(value))
    }
    /// Disables user presses while keeping controller methods available.
    #[must_use]
    pub fn disabled(self, value: bool) -> Self {
        self.set(|o| o.disabled = value)
    }
    /// Connects an external handle.
    #[must_use]
    pub fn controller(self, value: PaginationController) -> Self {
        self.set(|o| o.controller = Some(value))
    }
}

/// Numbered link definition.
#[derive(Debug)]
pub struct PaginationLinkPart;
impl PartSpec for PaginationLinkPart {
    type Primitive = PaginationApi;
    type Props = PaginationLinkProps;
    type State = PaginationLinkState;
    fn slot() -> SlotDefinition<PaginationApi, Self::Props, Self::State> {
        SlotDefinition::<PaginationApi, PaginationLinkProps, _>::new("link", |s, p| {
            PaginationLinkState {
                page: p.props.page,
                current: p.props.page == s.current(),
            }
        })
        .roles(&[Role::Link, Role::Button])
        .key(|props| props.page.to_string().into())
        .props(PropSchema::default().with("page", PropKind::Number))
        .attrs(|s, p| attrs(&p.instance, s.disabled, Some(p.props.page == s.current())))
        .focusable(|s, p| focusable(&p.instance, s.disabled))
        .press(|p, e, w, c| {
            p.instance.press(
                PaginationPageChangeReason::ItemPress,
                PaginationStepState {
                    page: p.props.page,
                    disabled: p.instance.get().disabled,
                },
                e,
                w,
                c,
            )
        })
    }
}
/// A numbered page.
pub type PaginationLink = PartElement<PaginationLinkPart>;
impl PaginationLink {
    /// Link to a one-based page.
    #[must_use]
    pub fn new(page: usize) -> Self {
        Self::with_props(PaginationLinkProps { page })
    }
}

macro_rules! step {
    ($name:ident,$alias:ident,$state:ident,$method:ident,$reason:ident) => {
        #[doc=concat!(stringify!($name)," step state.")]
        pub type $state = PaginationStepState;
        #[doc=concat!(stringify!($name)," step definition.")]
        #[derive(Debug)]
        pub struct $name;
        impl PartSpec for $name {
            type Primitive = PaginationApi;
            type Props = ();
            type State = PaginationStepState;
            fn slot() -> SlotDefinition<PaginationApi, (), PaginationStepState> {
                SlotDefinition::<PaginationApi, (), _>::new(stringify!($method), |s, _| {
                    s.step(PaginationPageChangeReason::$reason)
                })
                .roles(&[Role::Link, Role::Button])
                .attrs(|s, p| {
                    attrs(
                        &p.instance,
                        s.step(PaginationPageChangeReason::$reason).disabled,
                        None,
                    )
                })
                .focusable(|s, p| {
                    focusable(
                        &p.instance,
                        s.step(PaginationPageChangeReason::$reason).disabled,
                    )
                })
                .press(|p, e, w, c| {
                    p.instance.press(
                        PaginationPageChangeReason::$reason,
                        p.instance.get().step(PaginationPageChangeReason::$reason),
                        e,
                        w,
                        c,
                    )
                })
            }
        }
        #[doc=concat!("Navigate to the ",stringify!($method)," page.")]
        pub type $alias = PartElement<$name>;
        impl PaginationApi {
            #[doc=concat!("Request the ",stringify!($method)," page.")]
            pub fn $method(&self, options: PaginationChangeOptions, cx: &mut App) -> bool {
                self.set_page(
                    self.context
                        .store()
                        .get()
                        .target(PaginationPageChangeReason::$reason),
                    options,
                    cx,
                )
            }
        }
        impl PaginationController {
            #[doc=concat!("Request the ",stringify!($method)," page.")]
            pub fn $method(&self, options: PaginationChangeOptions, cx: &mut App) -> bool {
                self.0
                    .for_action(stringify!($method))
                    .is_some_and(|i| i.$method(options, cx))
            }
        }
    };
}
step!(
    PaginationPreviousPart,
    PaginationPrevious,
    PaginationPreviousState,
    previous,
    PreviousPress
);
step!(
    PaginationNextPart,
    PaginationNext,
    PaginationNextState,
    next,
    NextPress
);
step!(
    PaginationFirstPart,
    PaginationFirst,
    PaginationFirstState,
    first,
    FirstPress
);
step!(
    PaginationLastPart,
    PaginationLast,
    PaginationLastState,
    last,
    LastPress
);
/// List definition.
#[derive(Debug)]
pub struct PaginationListPart;
impl PartSpec for PaginationListPart {
    type Primitive = PaginationApi;
    type Props = ();
    type State = PaginationListState;
    fn slot() -> SlotDefinition<PaginationApi, (), Self::State> {
        SlotDefinition::<PaginationApi, (), _>::new("list", |s, p| p.instance.range(s))
            .role(Role::List)
    }
}
/// The list of page items.
pub type PaginationList = PartElement<PaginationListPart>;
/// List item definition.
#[derive(Debug)]
pub struct PaginationItemPart;
impl PartSpec for PaginationItemPart {
    type Primitive = PaginationApi;
    type Props = ();
    type State = ();
    fn slot() -> SlotDefinition<PaginationApi, (), ()> {
        SlotDefinition::new("item", |_, _| ()).role(Role::ListItem)
    }
}
/// A list item.
pub type PaginationItem = PartElement<PaginationItemPart>;
/// Gap definition.
#[derive(Debug)]
pub struct PaginationEllipsisPart;
impl PartSpec for PaginationEllipsisPart {
    type Primitive = PaginationApi;
    type Props = ();
    type State = ();
    fn slot() -> SlotDefinition<PaginationApi, (), ()> {
        SlotDefinition::new("ellipsis", |_, _| ())
    }
}
/// A gap between ranges.
pub type PaginationEllipsis = PartElement<PaginationEllipsisPart>;

impl crate::agent::Control for Rc<PrimitiveInstance<PaginationApi>> {
    fn name(&self) -> (&str, &str) {
        ("pagination", self.id())
    }
    fn inspect(&self) -> crate::agent::State {
        let mut state = crate::agent::State {
            value: self.get_page().into(),
            actions: if self.get().disabled {
                vec![]
            } else {
                vec!["setPage", "next", "previous", "first", "last"]
            },
            ..Default::default()
        };
        state
            .properties
            .insert("page".into(), self.get_page().into());
        state
            .properties
            .insert("pageCount".into(), self.get_page_count().into());
        state
            .properties
            .insert("disabled".into(), self.get().disabled.into());
        state
    }
    fn apply(
        &mut self,
        action: &str,
        args: &[serde_json::Value],
        cx: &mut gpui::Context<Self>,
    ) -> Result<(), String> {
        if self.get().disabled {
            return Err("Pagination is disabled".into());
        }
        let opts = Default::default();
        let accepted = match (action, args) {
            ("setPage", [value]) => {
                let page = value
                    .as_u64()
                    .and_then(|v| usize::try_from(v).ok())
                    .filter(|n| (1..=self.get_page_count()).contains(n))
                    .ok_or("Expected a page number in range")?;
                self.get_page() == page || self.set_page(page, opts, cx)
            }
            ("first", []) => self.first(opts, cx),
            ("last", []) => self.last(opts, cx),
            ("next", []) => self.next(opts, cx),
            ("previous", []) => self.previous(opts, cx),
            _ => return Err("Expected setPage or a pagination step".into()),
        };
        accepted
            .then_some(())
            .ok_or_else(|| "Page change was canceled".into())
    }
}
macro_rules! plain_parts {
    ($($ty:ident),*) => {$(
        impl $ty {
            /// Creates the part.
            #[must_use]
            #[expect(clippy::new_without_default, reason = "a part is always a child")]
            pub fn new() -> Self { Self::with_props(()) }
        }
    )*}
}
plain_parts!(
    PaginationPrevious,
    PaginationNext,
    PaginationFirst,
    PaginationLast,
    PaginationItem,
    PaginationList,
    PaginationEllipsis
);

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "pagination")))]
mod tests;
