//! Upstream `components/resizable/resizable.ts`.
//! Compose `Resizable::new()` with `ResizablePanel` and `ResizableHandle`.
//! GPUI supplies logical pixels, focus, drag events and measured panel order.
//! Panel flex bases follow the layout, while the app supplies the axis and styling. Storage defaults
//! to the SDK's local store, since a native window has no browser storage.

use crate::{
    drag_and_drop::{BindDragOptions, DragBinding, DragEnd, bind_drag},
    kernel::{
        Attrs, Cause, ChangeDetails, ChangeOptions, ChangeSource, Controller, EventDetails,
        Focusable, InputEvent, Primitive, PrimitiveContext, PrimitiveInstance, PropKind,
        PropSchema, Scope, SlotDefinition, SlotFactory, create_controller, dispatch,
    },
    parts::{PartElement, PartSpec, Root, RootPart},
    storage::{ValueStorage, create_local_storage},
};
use gpui::{App, AppContext, IntoElement, Pixels, Role, SharedString, Window, px};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    rc::{Rc, Weak},
};

mod agent;
mod layout;
use layout::{Constraints, all_handle_bounds, constrain, transfer_locked};

/// Direction in which panels are arranged.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ResizableOrientation {
    /// Panels sit side by side.
    #[default]
    Horizontal,
    /// Panels stack.
    Vertical,
}
impl ResizableOrientation {
    fn axis(self) -> gpui::Orientation {
        match self {
            Self::Horizontal => gpui::Orientation::Horizontal,
            Self::Vertical => gpui::Orientation::Vertical,
        }
    }
    fn coordinate(self, point: gpui::Point<Pixels>) -> Pixels {
        match self {
            Self::Horizontal => point.x,
            Self::Vertical => point.y,
        }
    }
    fn extent(self, bounds: gpui::Bounds<Pixels>) -> Pixels {
        match self {
            Self::Horizontal => bounds.size.width,
            Self::Vertical => bounds.size.height,
        }
    }
}

/// A percentage of panel space, pixel length, or rem length.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ResizableSize {
    /// Percent of available panel space.
    Percent(f32),
    /// Screen-independent GPUI pixels.
    Pixels(Pixels),
    /// Multiple of the window's rem size.
    Rems(f32),
}
impl From<f32> for ResizableSize {
    fn from(value: f32) -> Self {
        Self::Percent(value)
    }
}
impl From<Pixels> for ResizableSize {
    fn from(value: Pixels) -> Self {
        Self::Pixels(value)
    }
}
impl ResizableSize {
    fn resolve(self, space: Pixels, rem: Pixels) -> Option<f32> {
        match self {
            Self::Percent(value) => Some(value),
            Self::Rems(value) => Self::Pixels(rem * value).resolve(space, rem),
            Self::Pixels(value) if space > px(0.) => {
                Some((f64::from(value) / f64::from(space) * 100.) as f32)
            }
            Self::Pixels(_) => None,
        }
        .filter(|value| value.is_finite())
    }
}

/// The panel ID or zero-based position accepted by Resizable commands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ResizablePanelTarget {
    /// A stable panel ID, even when panels move.
    Id(SharedString),
    /// Position in the current group, in document order.
    Index(usize),
}

impl From<usize> for ResizablePanelTarget {
    fn from(index: usize) -> Self {
        Self::Index(index)
    }
}

impl From<SharedString> for ResizablePanelTarget {
    fn from(id: SharedString) -> Self {
        Self::Id(id)
    }
}

impl From<String> for ResizablePanelTarget {
    fn from(id: String) -> Self {
        Self::Id(id.into())
    }
}

impl<T: AsRef<str> + ?Sized> From<&T> for ResizablePanelTarget {
    fn from(id: &T) -> Self {
        Self::Id(id.as_ref().to_owned().into())
    }
}

/// Source of a layout proposal or commit.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ResizableLayoutChangeReason {
    /// An imperative layout assignment.
    #[doc(alias = "imperative")]
    Imperative,
    /// A handle drag.
    #[doc(alias = "drag")]
    Drag,
    /// A handle key.
    #[doc(alias = "step-key")]
    StepKey,
    /// Panel collapse or expansion.
    #[doc(alias = "collapse")]
    Collapse,
    /// Double-clicking a handle.
    #[doc(alias = "handle-reset")]
    HandleReset,
    /// Panel size or group measurement changed.
    #[doc(alias = "resize")]
    Resize,
}

/// User overrides for an imperative operation.
pub type ResizableChangeOptions = ChangeOptions<ResizableLayoutChangeReason>;
/// Layout callback details that can veto the proposal.
pub type ResizableLayoutChangeDetails = ChangeDetails<ResizableLayoutChangeReason, InputEvent>;
/// Origin of a completed layout change.
pub type ResizableLayoutCommitDetails = EventDetails<ResizableLayoutChangeReason, InputEvent>;

fn by_agent() -> bool {
    Cause::current().source == Some(ChangeSource::Agent)
}

type ChangeListener = Rc<dyn Fn(&[f32], &mut ResizableLayoutChangeDetails)>;
type CommitListener = Rc<dyn Fn(&[f32], ResizableLayoutCommitDetails)>;

type ReadStorage = Rc<dyn Fn(&str, &App) -> Option<SharedString>>;
type WriteStorage = Rc<dyn Fn(&str, SharedString, &mut App) -> bool>;

/// Storage of layouts, keyed by group.
#[derive(Clone, Default)]
pub struct ResizableStorage {
    read: Option<ReadStorage>,
    write: Option<WriteStorage>,
}

impl std::fmt::Debug for ResizableStorage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ResizableStorage").finish_non_exhaustive()
    }
}
impl ResizableStorage {
    /// Uses the supplied storage implementation in place of application-local storage.
    pub fn new(
        get_item: impl Fn(&str, &App) -> Option<SharedString> + 'static,
        set_item: impl Fn(&str, SharedString, &mut App) -> bool + 'static,
    ) -> Self {
        Self {
            read: Some(Rc::new(get_item)),
            write: Some(Rc::new(set_item)),
        }
    }

    /// Retrieves a serialized group layout.
    #[must_use]
    #[doc(alias = "getItem")]
    pub fn get_item(&self, key: &str, cx: &App) -> Option<SharedString> {
        self.read
            .as_ref()
            .map_or_else(|| self.storage(key).get(cx), |read| read(key, cx))
    }
    /// Saves layouts for a group.
    #[doc(alias = "setItem")]
    pub fn set_item(&self, key: &str, value: impl Into<SharedString>, cx: &mut App) -> bool {
        let value = value.into();
        if let Some(write) = &self.write {
            write(key, value, cx)
        } else {
            self.storage(key).set(value, cx)
        }
    }
    fn storage(&self, key: &str) -> ValueStorage {
        create_local_storage(key.to_string())
    }
}

/// Storage key for a group's panel layouts.
#[must_use]
#[doc(alias = "resizableStorageKey")]
pub fn resizable_storage_key(auto_save_id: &str) -> String {
    format!("ui-sdk-resizable:{auto_save_id}")
}

/// Options of a resizable group.
#[derive(Clone, Default)]
pub struct ResizableOptions {
    /// Controlled panel percentages in mounted order.
    pub layout: Option<Vec<f32>>,
    /// Initial uncontrolled panel percentages.
    #[doc(alias = "defaultLayout")]
    pub default_layout: Option<Vec<f32>>,
    /// Called for each accepted input proposal. The callback may cancel it.
    #[doc(alias = "onLayoutChange")]
    pub on_layout_change: Option<ChangeListener>,
    /// Called when a layout-changing interaction finishes.
    #[doc(alias = "onLayoutCommit")]
    pub on_layout_commit: Option<CommitListener>,
    /// Main axis.
    pub orientation: ResizableOrientation,
    /// Disables all handles.
    pub disabled: bool,
    /// Keyboard step in percentage points.
    pub step: Option<f32>,
    /// Shift and page step in percentage points.
    #[doc(alias = "largeStep")]
    pub large_step: Option<f32>,
    /// Saved layout group.
    #[doc(alias = "autoSaveId")]
    pub auto_save_id: Option<SharedString>,
    /// Storage implementation for saved layouts.
    pub storage: Option<ResizableStorage>,
    /// Controller for external actions.
    pub controller: Option<ResizableController>,
    /// Enables diagnostics.
    pub debug: bool,
}
impl std::fmt::Debug for ResizableOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ResizableOptions")
            .field("layout", &self.layout)
            .field("orientation", &self.orientation)
            .field("disabled", &self.disabled)
            .finish_non_exhaustive()
    }
}

/// Panel sizing options.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ResizablePanelProps {
    /// Stable panel identity across mount and storage.
    pub id: SharedString,
    /// Initial size.
    #[doc(alias = "defaultSize")]
    pub default_size: Option<ResizableSize>,
    /// Minimum expanded size.
    #[doc(alias = "minSize")]
    pub min_size: Option<ResizableSize>,
    /// Maximum expanded size.
    #[doc(alias = "maxSize")]
    pub max_size: Option<ResizableSize>,
    /// Whether the panel collapses.
    pub collapsible: bool,
    /// Size when collapsed.
    #[doc(alias = "collapsedSize")]
    pub collapsed_size: Option<ResizableSize>,
}

/// Handle options.
#[derive(Clone, Debug, Default)]
pub struct ResizableHandleProps {
    /// Stops this boundary.
    pub disabled: bool,
}

/// Root slot state.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ResizableState {
    /// Main axis.
    pub orientation: ResizableOrientation,
    /// Whether all handles are disabled.
    pub disabled: bool,
    /// Whether a drag is active.
    pub dragging: bool,
    /// Panel percentages.
    pub layout: Vec<f32>,
}

/// Panel slot state.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ResizablePanelState {
    /// Main axis.
    pub orientation: ResizableOrientation,
    /// Panel size in percent.
    pub size: f32,
    /// Whether the panel is collapsed.
    pub collapsed: bool,
    /// Whether this panel can collapse.
    pub collapsible: bool,
}

/// Handle slot state.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ResizableHandleState {
    /// Main axis of the group.
    pub orientation: ResizableOrientation,
    /// Whether the handle is disabled.
    pub disabled: bool,
    /// Whether this handle is dragged.
    pub dragging: bool,
    /// Whether the pointer is over this handle.
    pub hovering: bool,
}

#[doc(hidden)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ResizableStore {
    state: ResizableState,
    active: Option<SharedString>,
    hover: Option<SharedString>,
    ranges: Vec<(f32, f32)>,
}

#[derive(Debug)]
struct Drag {
    handle: SharedString,
    boundary: usize,
    origin: Pixels,
    initial: Vec<f32>,
    event: InputEvent,
    release: Option<InputEvent>,
}

struct WindowWatch;

#[derive(Debug)]
struct PendingCommit {
    initial: Vec<f32>,
    details: ResizableLayoutCommitDetails,
    _deadline: gpui::Task<()>,
}

#[derive(Debug, PartialEq)]
struct MountGeometry {
    panels: Vec<Rc<ResizablePanelProps>>,
    handles: BTreeMap<SharedString, (usize, bool)>,
    ids: Vec<SharedString>,
    space: Pixels,
    rem: Pixels,
}

/// Operations of a resizable primitive.
#[derive(Debug)]
pub struct ResizableApi {
    ctx: PrimitiveContext<Self>,
    owner: Rc<RefCell<Weak<PrimitiveInstance<Self>>>>,
    panel_ids: RefCell<Vec<SharedString>>,
    started: RefCell<Vec<f32>>,
    mount_geometry: RefCell<Option<MountGeometry>>,
    #[cfg(test)]
    constraint_solves: Cell<usize>,
    #[cfg(test)]
    press_boundary_lookups: Cell<usize>,
    #[cfg(test)]
    lock_reads: Cell<usize>,
    limits: RefCell<Vec<Constraints>>,
    restored: RefCell<BTreeMap<SharedString, f32>>,
    space: Cell<Pixels>,
    rem: Cell<Pixels>,
    drag: RefCell<Option<Drag>>,
    keyboard: RefCell<Option<(Vec<f32>, InputEvent)>>,
    requested: RefCell<Option<Vec<f32>>>,
    pending_commit: RefCell<Option<PendingCommit>>,
    owner_layout: RefCell<Option<Vec<f32>>>,
    binding: DragBinding,
    active_window: RefCell<Option<(gpui::Entity<WindowWatch>, gpui::Subscription)>>,
    closing_drag: Cell<bool>,
}

/// Schema and slots of the resizable primitive.
pub type ResizablePrimitive = ResizableApi;

impl Primitive for ResizableApi {
    const NAME: &'static str = "resizable";
    type Options = ResizableOptions;
    type State = ResizableStore;
    type Key = &'static str;

    fn options() -> PropSchema {
        Self::options()
    }
    fn slots() -> SlotFactory<Self> {
        Self::slots()
    }
    fn controller(options: &ResizableOptions) -> Option<Controller<Self>> {
        options
            .controller
            .as_ref()
            .map(|controller| controller.0.clone())
    }
    fn controlled(o: &Self::Options, mut visit: impl FnMut(&'static str, bool, bool)) {
        visit("layout", o.layout.is_some(), o.default_layout.is_some());
    }

    fn state(options: &ResizableOptions) -> ResizableStore {
        ResizableStore {
            state: ResizableState {
                orientation: options.orientation,
                disabled: options.disabled,
                layout: options
                    .layout
                    .clone()
                    .or_else(|| options.default_layout.clone())
                    .unwrap_or_default(),
                ..Default::default()
            },
            ..Default::default()
        }
    }
    fn setup(ctx: &PrimitiveContext<Self>) -> Self {
        let owner = Rc::new(RefCell::new(Weak::<PrimitiveInstance<Self>>::new()));
        let moving = owner.clone();
        let ending = owner.clone();
        let binding = bind_drag(BindDragOptions {
            cancel_on_escape: true,
            on_move: Some(Box::new(move |sample, _, cx| {
                if let Some(instance) = moving.borrow().upgrade() {
                    if let Some(drag) = instance.drag.borrow_mut().as_mut()
                        && !matches!(drag.event, InputEvent::TouchDrag(_))
                    {
                        drag.event = InputEvent::MouseMove(sample.event);
                    }
                    instance.drag_to(gpui::point(sample.x, sample.y), cx);
                }
            })),
            on_end: Some(Box::new(move |end, _, cx| {
                if let Some(instance) = ending.borrow().upgrade() {
                    instance.end_drag(
                        matches!(end, DragEnd::Canceled(_)) && !instance.closing_drag.get(),
                        cx,
                    );
                }
            })),
            ..Default::default()
        });
        Self {
            ctx: ctx.clone(),
            owner,
            panel_ids: RefCell::default(),
            started: RefCell::default(),
            mount_geometry: RefCell::default(),
            #[cfg(test)]
            constraint_solves: Cell::default(),
            #[cfg(test)]
            press_boundary_lookups: Cell::default(),
            #[cfg(test)]
            lock_reads: Cell::default(),
            limits: RefCell::default(),
            restored: RefCell::default(),
            space: Cell::new(px(0.)),
            rem: Cell::new(px(16.)),
            drag: RefCell::default(),
            keyboard: RefCell::default(),
            requested: RefCell::default(),
            pending_commit: RefCell::default(),
            owner_layout: RefCell::default(),
            binding,
            active_window: RefCell::default(),
            closing_drag: Cell::default(),
        }
    }
}

impl ResizableApi {
    /// Primitive option schema.
    #[must_use]
    pub fn options() -> PropSchema {
        PropSchema::default()
            .with("layout", PropKind::List)
            .with("defaultLayout", PropKind::List)
            .with("onLayoutChange", PropKind::Callback)
            .with("onLayoutCommit", PropKind::Callback)
            .with("orientation", PropKind::String)
            .with("disabled", PropKind::Boolean)
            .with("step", PropKind::Number)
            .with("largeStep", PropKind::Number)
            .with("autoSaveId", PropKind::Id)
            .with("storage", PropKind::Value)
            .with("controller", PropKind::Value)
            .with("debug", PropKind::Boolean)
    }
    /// Primitive slot schema.
    #[must_use]
    pub fn slots() -> SlotFactory<Self> {
        SlotFactory::default()
            .slot(Self::slot())
            .slot(ResizablePanelPart::slot())
            .slot(ResizableHandlePart::slot())
    }

    /// Current panel percentages in measured order.
    #[must_use]
    #[doc(alias = "getLayout")]
    pub fn get_layout(&self) -> Vec<f32> {
        self.requested
            .borrow()
            .clone()
            .unwrap_or_else(|| self.applied_layout())
    }

    fn applied_layout(&self) -> Vec<f32> {
        self.ctx.store().get().state.layout
    }

    /// Assigns panel percentages, subject to their constraints.
    #[doc(alias = "setLayout")]
    pub fn set_layout(
        &self,
        layout: Vec<f32>,
        options: ResizableChangeOptions,
        cx: &mut App,
    ) -> bool {
        let Some(next) = constrain(layout, &self.limits.borrow()) else {
            return false;
        };
        if by_agent() {
            let current = self.get_layout();
            if current.len() != next.len() {
                return false;
            }
            let mut before = 0.;
            let mut after = 0.;
            for (boundary, locked) in self.locked(next.len()).into_iter().enumerate() {
                before += current[boundary];
                after += next[boundary];
                if locked && !layout::same(&[before], &[after]) {
                    return false;
                }
            }
        }
        self.propose(
            next,
            options,
            ResizableLayoutChangeReason::Imperative,
            true,
            cx,
        )
    }

    /// Resizes a panel, moving the adjacent handle.
    pub fn resize(
        &self,
        id: impl Into<ResizablePanelTarget>,
        size: impl Into<ResizableSize>,
        options: ResizableChangeOptions,
        cx: &mut App,
    ) -> bool {
        let Some(index) = self.index(id) else {
            return false;
        };
        let Some(size) = size.into().resolve(self.space.get(), self.rem.get()) else {
            return false;
        };
        self.resize_index(index, size, options, None, false, cx)
    }

    /// Requests collapse of a collapsible panel.
    pub fn collapse(
        &self,
        id: impl Into<ResizablePanelTarget>,
        options: ResizableChangeOptions,
        cx: &mut App,
    ) -> bool {
        self.set_collapsed(id, true, options, by_agent(), cx)
    }

    /// Restores a panel's size before it collapsed.
    pub fn expand(
        &self,
        id: impl Into<ResizablePanelTarget>,
        options: ResizableChangeOptions,
        cx: &mut App,
    ) -> bool {
        self.set_collapsed(id, false, options, by_agent(), cx)
    }

    fn set_collapsed(
        &self,
        id: impl Into<ResizablePanelTarget>,
        collapsed: bool,
        options: ResizableChangeOptions,
        respect_locks: bool,
        cx: &mut App,
    ) -> bool {
        let Some(index) = self.index(id) else {
            return false;
        };
        let limit = self.limits.borrow()[index];
        let Some(closed) = limit.collapsed else {
            return false;
        };
        if self.is_collapsed(index) == collapsed {
            return false;
        }
        let size = if collapsed {
            closed
        } else {
            self.restored
                .borrow()
                .get(&self.panel_ids.borrow()[index])
                .copied()
                .or(limit.default)
                .unwrap_or(limit.min)
                .max(limit.min)
        };
        self.resize_index(index, size, options, Some(collapsed), respect_locks, cx)
    }

    /// Whether a panel is at its collapsed size.
    #[must_use]
    #[doc(alias = "isCollapsed")]
    pub fn is_collapsed(&self, id: impl Into<ResizablePanelTarget>) -> bool {
        self.index(id).is_some_and(|index| {
            self.get_layout()
                .get(index)
                .is_some_and(|&size| self.limits.borrow()[index].is_collapsed(size))
        })
    }

    fn index(&self, panel: impl Into<ResizablePanelTarget>) -> Option<usize> {
        let ids = self.panel_ids.borrow();
        match panel.into() {
            ResizablePanelTarget::Index(i) => (i < ids.len()).then_some(i),
            ResizablePanelTarget::Id(id) => ids.iter().position(|key| key == &id),
        }
    }
    fn resize_index(
        &self,
        index: usize,
        size: f32,
        options: ResizableChangeOptions,
        target_collapsed: Option<bool>,
        respect_locks: bool,
        cx: &mut App,
    ) -> bool {
        let sizes = self.get_layout();
        let Some(&current) = sizes.get(index) else {
            return false;
        };
        let delta = size - current;
        let mut next = sizes.clone();
        let candidates = [
            Some((index, delta)),
            index.checked_sub(1).map(|index| (index, -delta)),
        ];
        let locks = if respect_locks {
            self.locked(sizes.len())
        } else {
            Vec::new()
        };
        let limits = self.limits.borrow();
        for (boundary, delta) in candidates.into_iter().flatten() {
            let candidate = transfer_locked(
                &sizes,
                &limits,
                &locks,
                boundary,
                delta,
                if target_collapsed.is_some() { 1. } else { 0.5 },
            );
            if (candidate[index] - size).abs() + 0.000001 < (next[index] - size).abs() {
                next = candidate;
            }
        }
        // A constrained resize can stop halfway. Collapse and expand are atomic.
        if let Some(target) = target_collapsed
            && limits[index].is_collapsed(next[index]) != target
        {
            return false;
        }
        drop(limits);
        self.propose(
            next,
            options,
            ResizableLayoutChangeReason::Imperative,
            true,
            cx,
        )
    }
    fn propose(
        &self,
        next: Vec<f32>,
        options: ResizableChangeOptions,
        default: ResizableLayoutChangeReason,
        commit: bool,
        cx: &mut App,
    ) -> bool {
        let current = self.get_layout();
        if layout::same(&next, &current) {
            return false;
        }
        let opts = self.ctx.options();
        if opts.disabled && by_agent() {
            return false;
        }
        let event = options.event;
        let cause = Cause::current();
        let source = if cause.source == Some(ChangeSource::Agent) {
            cause.acting_for.unwrap_or(ChangeSource::Agent)
        } else {
            event.as_ref().map_or_else(
                || cause.source.unwrap_or(ChangeSource::Programmatic),
                InputEvent::source,
            )
        };
        let details = EventDetails {
            source,
            event,
            reason: options.reason.unwrap_or(default),
        };
        self.pending_commit.borrow_mut().take();
        let prior = self.requested.replace(Some(next.clone()));
        if opts.on_layout_change.as_ref().is_some_and(|listen| {
            dispatch(&next, details.clone(), |sizes, details| {
                listen(sizes, details)
            })
        }) {
            self.requested.replace(prior);
            return false;
        }
        self.remember(&current, &next);
        if opts.layout.is_none() {
            self.requested.take();
            self.write_layout(next, cx);
        }
        if commit {
            self.finish_interaction(current, details, cx);
        }
        true
    }
    fn finish_interaction(
        &self,
        initial: Vec<f32>,
        details: ResizableLayoutCommitDetails,
        cx: &mut App,
    ) {
        let asked = self.requested.borrow_mut().take();
        let applied = self.applied_layout();
        if self.ctx.options().layout.is_some()
            && asked
                .as_ref()
                .is_some_and(|asked| !layout::same(&applied, asked))
        {
            let owner = self.owner.borrow().clone();
            let timer = cx
                .background_executor()
                .timer(std::time::Duration::from_millis(100));
            let task = cx.spawn(async move |cx| {
                timer.await;
                cx.update(|cx| {
                    if let Some(instance) = owner.upgrade() {
                        instance.finish_pending(cx);
                    }
                });
            });
            self.pending_commit.replace(Some(PendingCommit {
                initial,
                details,
                _deadline: task,
            }));
        } else if !layout::same(&initial, &applied) {
            self.commit(applied, details, cx);
        }
    }

    fn finish_pending(&self, cx: &mut App) {
        let pending = self.pending_commit.borrow_mut().take();
        if let Some(pending) = pending {
            let applied = self.applied_layout();
            if !layout::same(&pending.initial, &applied) {
                self.commit(applied, pending.details, cx);
            }
        }
    }

    fn remember(&self, previous: &[f32], next: &[f32]) {
        let drag = self.drag.borrow();
        for (index, ((id, limit), (&before, &after))) in self
            .panel_ids
            .borrow()
            .iter()
            .zip(self.limits.borrow().iter())
            .zip(previous.iter().zip(next))
            .enumerate()
        {
            if !limit.is_collapsed(before) && limit.is_collapsed(after) {
                let expanded = drag
                    .as_ref()
                    .and_then(|drag| drag.initial.get(index))
                    .copied()
                    .filter(|&size| !limit.is_collapsed(size))
                    .unwrap_or(before);
                self.restored.borrow_mut().insert(id.clone(), expanded);
            }
        }
    }
    fn write_layout(&self, next: Vec<f32>, cx: &mut App) {
        self.ctx
            .store()
            .update(vec!["layout"], false, |store| store.state.layout = next);
        self.refresh_ranges(cx);
        self.finish_pending(cx);
        self.ctx.notify(cx);
    }
    fn commit(&self, sizes: Vec<f32>, details: ResizableLayoutCommitDetails, cx: &mut App) {
        let opts = self.ctx.options();
        if let Some(id) = &opts.auto_save_id {
            let storage = opts.storage.clone().unwrap_or_default();
            let key = resizable_storage_key(id);
            let mut saved = Self::saved(&storage, &key, cx);
            saved.insert(
                self.storage_ids(),
                serde_json::json!(
                    sizes
                        .iter()
                        .map(|x| (x * 1000.).round() / 1000.)
                        .collect::<Vec<_>>()
                ),
            );
            if let Ok(json) = serde_json::to_string(&saved) {
                storage.set_item(&key, json, cx);
            }
        }
        if let Some(listener) = &opts.on_layout_commit {
            listener(&sizes, details);
        }
    }
    fn saved(
        storage: &ResizableStorage,
        key: &str,
        cx: &App,
    ) -> serde_json::Map<String, serde_json::Value> {
        storage
            .get_item(key, cx)
            .and_then(|json| serde_json::from_str(&json).ok())
            .unwrap_or_default()
    }
    fn storage_ids(&self) -> String {
        self.panel_ids
            .borrow()
            .iter()
            .map(AsRef::<str>::as_ref)
            .collect::<Vec<_>>()
            .join(",")
    }
}

impl ResizableApi {
    fn sync_mount(&self, rem: Pixels, cx: &mut App) {
        let options = self.ctx.options();
        let parts = self.ctx.parts();
        let panels = parts.all("panel");
        let ids = panels
            .iter()
            .map(|panel| panel.key().clone())
            .collect::<Vec<_>>();
        let Some(props) = panels
            .iter()
            .map(|panel| panel.props::<ResizablePanelProps>())
            .collect::<Option<Vec<_>>>()
        else {
            return;
        };
        // Bounds are GPUI's committed frame data. Reading them does not
        // trigger a layout pass. Exclude gutters, padding and handle widths.
        let measured = panels
            .iter()
            .filter_map(|part| part.bounds())
            .map(|bounds| options.orientation.extent(bounds))
            .fold(px(0.), |a, b| a + b);
        let space = if measured > px(0.) {
            measured
        } else {
            self.space.get()
        };

        // A separator belongs to the preceding panel, even if the group
        // omits some separators or lays the panels out in reverse.
        let mut ordered = parts.all("handle");
        ordered.extend(panels.iter().cloned());
        crate::kernel::in_document_order(&mut ordered);
        let mut count = 0;
        let mut handles = BTreeMap::new();
        for part in ordered {
            if let Some(handle) = part.props::<ResizableHandleProps>() {
                if count > 0 && count < ids.len() {
                    handles.insert(part.key().clone(), (count - 1, handle.disabled));
                }
            } else {
                count += 1;
            }
        }
        let geometry = MountGeometry {
            panels: props,
            ids: ids.clone(),
            handles,
            space,
            rem,
        };
        let prev = self.ctx.store().get();
        let options_changed = prev.state.orientation != options.orientation
            || prev.state.disabled != options.disabled;
        if !options_changed
            && *self.owner_layout.borrow() == options.layout
            && self.mount_geometry.borrow().as_ref() == Some(&geometry)
        {
            return;
        }
        self.space.set(space);
        self.rem.set(rem);
        #[cfg(test)]
        self.constraint_solves.set(self.constraint_solves.get() + 1);
        let limits = geometry
            .panels
            .iter()
            .map(|props| Constraints::of(props, space, rem))
            .collect::<Vec<_>>();
        let handles_changed = self
            .mount_geometry
            .borrow()
            .as_ref()
            .is_none_or(|old| old.handles != geometry.handles);
        if prev.hover.as_ref().is_some_and(|key| {
            options.disabled
                || geometry
                    .handles
                    .get(key)
                    .is_none_or(|(_, disabled)| *disabled)
        }) {
            self.ctx
                .store()
                .update(vec!["hover"], false, |store| store.hover = None);
        }
        self.mount_geometry.replace(Some(geometry));
        let old = self.applied_layout();
        let old_ids = self.panel_ids.replace(ids.clone());
        let initial = old_ids != ids;
        let old_limits = self.limits.replace(limits.clone());
        let owner_changed = self.owner_layout.replace(options.layout.clone()) != options.layout;
        // A controlled layout belongs to the matching panel count. Until it
        // fits, a mount follows the normal saved, carried and default order.
        let controlled = options
            .layout
            .as_ref()
            .filter(|sizes| sizes.len() == ids.len());
        let next = if let Some(owner) = controlled.filter(|_| initial || owner_changed) {
            owner.clone()
        } else if initial {
            let saved = options.auto_save_id.as_ref().and_then(|id| {
                Self::saved(
                    &options.storage.clone().unwrap_or_default(),
                    &resizable_storage_key(id),
                    cx,
                )
                .remove(&self.storage_ids())
                .and_then(|entry| serde_json::from_value::<Vec<f32>>(entry).ok())
                .and_then(|layout| constrain(layout, &limits))
            });
            saved.unwrap_or_else(|| {
                let defaults = layout::defaults(&limits);
                let seed = if old_ids.is_empty() {
                    options
                        .default_layout
                        .clone()
                        .unwrap_or_else(|| defaults.clone())
                } else {
                    layout::carry(&old_ids, &old, &ids, &limits)
                };
                constrain(seed, &limits)
                    .or_else(|| constrain(defaults, &limits))
                    .unwrap_or_default()
            })
        } else if limits != old_limits {
            constrain(self.get_layout(), &limits).unwrap_or_else(|| old.clone())
        } else {
            old.clone()
        };
        if initial {
            self.started.replace(next.clone());
            self.keyboard.take();
            self.pending_commit.take();
            if self.drag.take().is_some() {
                self.binding.stop();
                self.ctx.store().update(vec!["drag"], false, |store| {
                    store.active = None;
                    store.state.dragging = false;
                });
            }
        }
        if options_changed {
            self.ctx.store().update(vec!["options"], false, |store| {
                store.state.orientation = options.orientation;
                store.state.disabled = options.disabled;
            });
            self.ctx.notify(cx);
        }
        if initial || (owner_changed && controlled.is_some()) {
            self.requested.take();
            if !layout::same(&next, &old) {
                self.write_layout(next, cx);
            }
        } else if limits != old_limits && self.drag.borrow().is_none() && !layout::same(&next, &old)
        {
            self.propose(
                next,
                Default::default(),
                ResizableLayoutChangeReason::Resize,
                false,
                cx,
            );
            self.requested.borrow_mut().take();
        }
        self.refresh_ranges(cx);
        if initial || handles_changed || limits != old_limits {
            self.ctx.notify(cx);
        }
    }

    fn boundary(&self, key: &str) -> Option<usize> {
        self.mount_geometry
            .borrow()
            .as_ref()?
            .handles
            .get(key)
            .map(|&(index, _)| index)
    }
    fn reverse_axis(&self) -> bool {
        let parts = self.ctx.parts().all("panel");
        let axis = self.ctx.options().orientation;
        parts
            .first()
            .and_then(|first| first.bounds())
            .zip(parts.last().and_then(|last| last.bounds()))
            .is_some_and(|(first, last)| {
                axis.coordinate(first.center()) > axis.coordinate(last.center())
            })
    }

    fn locked(&self, count: usize) -> Vec<bool> {
        let mut locked = vec![false; count.saturating_sub(1)];
        if let Some(geometry) = self.mount_geometry.borrow().as_ref() {
            for &(index, disabled) in geometry.handles.values() {
                #[cfg(test)]
                self.lock_reads.set(self.lock_reads.get() + 1);
                locked[index] |= disabled;
            }
        }
        locked
    }

    fn transfer(&self, sizes: &[f32], boundary: usize, delta: f32, threshold: f32) -> Vec<f32> {
        transfer_locked(
            sizes,
            &self.limits.borrow(),
            &self.locked(sizes.len()),
            boundary,
            delta,
            threshold,
        )
    }

    fn refresh_ranges(&self, cx: &mut App) {
        let sizes = self.applied_layout();
        let ranges = all_handle_bounds(&sizes, &self.limits.borrow(), &self.locked(sizes.len()));
        if self.ctx.store().get().ranges != ranges {
            self.ctx
                .store()
                .update(vec!["ranges"], false, |store| store.ranges = ranges);
            self.ctx.notify(cx);
        }
    }

    fn hit_handle(
        &self,
        at: gpui::Point<Pixels>,
        reach: Pixels,
    ) -> Option<Rc<crate::kernel::PartHandle>> {
        let opts = self.ctx.options();
        if opts.disabled {
            return None;
        }
        self.ctx
            .parts()
            .all("handle")
            .into_iter()
            .filter_map(|handle| {
                let bounds = handle.bounds()?;
                let pad = ((reach - opts.orientation.extent(bounds)) / 2.).max(px(0.));
                if !bounds.dilate(pad).contains(&at)
                    || bounds.size == gpui::Size::default()
                    || handle.props::<ResizableHandleProps>()?.disabled
                    || self.boundary(handle.key()).is_none()
                {
                    return None;
                }
                let dx = (bounds.left() - at.x)
                    .max(at.x - bounds.right())
                    .max(px(0.));
                let dy = (bounds.top() - at.y)
                    .max(at.y - bounds.bottom())
                    .max(px(0.));
                Some((f32::from(dx).hypot(f32::from(dy)), handle))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, handle)| handle)
    }

    fn cursor(&self, key: &str) -> gpui::CursorStyle {
        use gpui::CursorStyle::*;
        let store = self.ctx.store().get();
        let limits = self.boundary(key).and_then(|i| {
            let &(min, max) = store.ranges.get(i)?;
            let &now = store.state.layout.get(i)?;
            Some((now <= min + 1e-6, now >= max - 1e-6))
        });
        let (min, max) = limits.unwrap_or_default();
        match store.state.orientation {
            ResizableOrientation::Vertical if min == max => ResizeUpDown,
            ResizableOrientation::Vertical if min => ResizeDown,
            ResizableOrientation::Vertical => ResizeUp,
            ResizableOrientation::Horizontal if min == max => ResizeLeftRight,
            ResizableOrientation::Horizontal if min != self.reverse_axis() => ResizeRight,
            ResizableOrientation::Horizontal => ResizeLeft,
        }
    }

    fn begin(
        &self,
        key: &SharedString,
        position: gpui::Point<Pixels>,
        event: InputEvent,
        cx: &mut App,
    ) -> bool {
        if self.ctx.options().disabled
            || self
                .ctx
                .parts()
                .get("handle", key)
                .and_then(|handle| handle.props::<ResizableHandleProps>())
                .is_none_or(|handle| handle.disabled)
            || self.space.get() <= px(0.)
            || self.drag.borrow().is_some()
        {
            return false;
        }
        #[cfg(test)]
        self.press_boundary_lookups
            .set(self.press_boundary_lookups.get() + 1);
        let Some(boundary) = self.boundary(key) else {
            return false;
        };
        self.drag.replace(Some(Drag {
            handle: key.clone(),
            boundary,
            origin: self.ctx.options().orientation.coordinate(position),
            initial: self.get_layout(),
            event,
            release: None,
        }));
        self.ctx.store().update(vec!["drag"], false, |store| {
            store.active = Some(key.clone());
            store.state.dragging = true;
        });
        self.ctx.notify(cx);
        true
    }

    fn drag_to(&self, position: gpui::Point<Pixels>, cx: &mut App) {
        let details = self.drag.borrow();
        let Some(drag) = details.as_ref() else { return };
        let space = self.space.get();
        if space <= px(0.) || self.ctx.options().disabled {
            return;
        }
        let initial = drag.initial.clone();
        let boundary = drag.boundary;
        let event = drag.event.clone();
        let distance = self.ctx.options().orientation.coordinate(position) - drag.origin;
        drop(details);
        let delta =
            f32::from(distance) / f32::from(space) * if self.reverse_axis() { -100. } else { 100. };
        let next = self.transfer(&initial, boundary, delta, 0.5);
        let next = constrain(next, &self.limits.borrow()).unwrap_or_else(|| initial.clone());
        self.propose(
            next,
            ChangeOptions {
                event: Some(event),
                ..Default::default()
            },
            ResizableLayoutChangeReason::Drag,
            false,
            cx,
        );
        self.ctx.notify(cx);
    }

    fn settle_drag(&self, window: &mut Window, cx: &mut App) {
        self.closing_drag.set(true);
        self.binding.cancel(window, cx);
        self.closing_drag.set(false);
        self.end_drag(false, cx);
    }

    fn stop_if_disabled(&self, window: &mut Window, cx: &mut App) {
        let ended = self.drag.borrow().as_ref().is_some_and(|drag| {
            self.ctx.options().disabled
                || self
                    .ctx
                    .parts()
                    .get("handle", &drag.handle)
                    .and_then(|handle| handle.props::<ResizableHandleProps>())
                    .is_none_or(|props| props.disabled)
        });
        if ended {
            self.settle_drag(window, cx);
        }
    }

    fn end_drag(&self, canceled: bool, cx: &mut App) {
        let Some(drag) = self.drag.borrow_mut().take() else {
            return;
        };
        self.ctx.store().update(vec!["drag"], false, |store| {
            store.active = None;
            store.state.dragging = false;
        });
        // GPUI counts presses, including the first press after a canceled
        // drag. Only an actual second click should reset the boundary.
        if !canceled
            && matches!(&drag.event, InputEvent::MouseDown(press) if press.click_count == 2)
            && let Some(InputEvent::MouseUp(release)) = &drag.release
            && release.click_count == 2
        {
            self.reset_handle(drag.boundary, InputEvent::MouseUp(release.clone()), cx);
            self.ctx.notify(cx);
            return;
        }
        let event = drag.release.unwrap_or(drag.event);
        let restore = canceled
            && !matches!(&event, InputEvent::TouchDrag(event) if event.phase == gpui::TouchPhase::Cancelled);
        let target = if restore {
            drag.initial.clone()
        } else {
            self.get_layout()
        };
        let reason = ResizableLayoutChangeReason::Drag;
        if let Some(next) = constrain(target, &self.limits.borrow()) {
            self.propose(
                next,
                ChangeOptions {
                    event: Some(event.clone()),
                    ..Default::default()
                },
                reason,
                false,
                cx,
            );
        }
        self.complete(drag.initial, reason, event, cx);
    }

    fn complete(
        &self,
        initial: Vec<f32>,
        reason: ResizableLayoutChangeReason,
        event: InputEvent,
        cx: &mut App,
    ) {
        self.finish_interaction(
            initial,
            EventDetails {
                source: event.source(),
                event: Some(event),
                reason,
            },
            cx,
        );
        self.ctx.notify(cx);
    }

    fn reset_handle(&self, boundary: usize, event: InputEvent, cx: &mut App) {
        if self.toggle(boundary, event.clone(), cx)
            || self
                .limits
                .borrow()
                .iter()
                .skip(boundary)
                .take(2)
                .any(|limit| limit.collapsed.is_some())
        {
            return;
        }
        let sizes = self.get_layout();
        let Some(start) = constrain(self.started.borrow().clone(), &self.limits.borrow()) else {
            return;
        };
        let at = |sizes: &[f32]| sizes.iter().take(boundary + 1).sum::<f32>();
        let next = self.transfer(&sizes, boundary, at(&start) - at(&sizes), 1.);
        self.propose(
            next,
            ChangeOptions {
                event: Some(event),
                ..Default::default()
            },
            ResizableLayoutChangeReason::HandleReset,
            true,
            cx,
        );
    }

    fn toggle(&self, boundary: usize, event: InputEvent, cx: &mut App) -> bool {
        let choice = [boundary, boundary + 1].into_iter().find(|&index| {
            self.limits
                .borrow()
                .get(index)
                .is_some_and(|limit| limit.collapsed.is_some())
        });
        let Some(id) = choice.and_then(|index| self.panel_ids.borrow().get(index).cloned()) else {
            return false;
        };
        let options = ChangeOptions {
            event: Some(event),
            reason: Some(ResizableLayoutChangeReason::Collapse),
        };
        self.set_collapsed(&id, !self.is_collapsed(&id), options, true, cx)
    }

    fn step_handle(&self, boundary: usize, event: &gpui::KeyDownEvent, cx: &mut App) -> bool {
        use ResizableOrientation::{Horizontal, Vertical};
        let opts = self.ctx.options();
        let key = event.keystroke.key.as_str();
        let mods = event.keystroke.modifiers;
        let large = opts.large_step.unwrap_or(10.);
        let step = if mods.shift {
            large
        } else {
            opts.step.unwrap_or(1.)
        };
        let initial = self.get_layout();
        let limit = self.limits.borrow().get(boundary).copied();
        let delta = match (opts.orientation, key) {
            (Horizontal, "left") | (Vertical, "up") => -step,
            (Horizontal, "right") | (Vertical, "down") => step,
            (_, "home") => limit.map_or(0., |limit| {
                limit.collapsed.unwrap_or(limit.min) - initial[boundary]
            }),
            (_, "end") => limit.map_or(0., |limit| limit.max - initial[boundary]),
            _ => return false,
        };
        let delta = if matches!(key, "right" | "left") && self.reverse_axis() {
            -delta
        } else {
            delta
        };
        let input = InputEvent::Key(event.clone());
        self.keyboard
            .borrow_mut()
            .get_or_insert_with(|| (initial.clone(), input.clone()))
            .1 = input.clone();
        let next = self.transfer(&initial, boundary, delta, 1.);
        self.propose(
            next,
            ChangeOptions {
                event: Some(InputEvent::Key(event.clone())),
                ..Default::default()
            },
            ResizableLayoutChangeReason::StepKey,
            false,
            cx,
        );
        true
    }

    fn end_key(&self, cx: &mut App) {
        if let Some((initial, event)) = self.keyboard.borrow_mut().take() {
            self.complete(initial, ResizableLayoutChangeReason::StepKey, event, cx);
        }
    }
}

impl PartSpec for ResizableApi {
    type Primitive = Self;
    type Props = ();
    type State = ResizableState;

    fn slot() -> SlotDefinition<Self, (), ResizableState> {
        SlotDefinition::<Self, (), _>::new("root", |store, _| store.state.clone()).attrs(
            |store, _| Attrs {
                orientation: Some(store.state.orientation.axis()),
                ..Default::default()
            },
        )
    }
}

impl RootPart for ResizableApi {
    fn prepare(options: &mut ResizableOptions, scope: &Scope) {
        options.disabled |= crate::field::set_disables(scope);
    }

    fn rendered(
        instance: &Rc<PrimitiveInstance<Self>>,
        _: &Scope,
        window: &mut Window,
        cx: &mut App,
    ) {
        instance.owner.replace(Rc::downgrade(instance));
        if instance.active_window.borrow().is_none() {
            let watch = cx.new(|_| WindowWatch);
            let weak = Rc::downgrade(instance);
            let activation = watch.update(cx, |_, cx| {
                cx.observe_window_activation(window, move |_, window, cx| {
                    if !window.is_window_active()
                        && let Some(instance) = weak.upgrade()
                    {
                        instance.settle_drag(window, cx);
                        instance.end_key(cx);
                    }
                })
            });
            instance.active_window.replace(Some((watch, activation)));
        }

        let rem = window.rem_size();
        let weak = Rc::downgrade(instance);
        window.defer(cx, move |window, cx| {
            if let Some(instance) = weak.upgrade() {
                instance.sync_mount(rem, cx);
                instance.stop_if_disabled(window, cx);
            }
        });
    }

    fn extra(instance: &Rc<PrimitiveInstance<Self>>) -> Option<gpui::AnyElement> {
        use gpui::{ParentElement as _, Styled as _};
        let weak = Rc::downgrade(instance);
        let owner = weak.clone();
        let surface = instance.binding.touch_handle(move |event, window, cx| {
            let Some(api) = owner.upgrade() else {
                return false;
            };
            let Some(handle) = api.hit_handle(event.start_position, px(24.)) else {
                return false;
            };
            if !api.begin(
                handle.key(),
                event.start_position,
                InputEvent::TouchDrag(event.clone()),
                cx,
            ) {
                return false;
            }
            handle.focus().focus(window, cx);
            true
        });
        let hover = gpui::canvas(
            |bounds, window, _| window.insert_hitbox(bounds, gpui::HitboxBehavior::Normal),
            move |_, hit, window, _| {
                if let Some(api) = weak.upgrade() {
                    let store = api.ctx.store().get();
                    if let Some(key) = store.active.as_ref().or(store.hover.as_ref())
                        && !store.state.disabled
                        && !window.last_input_was_touch()
                    {
                        if store.state.dragging {
                            window.set_window_cursor_style(api.cursor(key));
                        } else {
                            window.set_cursor_style(api.cursor(key), &hit);
                        }
                    }
                }
                let mouse = weak.clone();
                let area = hit.clone();
                window.on_mouse_event(move |event: &gpui::MouseDownEvent, phase, window, cx| {
                    if phase != gpui::DispatchPhase::Bubble
                        || !area.is_hovered_at(event.position, window)
                    {
                        return;
                    }
                    let Some(instance) = mouse.upgrade() else {
                        return;
                    };
                    if event.button != gpui::MouseButton::Left || window.default_prevented() {
                        return;
                    }
                    let Some(handle) = instance.hit_handle(event.position, px(10.)) else {
                        return;
                    };
                    if instance.begin(
                        handle.key(),
                        event.position,
                        InputEvent::MouseDown(event.clone()),
                        cx,
                    ) {
                        if !instance.binding.press(event) {
                            instance.end_drag(true, cx);
                            return;
                        }
                        handle.focus().focus(window, cx);
                    }
                    window.prevent_default();
                });
                // The binding flushes a coalesced move before its end callback.
                // Keep the release separate so each callback gets its own event.
                let release = weak.clone();
                window.on_mouse_event(move |event: &gpui::MouseUpEvent, phase, _, _| {
                    if phase == gpui::DispatchPhase::Capture
                        && event.button == gpui::MouseButton::Left
                        && let Some(instance) = release.upgrade()
                        && let Some(drag) = instance.drag.borrow_mut().as_mut()
                        && !matches!(drag.event, InputEvent::TouchDrag(_))
                    {
                        drag.release = Some(InputEvent::MouseUp(event.clone()));
                    }
                });
                let touch = weak.clone();
                window.on_mouse_event(move |event: &gpui::TouchDragEvent, phase, _, _| {
                    if phase == gpui::DispatchPhase::Capture
                        && let Some(instance) = touch.upgrade()
                        && let Some(drag) = instance.drag.borrow_mut().as_mut()
                        && matches!(drag.event, InputEvent::TouchDrag(_))
                    {
                        let input = InputEvent::TouchDrag(event.clone());
                        if matches!(
                            event.phase,
                            gpui::TouchPhase::Ended | gpui::TouchPhase::Cancelled
                        ) {
                            drag.release = Some(input);
                        } else {
                            drag.event = input;
                        }
                    }
                });
                window.on_mouse_event(move |event: &gpui::MouseMoveEvent, phase, window, cx| {
                    if phase != gpui::DispatchPhase::Capture || event.pressed_button.is_some() {
                        return;
                    }
                    let Some(instance) = weak.upgrade() else {
                        return;
                    };
                    let key = hit
                        .is_hovered_at(event.position, window)
                        .then(|| instance.hit_handle(event.position, px(10.)))
                        .flatten()
                        .map(|handle| handle.key().clone());
                    if key != instance.ctx.store().get().hover {
                        instance
                            .ctx
                            .store()
                            .update(vec!["hover"], false, |store| store.hover = key);
                        instance.ctx.notify(cx);
                    }
                });
            },
        )
        .absolute()
        .inset_0();
        Some(
            gpui::div()
                .absolute()
                .inset_0()
                .child(surface)
                .child(hover)
                .child(instance.binding.listener())
                .into_any_element(),
        )
    }
}

/// A resizable group root.
pub type Resizable = Root<ResizableApi>;

impl Resizable {
    /// Creates a resizable group.
    #[track_caller]
    #[must_use]
    #[expect(clippy::new_without_default, reason = "Caller identifies the root")]
    pub fn new() -> Self {
        Self::make(ResizableOptions::default())
    }
    /// Creates a resizable group with options.
    #[track_caller]
    #[must_use]
    pub fn with_options(options: ResizableOptions) -> Self {
        Self::make(options)
    }
}

#[doc(hidden)]
#[derive(Debug)]
pub struct ResizablePanelPart;

impl PartSpec for ResizablePanelPart {
    type Primitive = ResizableApi;
    type Props = ResizablePanelProps;
    type State = ResizablePanelState;

    fn key(props: &Self::Props, _: &Scope) -> SharedString {
        props.id.clone()
    }
    fn place(
        mount: crate::parts::Mount<Self>,
        window: &mut Window,
        cx: &mut App,
    ) -> gpui::AnyElement {
        use gpui::Styled as _;
        let part = mount.context();
        let default = part.props.default_size;
        let mounted = part.instance.panel_ids.borrow().contains(part.handle.key());
        mount
            .style(|panel| {
                panel.with_state(move |panel, state| {
                    let panel = panel.min_w_0().min_h_0();
                    if state.collapsed && layout::same(&[state.size], &[0.]) {
                        return panel.hidden();
                    }
                    if mounted {
                        return panel.flex_basis(gpui::relative(state.size / 100.));
                    }
                    match default {
                        Some(ResizableSize::Percent(value)) => {
                            panel.flex_basis(gpui::relative(value / 100.))
                        }
                        Some(ResizableSize::Pixels(value)) => panel.flex_basis(value),
                        Some(ResizableSize::Rems(value)) => panel.flex_basis(gpui::rems(value)),
                        None => panel.flex_1(),
                    }
                })
            })
            .build(window, cx)
    }

    fn slot() -> SlotDefinition<ResizableApi, Self::Props, Self::State> {
        SlotDefinition::<ResizableApi, Self::Props, _>::new("panel", |store, part| {
            let index = part
                .instance
                .panel_ids
                .borrow()
                .iter()
                .position(|id| id == part.handle.key());
            let size = index
                .and_then(|i| store.state.layout.get(i).copied())
                .unwrap_or(0.);
            ResizablePanelState {
                orientation: store.state.orientation,
                size,
                collapsed: index
                    .is_some_and(|i| part.instance.limits.borrow()[i].is_collapsed(size)),
                collapsible: part.props.collapsible,
            }
        })
        .key(|props| props.id.clone())
        .props(
            PropSchema::default()
                .with("id", PropKind::Id)
                .with("defaultSize", PropKind::Value)
                .with("minSize", PropKind::Value)
                .with("maxSize", PropKind::Value)
                .with("collapsible", PropKind::Boolean)
                .with("collapsedSize", PropKind::Value),
        )
    }
}

/// A panel with app-owned content and styling.
pub type ResizablePanel = PartElement<ResizablePanelPart>;

impl ResizablePanel {
    /// Creates a panel with a stable identity.
    #[must_use]
    pub fn new(id: impl Into<SharedString>) -> Self {
        Self::with_props(ResizablePanelProps {
            id: id.into(),
            ..Default::default()
        })
    }
}

#[doc(hidden)]
#[derive(Debug)]
pub struct ResizableHandlePart;

impl PartSpec for ResizableHandlePart {
    type Primitive = ResizableApi;
    type Props = ResizableHandleProps;
    type State = ResizableHandleState;

    fn place(
        mount: crate::parts::Mount<Self>,
        window: &mut Window,
        cx: &mut App,
    ) -> gpui::AnyElement {
        use gpui::Styled as _;
        mount.style(|element| element.flex_none()).build(window, cx)
    }
    fn slot() -> SlotDefinition<ResizableApi, Self::Props, Self::State> {
        SlotDefinition::<ResizableApi, Self::Props, _>::new("handle", |store, part| {
            ResizableHandleState {
                orientation: store.state.orientation,
                disabled: store.state.disabled || part.props.disabled,
                dragging: store.active.as_ref() == Some(part.handle.key()),
                hovering: store.hover.as_ref() == Some(part.handle.key()),
            }
        })
        .props(
            PropSchema::default()
                .with("disabled", PropKind::Boolean)
                .with("id", PropKind::Id),
        )
        .bind_native(|part, window, cx| {
            let owner = Rc::downgrade(&part.instance);
            let blur = window.on_focus_out(part.handle.focus(), cx, move |_, _, cx| {
                if let Some(instance) = owner.upgrade() {
                    instance.end_key(cx);
                }
            });
            crate::kernel::Subscription::new(move || drop(blur))
        })
        .attrs(|store, part| {
            let axis = match store.state.orientation {
                ResizableOrientation::Horizontal => gpui::Orientation::Vertical,
                ResizableOrientation::Vertical => gpui::Orientation::Horizontal,
            };
            let range = part.instance.boundary(part.handle.key()).and_then(|index| {
                let &(min, max) = store.ranges.get(index)?;
                let size = *store.state.layout.get(index)?;
                Some((
                    f64::from(min.round()),
                    f64::from(max.round()),
                    Some(f64::from(size.round())),
                ))
            });
            Attrs {
                role: Some(Role::Splitter),
                disabled: store.state.disabled || part.props.disabled,
                orientation: Some(axis),
                numeric_range: range,
                ..Default::default()
            }
        })
        .focusable(|store, part| {
            if store.state.disabled
                || part.props.disabled
                || part.instance.boundary(part.handle.key()).is_none()
            {
                Focusable::No
            } else {
                Focusable::Tab
            }
        })
        .on_key_down(|part, event, window, cx| {
            if event.keystroke.key == "escape" && part.instance.drag.borrow().is_some() {
                part.instance.binding.cancel(window, cx);
                window.prevent_default();
                cx.stop_propagation();
                return;
            }
            let mods = event.keystroke.modifiers;
            if mods.alt
                || mods.control
                || mods.platform
                || part.props.disabled
                || part.instance.ctx.options().disabled
            {
                return;
            }
            if let Some(boundary) = part.instance.boundary(part.handle.key()) {
                if event.keystroke.key == "enter" {
                    part.instance
                        .toggle(boundary, InputEvent::Key(event.clone()), cx);
                    window.prevent_default();
                } else if part.instance.step_handle(boundary, event, cx) {
                    window.prevent_default();
                    cx.stop_propagation();
                }
            }
        })
        .on_key_up(|part, _, _, cx| part.instance.end_key(cx))
    }
}

/// A focusable separator between two panels.
pub type ResizableHandle = PartElement<ResizableHandlePart>;

impl ResizableHandle {
    /// Creates an enabled separator.
    #[must_use]
    #[expect(clippy::new_without_default, reason = "The separator requires a root")]
    pub fn new() -> Self {
        Self::with_props(ResizableHandleProps::default())
    }
}

/// External operations for a mounted group.
///
/// To expose the layout to [`crate::agent::Agent::track`], put a clone of
/// this controller in a GPUI entity and keep that entity while mounted.
#[derive(Clone, Debug)]
pub struct ResizableController(Controller<ResizableApi>);

/// Creates a detached group controller.
#[must_use]
#[doc(alias = "createResizableController")]
pub fn create_resizable_controller() -> ResizableController {
    ResizableController(create_controller())
}

impl ResizableController {
    /// Reads the layout of a mounted group.
    #[must_use]
    #[doc(alias = "getLayout")]
    pub fn get_layout(&self) -> Option<Vec<f32>> {
        self.0.instance().map(|instance| instance.get_layout())
    }
    /// Requests a complete layout.
    #[doc(alias = "setLayout")]
    pub fn set_layout(
        &self,
        layout: Vec<f32>,
        options: ResizableChangeOptions,
        cx: &mut App,
    ) -> bool {
        self.0
            .instance()
            .is_some_and(|instance| instance.set_layout(layout, options, cx))
    }
    /// Resizes a panel by ID or zero-based index.
    pub fn resize(
        &self,
        id: impl Into<ResizablePanelTarget>,
        size: impl Into<ResizableSize>,
        options: ResizableChangeOptions,
        cx: &mut App,
    ) -> bool {
        self.0
            .instance()
            .is_some_and(|instance| instance.resize(id, size, options, cx))
    }
    /// Collapses a panel by ID or zero-based index.
    pub fn collapse(
        &self,
        id: impl Into<ResizablePanelTarget>,
        options: ResizableChangeOptions,
        cx: &mut App,
    ) -> bool {
        self.0
            .instance()
            .is_some_and(|instance| instance.collapse(id, options, cx))
    }
    /// Restores a collapsed panel.
    pub fn expand(
        &self,
        id: impl Into<ResizablePanelTarget>,
        options: ResizableChangeOptions,
        cx: &mut App,
    ) -> bool {
        self.0
            .instance()
            .is_some_and(|instance| instance.expand(id, options, cx))
    }
    /// Reads a named panel's collapse state.
    #[must_use]
    #[doc(alias = "isCollapsed")]
    pub fn is_collapsed(&self, id: impl Into<ResizablePanelTarget>) -> bool {
        self.0
            .instance()
            .is_some_and(|instance| instance.is_collapsed(id))
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "resizable")))]
mod assertions;
#[cfg(all(test, any(not(sdk_focus), sdk_focus = "resizable")))]
mod tests;
