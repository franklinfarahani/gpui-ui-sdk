use crate::{
    drag_and_drop::{
        DragBinding, DragScroll,
        binding::{self, Targets},
        is_drag,
    },
    kernel::{InputEvent, PartHandle, Subscription},
    number::{decimals_of, round_to, step_count},
};
use std::{borrow::Cow, cell::RefCell, collections::HashMap, rc::Rc, time::Duration};
use web_time::Instant;

use gpui::{Bounds, Keystroke, Pixels, Point, SharedString};

/// A range in the units of its track, with application-defined data.
#[derive(Clone, Debug, PartialEq)]
pub struct Span<T = ()> {
    /// Stable identity across tracks.
    pub id: SharedString,
    /// The track containing the range.
    pub track: SharedString,
    /// The leading value.
    pub start: f64,
    /// The trailing value.
    pub end: f64,
    /// Data preserved by editing gestures.
    pub data: T,
}

/// Placement across the track within a connected group of overlaps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpanLane {
    /// Zero-based lane.
    pub lane: usize,
    /// Total lane count shared by the group.
    pub lanes: usize,
}

/// Packs intersecting spans across each track. Touching endpoints can share a lane.
#[doc(alias = "stackSpans")]
pub fn stack_spans<T>(spans: &[Span<T>]) -> HashMap<SharedString, SpanLane> {
    let mut by_track = HashMap::<_, Vec<_>>::new();
    for span in spans {
        by_track.entry(&span.track).or_default().push(span);
    }
    let mut result = HashMap::new();
    for track in by_track.values_mut() {
        track.sort_by(|a, b| {
            a.start
                .total_cmp(&b.start)
                .then_with(|| b.end.total_cmp(&a.end))
        });
        let mut lanes = Vec::new();
        let mut group = Vec::new();
        let mut group_end = f64::NEG_INFINITY;
        for span in track {
            if span.start >= group_end {
                close_group(&mut result, &mut group, lanes.len());
                lanes.clear();
            }
            let lane = lanes
                .iter()
                .position(|end| *end <= span.start)
                .unwrap_or(lanes.len());
            if lane == lanes.len() {
                lanes.push(span.end);
            } else {
                lanes[lane] = span.end;
            }
            group.push((span.id.clone(), lane));
            group_end = group_end.max(span.end);
        }
        close_group(&mut result, &mut group, lanes.len());
    }
    result
}

fn close_group(
    result: &mut HashMap<SharedString, SpanLane>,
    group: &mut Vec<(SharedString, usize)>,
    lanes: usize,
) {
    result.extend(
        group
            .drain(..)
            .map(|(id, lane)| (id, SpanLane { lane, lanes })),
    );
}

/// Checks whether the candidate intersects another span on its track.
#[doc(alias = "isSpanFree")]
pub fn is_span_free<T>(spans: &[Span<T>], span: &Span<T>) -> bool {
    spans.iter().all(|other| {
        other.id == span.id
            || other.track != span.track
            || other.end <= span.start
            || other.start >= span.end
    })
}

/// The operation performed on a span.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpanAction {
    /// Draw a new range.
    #[doc(alias = "draw")]
    Draw,
    /// Move an existing range.
    #[allow(non_camel_case_types)]
    r#move,
    /// Adjust one edge.
    #[doc(alias = "resize")]
    Resize,
    /// Remove a span.
    #[doc(alias = "delete")]
    Delete,
}

/// The source of a change request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpansReason {
    /// Pointer draw, move or resize.
    #[doc(alias = "drag")]
    Drag,
    /// Keyboard move or resize.
    #[doc(alias = "move-key")]
    MoveKey,
    /// Delete or Backspace.
    #[doc(alias = "remove-press")]
    RemovePress,
    /// Programmatic update or removal.
    #[doc(alias = "imperative")]
    Imperative,
}

/// Native input associated with a span edit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SpanInput {
    /// The latest pointer position, in window coordinates.
    Pointer(Point<Pixels>),
    /// The triggering keystroke.
    Key(Keystroke),
}

/// Metadata sent to the owner alongside the proposed spans.
#[derive(Clone, Debug)]
pub struct SpanChange {
    /// The input source.
    pub reason: SpansReason,
    /// Input that requested the change, if it came from a gesture or keystroke.
    pub input: Option<SpanInput>,
    /// The originating GPUI event, when supplied by the input binding.
    pub event: Option<InputEvent>,
    /// The affected ID.
    pub id: SharedString,
    /// The operation requested.
    pub action: SpanAction,
}

/// The kind of announcement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpansMessageKind {
    /// A change accepted by the owner.
    Change(SpanAction),
    /// An active move or resize was canceled.
    Cancel,
}

/// Data available to a custom announcement formatter.
#[derive(Debug)]
pub struct SpansMessage<'a, T = ()> {
    /// The outcome.
    pub r#type: SpansMessageKind,
    /// The span at the announced location.
    pub span: &'a Span<T>,
    /// The label supplied by the caller or the default range label.
    pub label: &'a str,
}

/// Formats an announcement in English.
#[must_use]
#[doc(alias = "spansMessage")]
pub fn spans_message<T>(message: SpansMessage<'_, T>) -> String {
    let prefix = match message.r#type {
        SpansMessageKind::Change(SpanAction::Draw) => "Added ",
        SpansMessageKind::Change(SpanAction::Delete) => "Deleted ",
        SpansMessageKind::Cancel => "Put back ",
        _ => "",
    };
    format!("{prefix}{}.", message.label)
}

/// The direction values increase along a track.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SpanAxis {
    /// Values increase from inline start to inline end.
    Horizontal,
    /// Values increase from top to bottom.
    #[default]
    Vertical,
}

/// The edge under a resize handle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpanEdge {
    /// The leading edge.
    Start,
    /// The trailing edge.
    End,
}

/// How the owner responds to a proposed change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpanCommit {
    /// Apply immediately to local state. With an owner reader, the owner
    /// supplies the actual list and an unanswered drop remains pending.
    Apply,
    /// Keep ownership of the list and send the committed value separately.
    Pending,
    /// Decline the proposal.
    Reject,
}

/// Provides a new span ID and data for a draw, or declines it.
pub type SpanCreator<T> = Box<dyn FnMut(Span<()>) -> Option<Span<T>>>;
/// Determines whether a span is unavailable for keyboard and pointer editing.
pub type SpanDisabled<T> = Box<dyn Fn(&Span<T>) -> bool>;
/// Produces the accessible name of a span.
pub type SpanLabel<T> = Box<dyn Fn(&Span<T>) -> String>;
/// Formats localized announcements.
pub type SpanMessageFormatter<T> = Box<dyn Fn(SpansMessage<'_, T>) -> String>;
/// Receives a complete proposed value and its change details.
pub type SpanSetter<T> = Box<dyn FnMut(&[Span<T>], &SpanChange) -> SpanCommit>;

/// Configuration for drawing, moving, resizing and announcing spans.
pub struct SpansOptions<T = ()> {
    /// Reads the latest spans for display and before an edit.
    pub key: Option<Box<dyn Fn() -> Vec<Span<T>>>>,
    /// Publishes and reads active and pending drafts in a native store field.
    pub draft: Option<super::DraftKey<SpansDraft<T>>>,
    /// Edge scrolling when dragging bound spans.
    #[doc(alias = "createAutoScroll")]
    pub create_auto_scroll: DragScroll,
    /// Lower value of the track.
    pub min: f64,
    /// Upper value of the track.
    pub max: f64,
    /// Grid interval and keyboard step.
    pub step: f64,
    /// Minimum resize length, at least one step.
    #[doc(alias = "minSize")]
    pub min_size: Option<f64>,
    /// Maximum resize length.
    #[doc(alias = "maxSize")]
    pub max_size: Option<f64>,
    /// Track direction.
    pub axis: SpanAxis,
    /// Owner track order for keyboard traversal, when it differs from measured order.
    pub tracks: Option<Vec<SharedString>>,
    /// Reverses horizontal values and vertical tracks' cross-axis keys.
    pub rtl: bool,
    /// Allows overlapping ranges on the same track.
    pub overlap: bool,
    /// Factory called on a press in an empty track.
    pub create: Option<SpanCreator<T>>,
    /// Default length for a draw without a drag.
    pub size: Option<f64>,
    /// Predicate controlling keyboard and pointer edits.
    pub disabled: Option<SpanDisabled<T>>,
    /// Custom name for announcements and rendering.
    pub label: Option<SpanLabel<T>>,
    /// Custom announcement text.
    pub message: Option<SpanMessageFormatter<T>>,
    /// Owner callback. By default changes apply directly.
    pub set: Option<SpanSetter<T>>,
}

impl<T> std::fmt::Debug for SpansOptions<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SpansOptions")
            .field("min", &self.min)
            .field("max", &self.max)
            .field("step", &self.step)
            .field("min_size", &self.min_size)
            .field("max_size", &self.max_size)
            .field("axis", &self.axis)
            .field("rtl", &self.rtl)
            .field("overlap", &self.overlap)
            .field("size", &self.size)
            .finish_non_exhaustive()
    }
}

impl<T> Default for SpansOptions<T> {
    fn default() -> Self {
        Self {
            key: None,
            draft: None,
            create_auto_scroll: DragScroll::Auto,
            min: 0.,
            max: 100.,
            step: 1.,
            min_size: None,
            max_size: None,
            axis: SpanAxis::Vertical,
            tracks: None,
            rtl: false,
            overlap: true,
            create: None,
            size: None,
            disabled: None,
            label: None,
            message: None,
            set: None,
        }
    }
}

/// A track's identity and the bounds of its full value range in window coordinates.
#[derive(Clone, Debug)]
pub struct SpanTrack {
    /// Track identity.
    pub id: SharedString,
    /// Current window bounds.
    pub bounds: Bounds<Pixels>,
}

/// Proportional placement within a track.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpanStyle {
    /// Offset from the leading edge of the value axis.
    pub start: f64,
    /// Length along the value axis.
    pub size: f64,
    /// Offset along the cross axis.
    pub across: f64,
    /// Length along the cross axis.
    pub breadth: f64,
}

/// The native equivalents of a span's live data attributes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpanAttrs {
    /// Stable span identifier.
    pub id: SharedString,
    /// A move is underway.
    pub dragging: bool,
    /// An edge is being adjusted.
    pub resizing: bool,
    /// A span is being drawn.
    pub drawing: bool,
}

/// A transient pointer preview or an accepted drop awaiting its owner's value.
#[derive(Clone, Debug)]
pub struct SpansDraft<T = ()> {
    /// Active ID. Empty once the pointer has released.
    pub id: Option<SharedString>,
    /// The operation that produced this preview.
    pub action: SpanAction,
    /// All spans to display.
    pub spans: Vec<Span<T>>,
}

/// Fields to update without changing a span's identity.
#[derive(Clone, Debug)]
pub struct SpanPatch<T = ()> {
    /// Replaces the track when supplied.
    pub track: Option<SharedString>,
    /// Replaces the leading edge when supplied.
    pub start: Option<f64>,
    /// Replaces the trailing edge when supplied.
    pub end: Option<f64>,
    /// Replaces the application data when supplied.
    pub data: Option<T>,
}

impl<T> Default for SpanPatch<T> {
    fn default() -> Self {
        Self {
            track: None,
            start: None,
            end: None,
            data: None,
        }
    }
}

#[derive(Clone, Debug)]
enum Gesture {
    Draw { at: f64, track: SharedString },
    Move(f64),
    Resize(SpanEdge),
}

impl Gesture {
    fn action(&self) -> SpanAction {
        match self {
            Self::Draw { .. } => SpanAction::Draw,
            Self::Move(_) => SpanAction::r#move,
            Self::Resize(_) => SpanAction::Resize,
        }
    }
}

#[derive(Clone, Debug)]
struct Press<T> {
    origin: Point<Pixels>,
    position: Point<Pixels>,
    press_event: Option<InputEvent>,
    move_event: Option<InputEvent>,
    span: Span<T>,
    gesture: Gesture,
    active: bool,
    moved: bool,
}

#[derive(Debug)]
struct Resting<T> {
    draft: SpansDraft<T>,
    earlier: Vec<Vec<Span<T>>>,
    deadline: Instant,
}

enum Keep {
    Start,
    End,
    Size,
}

/// Interaction state for a range editor, independent of its presentation.
#[derive(Debug)]
pub struct Spans<T = ()> {
    bound_tracks: Targets<SharedString>,
    bound_spans: Targets<SharedString>,
    value: Vec<Span<T>>,
    options: SpansOptions<T>,
    press: Option<Press<T>>,
    active: Option<SpansDraft<T>>,
    resting: Option<Resting<T>>,
    settle: Option<gpui::Task<()>>,
    announcement: Option<String>,
}

/// Creates an editor with its initial owner-provided spans and editing options.
#[must_use]
#[doc(alias = "createSpans")]
pub fn create_spans<T: Clone>(spans: Vec<Span<T>>, options: SpansOptions<T>) -> Spans<T> {
    let spans = options.key.as_ref().map_or(spans, |read| read());
    Spans {
        bound_tracks: Default::default(),
        bound_spans: Default::default(),
        value: spans,
        options,
        press: None,
        active: None,
        resting: None,
        settle: None,
        announcement: None,
    }
}

impl<T> Drop for Spans<T> {
    fn drop(&mut self) {
        if self.active.is_some()
            && let Some(key) = &self.options.draft
            && (key.read)().is_some()
        {
            (key.write)(self.resting.as_ref().map(|resting| &resting.draft));
        }
    }
}

impl<T: Clone> Spans<T> {
    /// Registers a measured track for the lifetime of the returned subscription.
    #[doc(alias = "bindTrack")]
    pub fn bind_track(&self, part: Rc<PartHandle>, track: impl Into<SharedString>) -> Subscription {
        self.bound_tracks.bind(track.into(), part)
    }
    /// Registers the span's interactive surface. Dropping the lease removes only this binding.
    #[doc(alias = "bindSpan")]
    pub fn bind_span(&self, part: Rc<PartHandle>, id: impl Into<SharedString>) -> Subscription {
        self.bound_spans.bind(id.into(), part)
    }
    /// The stable identity and current manipulation state of a span.
    #[must_use]
    #[doc(alias = "spanAttrs")]
    pub fn span_attrs(&self, id: impl Into<SharedString>) -> SpanAttrs {
        let id = id.into();
        let action = self.action(&id);
        SpanAttrs {
            id,
            dragging: action == Some(SpanAction::r#move),
            resizing: action == Some(SpanAction::Resize),
            drawing: action == Some(SpanAction::Draw),
        }
    }
    fn measured(&self) -> Vec<SpanTrack> {
        self.bound_tracks
            .measured()
            .into_iter()
            .map(|(id, bounds)| SpanTrack { id, bounds })
            .collect()
    }
    /// Starts a bound span's native drag session. Mount the binding's listener
    /// until release. Geometry and enclosing scrollports are read on each frame.
    pub fn bind_pointer(
        owner: &Rc<RefCell<Self>>,
        id: SharedString,
        edge: Option<SpanEdge>,
        event: &gpui::MouseDownEvent,
    ) -> Option<DragBinding>
    where
        T: 'static,
    {
        let mut model = owner.borrow_mut();
        model.refresh_owner();
        let part = model.bound_spans.get(&id)?;
        let press = model.prepare_span_press(&model.measured(), &id, edge, event.position)?;
        let scroll_id = id;
        let pending = Rc::downgrade(owner);
        binding::begin(
            owner,
            event,
            &part,
            false,
            &model.options.create_auto_scroll,
            move |model| {
                model
                    .bound_tracks
                    .scrollports(model.bound_spans.get(&scroll_id).as_deref())
            },
            move |model| {
                model.refresh_owner();
                if model.press.is_some() || model.find(&press.span.id).is_none() {
                    return None;
                }
                model.press = Some(press.clone());
                Some(1)
            },
            |model, p, _| {
                model.pointer_move(&model.measured(), p, None);
            },
            move |model, event, window| {
                if let Some(event) = event {
                    model.pointer_up(event);
                    if let Some((window, cx)) = window
                        && let Some(deadline) = model.pending_deadline()
                    {
                        let owner = pending.clone();
                        let executor = cx.background_executor().clone();
                        model.settle = Some(window.spawn(cx, async move |cx| {
                            let mut deadline = deadline;
                            loop {
                                executor
                                    .timer(deadline.saturating_duration_since(Instant::now()))
                                    .await;
                                let next = cx.update(|window, _| {
                                    let owner = owner.upgrade()?;
                                    let mut model = owner.borrow_mut();
                                    model.refresh_owner();
                                    if model.expire_pending(deadline) {
                                        window.refresh();
                                    }
                                    model.pending_deadline()
                                });
                                match next {
                                    Ok(Some(next)) => deadline = next,
                                    _ => break,
                                }
                            }
                        }));
                    }
                } else {
                    model.cancel();
                }
            },
        )
    }
    fn publish(&self) {
        if let Some(key) = &self.options.draft {
            (key.write)(self.internal_draft());
        }
    }

    fn refresh_draft(&mut self) {
        if self.press.as_ref().is_some_and(|press| press.active)
            && let Some(key) = &self.options.draft
        {
            self.active = (key.read)();
        }
    }

    fn refresh_owner(&mut self) {
        self.refresh_draft();
        if let Some(read) = &self.options.key {
            let next = read();
            // A read of the unchanged owner is not an acknowledgement of a pending drop.
            if same_ranges(&next, &self.value) {
                // Generic payloads can change without moving the edges. Keep
                // them in the next preview and proposal, without an extra write.
                if self.press.is_some() && self.resting.is_none() {
                    let had_active = self.active.is_some();
                    self.apply_value(next);
                    if had_active && self.active.is_none() {
                        self.publish();
                    }
                } else {
                    self.value = next;
                }
            } else {
                self.set_value(next);
            }
        }
    }

    /// Returns the editor configuration.
    pub fn options(&self) -> &SpansOptions<T> {
        &self.options
    }

    /// Updates configuration for subsequent input.
    ///
    /// An active gesture keeps its press geometry. Later projections use the current
    /// range and constraints, and release calls the current setter.
    pub fn options_mut(&mut self) -> &mut SpansOptions<T> {
        &mut self.options
    }

    /// Returns the last committed value supplied by the owner.
    pub fn value(&self) -> &[Span<T>] {
        &self.value
    }

    /// Returns the current preview, including a released drop awaiting confirmation.
    pub fn draft(&self) -> Option<Cow<'_, SpansDraft<T>>> {
        match &self.options.draft {
            Some(key) => (key.read)().map(Cow::Owned),
            None => self.internal_draft().map(Cow::Borrowed),
        }
    }

    fn internal_draft(&self) -> Option<&SpansDraft<T>> {
        if self.press.as_ref().is_some_and(|press| press.active) {
            self.active.as_ref()
        } else {
            self.resting.as_ref().map(|resting| &resting.draft)
        }
    }

    /// Returns the spans to render.
    pub fn spans(&self) -> Cow<'_, [Span<T>]> {
        match self.draft() {
            Some(Cow::Borrowed(draft)) => Cow::Borrowed(&draft.spans),
            Some(Cow::Owned(draft)) => Cow::Owned(draft.spans),
            None => self.options.key.as_ref().map_or_else(
                || Cow::Borrowed(self.value.as_slice()),
                |read| Cow::Owned(read()),
            ),
        }
    }

    /// Iterates through visible spans on a track.
    #[doc(alias = "spansOn")]
    pub fn spans_on<'a>(&'a self, track: &'a str) -> impl Iterator<Item = Cow<'a, Span<T>>> {
        let (borrowed, owned) = match self.spans() {
            Cow::Borrowed(spans) => (spans, Vec::new()),
            Cow::Owned(spans) => (&[][..], spans),
        };
        borrowed
            .iter()
            .map(Cow::Borrowed)
            .chain(owned.into_iter().map(Cow::Owned))
            .filter(move |span| span.track.as_ref() == track)
    }

    /// Returns the active pointer operation for a span.
    pub fn action(&self, id: &str) -> Option<SpanAction> {
        self.draft()
            .filter(|draft| draft.id.as_deref() == Some(id))
            .map(|draft| draft.action)
    }

    /// Returns and clears the latest announcement.
    pub fn take_announcement(&mut self) -> Option<String> {
        self.announcement.take()
    }

    /// Returns the accessible name of a span.
    pub fn label(&self, span: &Span<T>) -> String {
        self.options.label.as_ref().map_or_else(
            || format!("{}, {} to {}", span.track, span.start, span.end),
            |label| label(span),
        )
    }

    /// Returns normalized geometry for the span's value range and optional lane.
    #[doc(alias = "spanStyle")]
    pub fn span_style(&self, span: &Span<T>, lane: Option<SpanLane>) -> SpanStyle {
        let range = self.options.max - self.options.min;
        let range = if range == 0. { 1. } else { range };
        SpanStyle {
            start: (span.start - self.options.min) / range,
            size: (span.end - span.start) / range,
            across: lane.map_or(0., |lane| lane.lane as f64 / lane.lanes as f64),
            breadth: lane.map_or(1., |lane| 1. / lane.lanes as f64),
        }
    }

    /// Sets the owner's value and reconciles any active or pending pointer preview.
    pub fn set_value(&mut self, value: Vec<Span<T>>) {
        self.refresh_draft();
        if self.apply_value(value) {
            self.publish();
        }
    }

    /// Reconciles new owner state and reports whether the visible draft changed.
    fn apply_value(&mut self, value: Vec<Span<T>>) -> bool {
        self.value = value;
        let mut changed = false;
        if let Some(resting) = &mut self.resting {
            if let Some(index) = resting
                .earlier
                .iter()
                .position(|earlier| same_ranges(earlier, &self.value))
            {
                resting.earlier.drain(..=index);
                resting.deadline = Instant::now() + Duration::from_secs(1);
            } else {
                changed = self.active.is_none() && self.shows_resting();
                self.resting = None;
            }
        }
        let Some(press) = self.press.as_ref() else {
            return changed;
        };
        if press.active && self.active.is_none() {
            return changed;
        }
        let had_active = self.active.is_some();
        let latest = self.latest();
        let preview = self
            .active
            .as_ref()
            .filter(|_| press.moved)
            .and_then(|draft| draft.spans.iter().find(|span| span.id == press.span.id));
        if (!matches!(press.gesture, Gesture::Draw { .. })
            && !latest.iter().any(|span| span.id == press.span.id))
            || preview.is_some_and(|span| !self.allowed(latest, span))
        {
            if !press.active {
                self.press = None;
            }
            self.active = None;
        } else {
            let data = self
                .value
                .iter()
                .find(|s| s.id == press.span.id)
                .map(|s| s.data.clone());
            let next = preview.map_or_else(
                || latest.to_vec(),
                |span| {
                    let mut span = span.clone();
                    if let Some(data) = &data {
                        span.data = data.clone();
                    }
                    replaced(latest, span)
                },
            );
            if let Some(data) = data {
                self.press.as_mut().unwrap().span.data = data;
            }
            if let Some(active) = &mut self.active {
                active.spans = next;
            }
        }
        changed || had_active
    }

    /// Returns when a pending drop should fall back to the owner's value.
    pub fn pending_deadline(&self) -> Option<Instant> {
        self.resting.as_ref().map(|resting| resting.deadline)
    }

    /// Expires an unconfirmed drop once its settlement window has elapsed.
    pub fn expire_pending(&mut self, now: Instant) -> bool {
        if self
            .pending_deadline()
            .is_some_and(|deadline| now >= deadline)
        {
            let visible = self.active.is_none() && self.shows_resting();
            self.resting = None;
            if visible {
                self.publish();
            }
            true
        } else {
            false
        }
    }

    fn shows_resting(&self) -> bool {
        let Some(resting) = &self.resting else {
            return false;
        };
        self.draft().is_some_and(|shown| {
            shown.id == resting.draft.id
                && shown.action == resting.draft.action
                && same_ranges(&shown.spans, &resting.draft.spans)
        })
    }

    /// Returns the snapped value under a window position on the named track.
    #[doc(alias = "valueAt")]
    pub fn value_at(&self, tracks: &[SpanTrack], track: &str, point: Point<Pixels>) -> f64 {
        self.snap(self.raw_value(tracks, track, point), |n| (n + 0.5).floor())
    }

    /// Begins a possible draw on an empty track.
    #[doc(alias = "trackPointerdown")]
    pub fn track_pointerdown(
        &mut self,
        tracks: &[SpanTrack],
        track: &str,
        point: Point<Pixels>,
        event: impl Into<Option<InputEvent>>,
    ) -> bool {
        let press_event = event.into();
        self.refresh_owner();
        if self.press.is_some() || !tracks.iter().any(|t| t.id.as_ref() == track) {
            return false;
        }
        let start = self.snap(self.raw_value(tracks, track, point), f64::floor);
        let Some(span) = self.options.create.as_mut().and_then(|create| {
            create(Span {
                id: "".into(),
                track: track.to_owned().into(),
                start,
                end: start + self.options.step,
                data: (),
            })
        }) else {
            return false;
        };
        self.press = Some(Press {
            origin: point,
            position: point,
            press_event,
            move_event: None,
            span,
            gesture: Gesture::Draw {
                at: start,
                track: track.to_owned().into(),
            },
            active: false,
            moved: false,
        });
        true
    }

    /// Begins a possible move or resize on a span.
    #[doc(alias = "spanPointerdown")]
    pub fn span_pointerdown(
        &mut self,
        tracks: &[SpanTrack],
        id: &str,
        edge: Option<SpanEdge>,
        point: Point<Pixels>,
    ) -> bool {
        self.refresh_owner();
        if self.press.is_some() {
            return false;
        }
        self.press = self.prepare_span_press(tracks, id, edge, point);
        self.press.is_some()
    }

    fn prepare_span_press(
        &self,
        tracks: &[SpanTrack],
        id: &str,
        edge: Option<SpanEdge>,
        point: Point<Pixels>,
    ) -> Option<Press<T>> {
        let span = self.find(id)?;
        if self.disabled(span) {
            return None;
        }
        let grabbed = self.raw_value(tracks, span.track.as_ref(), point) - span.start;
        Some(Press {
            origin: point,
            position: point,
            press_event: None,
            move_event: None,
            span: span.clone(),
            gesture: edge.map_or(Gesture::Move(grabbed), Gesture::Resize),
            active: false,
            moved: false,
        })
    }

    /// Updates the pointer preview after crossing the three-pixel drag threshold.
    /// Pass the real input for a move and None for a geometry update after scrolling.
    ///
    /// # Panics
    ///
    /// Only on a broken internal invariant: the press was checked just before.
    pub fn pointer_move(
        &mut self,
        tracks: &[SpanTrack],
        point: Point<Pixels>,
        event: impl Into<Option<InputEvent>>,
    ) -> bool {
        self.refresh_owner();
        let Some(press) = self.press.as_mut() else {
            return false;
        };
        if !press.active && !is_drag(point - press.origin) {
            return false;
        }
        if let Some(event) = event.into() {
            press.move_event = Some(event);
        }
        let was_active = press.active;
        if !was_active {
            let draft = SpansDraft {
                id: Some(press.span.id.clone()),
                action: press.gesture.action(),
                spans: self.latest().to_vec(),
            };
            self.active = Some(draft);
            self.press.as_mut().unwrap().active = true;
            self.publish();
            // A draft observer may synchronously write to the owner.
            self.refresh_owner();
        }
        let (Some(press), Some(draft)) = (self.press.as_ref(), self.active.as_ref()) else {
            return !was_active;
        };
        let mut span = press.span.clone();
        let track = match &press.gesture {
            Gesture::Draw { track, .. } => track,
            _ => &span.track,
        };
        let value = self.raw_value(tracks, track.as_ref(), point);
        let action = press.gesture.action();
        match &press.gesture {
            Gesture::Draw { at, track } if value >= *at => {
                span.track = track.clone();
                span.start = *at;
                span.end = self.snap(value, f64::ceil);
                span = self.fit(span, Keep::Start);
            }
            Gesture::Draw { at, .. } => {
                span.start = self.snap(value, f64::floor);
                span.end = *at + self.options.step;
                span = self.fit(span, Keep::End);
            }
            Gesture::Move(grabbed) => {
                let length = span.end - span.start;
                if let Some(track) = self.track_at(tracks, point) {
                    span.track = track.id.clone();
                }
                span.start = self.snap(
                    self.raw_value(tracks, span.track.as_ref(), point) - *grabbed,
                    |n| (n + 0.5).floor(),
                );
                span.end = span.start + length;
                span = self.fit(span, Keep::Size);
            }
            Gesture::Resize(SpanEdge::Start) => {
                span.start = self.value_at(tracks, span.track.as_ref(), point);
                span = self.fit(span, Keep::End);
            }
            Gesture::Resize(SpanEdge::End) => {
                span.end = self.value_at(tracks, span.track.as_ref(), point);
                span = self.fit(span, Keep::Start);
            }
        }
        let id = press.span.id.clone();
        let allowed = self.allowed(&draft.spans, &span);
        if allowed {
            self.active = Some(SpansDraft {
                id: Some(id),
                action,
                spans: replaced(&draft.spans, span),
            });
        }
        let press = self.press.as_mut().unwrap();
        press.position = point;
        press.moved |= allowed;
        if allowed {
            self.publish();
        }
        allowed || !was_active
    }

    /// Releases the pointer. Supply the end event if the host reported one.
    pub fn pointer_up(&mut self, event: impl Into<Option<InputEvent>>) -> bool {
        self.refresh_owner();
        let Some(press) = self.press.take() else {
            return false;
        };
        let change = SpanChange {
            reason: SpansReason::Drag,
            input: Some(SpanInput::Pointer(press.position)),
            event: if press.active {
                press.move_event.or_else(|| event.into())
            } else {
                press.press_event
            },
            id: press.span.id.clone(),
            action: press.gesture.action(),
        };
        if press.active {
            if let Some(draft) = self.active.take() {
                if press.moved {
                    return self.commit(draft.spans, change, true);
                }
                self.publish();
            } else if self.resting.is_some() {
                self.publish();
            }
        } else if let (Gesture::Draw { at, .. }, Some(size)) = (press.gesture, self.options.size) {
            let span = self.fit(
                Span {
                    start: at,
                    end: at + size,
                    ..press.span
                },
                Keep::Size,
            );
            if self.allowed(self.latest(), &span) {
                return self.commit(replaced(self.latest(), span), change, false);
            }
        }
        false
    }

    /// Cancels a press or active drag, restoring the previous visible spans.
    pub fn cancel(&mut self) -> bool {
        self.refresh_draft();
        let Some(press) = self.press.take() else {
            return false;
        };
        if press.active && !matches!(press.gesture, Gesture::Draw { .. }) {
            self.announce(SpansMessageKind::Cancel, &press.span);
        }
        if press.active && (self.active.take().is_some() || self.resting.is_some()) {
            self.publish();
        }
        true
    }

    /// Returns whether a pointer press is in progress.
    pub fn pointer_held(&self) -> bool {
        self.press.is_some()
    }

    /// Handles arrows, Shift+axis arrows, Delete and Backspace on a span.
    ///
    /// For cross-axis movement, use an empty slice to take the live order of the
    /// bound tracks. An order in the editor's options takes precedence.
    pub fn keydown(
        &mut self,
        id: &str,
        tracks: &[SharedString],
        event: &gpui::KeyDownEvent,
    ) -> bool {
        let key = &event.keystroke;
        self.refresh_owner();
        let modifiers = key.modifiers;
        if modifiers.alt
            || modifiers.control
            || modifiers.platform
            || modifiers.function
            || self.press.as_ref().is_some_and(|press| press.active)
        {
            return false;
        }
        let Some(span) = self.find(id) else {
            return false;
        };
        if self.disabled(span) {
            return false;
        }
        let mut next = span.clone();
        let mut action = SpanAction::r#move;
        let (left, right) = if self.options.rtl {
            ("right", "left")
        } else {
            ("left", "right")
        };
        let (back, forward, before, after) = match self.options.axis {
            SpanAxis::Vertical => ("up", "down", left, right),
            SpanAxis::Horizontal => (left, right, "up", "down"),
        };
        let event = Some(InputEvent::Key(event.clone()));
        let input = Some(SpanInput::Key(key.clone()));
        let key = key.key.as_str();
        if matches!(key, "delete" | "backspace") {
            return self.remove_with_reason(id, SpansReason::RemovePress, input, event);
        }
        if key == back || key == forward {
            let by = if key == forward {
                self.options.step
            } else {
                -self.options.step
            };
            next.end += by;
            if modifiers.shift {
                action = SpanAction::Resize;
                next = self.fit(next, Keep::Start);
            } else {
                next.start += by;
                next = self.fit(next, Keep::Size);
            }
        } else if !modifiers.shift && (key == before || key == after) {
            let bound;
            let tracks = if let Some(order) = &self.options.tracks {
                order.as_slice()
            } else if tracks.is_empty() {
                bound = self.bound_tracks.keys_in_render_order();
                &bound
            } else {
                tracks
            };
            let index = tracks
                .iter()
                .position(|track| *track == span.track)
                .map_or(-1, |i| i as isize);
            let Some(track) = tracks.get((index + if key == after { 1 } else { -1 }) as usize)
            else {
                return false;
            };
            next.track = track.clone();
        } else {
            return false;
        }
        if !same_ranges(std::slice::from_ref(span), std::slice::from_ref(&next))
            && self.allowed(self.latest(), &next)
        {
            self.commit(
                replaced(self.latest(), next),
                SpanChange {
                    reason: SpansReason::MoveKey,
                    input,
                    event,
                    id: id.to_owned().into(),
                    action,
                },
                false,
            );
        }
        true
    }

    /// Applies a form or API update, retaining the edge or length specified by the patch.
    pub fn update(&mut self, id: &str, patch: SpanPatch<T>) -> bool {
        self.refresh_owner();
        let Some(span) = self.find(id) else {
            return false;
        };
        let keep = match (patch.start, patch.end) {
            (None, _) => Keep::Start,
            (Some(_), None) => Keep::End,
            (Some(_), Some(_)) => Keep::Size,
        };
        let next = self.fit(
            Span {
                id: span.id.clone(),
                track: patch.track.unwrap_or_else(|| span.track.clone()),
                start: patch.start.unwrap_or(span.start),
                end: patch.end.unwrap_or(span.end),
                data: patch.data.unwrap_or_else(|| span.data.clone()),
            },
            keep,
        );
        self.allowed(self.latest(), &next)
            && self.commit(
                replaced(self.latest(), next),
                SpanChange {
                    reason: SpansReason::Imperative,
                    input: None,
                    event: None,
                    id: id.to_owned().into(),
                    action: SpanAction::r#move,
                },
                false,
            )
    }

    /// Removes a span by identity.
    pub fn remove(&mut self, id: &str) -> bool {
        self.refresh_owner();
        self.remove_with_reason(id, SpansReason::Imperative, None, None)
    }

    fn remove_with_reason(
        &mut self,
        id: &str,
        reason: SpansReason,
        input: Option<SpanInput>,
        event: Option<InputEvent>,
    ) -> bool {
        if self.find(id).is_none() {
            return false;
        }
        let spans = self
            .latest()
            .iter()
            .filter(|span| span.id.as_ref() != id)
            .cloned()
            .collect();
        self.commit(
            spans,
            SpanChange {
                reason,
                input,
                event,
                id: id.to_owned().into(),
                action: SpanAction::Delete,
            },
            false,
        )
    }

    fn latest(&self) -> &[Span<T>] {
        self.resting
            .as_ref()
            .map_or(&self.value, |resting| &resting.draft.spans)
    }

    fn find(&self, id: &str) -> Option<&Span<T>> {
        self.latest().iter().find(|span| span.id.as_ref() == id)
    }

    fn disabled(&self, span: &Span<T>) -> bool {
        self.options
            .disabled
            .as_ref()
            .is_some_and(|disabled| disabled(span))
    }

    fn allowed(&self, spans: &[Span<T>], span: &Span<T>) -> bool {
        self.options.overlap || is_span_free(spans, span)
    }

    fn commit(&mut self, spans: Vec<Span<T>>, change: SpanChange, put_down: bool) -> bool {
        let span = spans
            .iter()
            .find(|span| span.id == change.id)
            .or_else(|| self.find(change.id.as_ref()))
            .cloned();
        let decision = self
            .options
            .set
            .as_mut()
            .map_or(SpanCommit::Apply, |set| set(&spans, &change));
        if decision == SpanCommit::Reject {
            // A setter can reject the proposal and still write a new owner value.
            let changed = self
                .options
                .key
                .as_ref()
                .map(|read| read())
                .is_some_and(|next| self.reconcile_owner(next));
            if changed || put_down {
                self.publish();
            }
            return false;
        }
        if let Some(span) = span {
            self.announce(SpansMessageKind::Change(change.action), &span);
        }
        let changed = match decision {
            SpanCommit::Apply if self.options.key.is_none() => self.apply_value(spans),
            SpanCommit::Apply | SpanCommit::Pending => {
                if let Some(next) = self.options.key.as_ref().map(|read| read())
                    && !same_ranges(&next, &self.value)
                {
                    // The controlled owner can update in the proposal callback.
                    // It has already answered, so no settled draft is needed.
                    if put_down {
                        self.resting = None;
                    }
                    self.apply_value(next)
                } else if put_down {
                    let earlier = self.resting.take().map_or_else(Vec::new, |mut previous| {
                        previous.earlier.push(previous.draft.spans);
                        previous.earlier
                    });
                    self.resting = Some(Resting {
                        draft: SpansDraft {
                            id: None,
                            action: change.action,
                            spans,
                        },
                        earlier,
                        deadline: Instant::now() + Duration::from_secs(1),
                    });
                    true
                } else {
                    false
                }
            }
            SpanCommit::Reject => unreachable!("rejected proposals return before announcing"),
        };
        if changed || put_down {
            self.publish();
        }
        true
    }

    fn reconcile_owner(&mut self, value: Vec<Span<T>>) -> bool {
        if same_ranges(&value, &self.value) {
            self.value = value;
            false
        } else {
            self.apply_value(value)
        }
    }

    fn announce(&mut self, kind: SpansMessageKind, span: &Span<T>) {
        let label = self.label(span);
        let message = SpansMessage {
            r#type: kind,
            span,
            label: &label,
        };
        self.announcement = Some(match &self.options.message {
            Some(format) => format(message),
            None => spans_message(message),
        });
    }

    fn fit(&self, mut span: Span<T>, keep: Keep) -> Span<T> {
        let SpansOptions {
            min,
            max,
            step,
            min_size,
            max_size,
            ..
        } = self.options;
        let shortest = min_size.unwrap_or(step).max(step);
        let longest = max_size.unwrap_or(max - min);
        match keep {
            Keep::Size => {
                let size = span.end - span.start;
                span.start = span.start.max(min).min(max - size);
                span.end = span.start + size;
            }
            Keep::Start => {
                span.end = max
                    .min(span.start + longest)
                    .min(span.end.max(span.start + shortest))
            }
            Keep::End => {
                span.start = min
                    .max(span.end - longest)
                    .max(span.start.min(span.end - shortest))
            }
        }
        span
    }

    fn snap(&self, value: f64, round: impl Fn(f64) -> f64) -> f64 {
        let SpansOptions { min, step, .. } = self.options;
        if step <= 0. || !step.is_finite() {
            return value;
        }
        let base = if min.is_finite() { min } else { 0. };
        let count = step_count((value - base) / step);
        let snapped = base + round(count) * step;
        round_to(snapped, decimals_of(step).max(decimals_of(base)))
    }

    fn raw_value(&self, tracks: &[SpanTrack], track: &str, point: Point<Pixels>) -> f64 {
        let SpansOptions {
            min,
            max,
            axis,
            rtl,
            ..
        } = self.options;
        let Some(track) = tracks.iter().find(|t| t.id.as_ref() == track) else {
            return min;
        };
        let bounds = track.bounds;
        let (at, size) = match axis {
            SpanAxis::Vertical => (point.y - bounds.origin.y, bounds.size.height),
            SpanAxis::Horizontal => (point.x - bounds.origin.x, bounds.size.width),
        };
        let mut fraction = if size == gpui::px(0.) {
            0.
        } else {
            f64::from(at) / f64::from(size)
        };
        if axis == SpanAxis::Horizontal && rtl {
            fraction = 1. - fraction;
        }
        min + fraction.clamp(0., 1.) * (max - min)
    }

    fn track_at<'a>(&self, tracks: &'a [SpanTrack], point: Point<Pixels>) -> Option<&'a SpanTrack> {
        tracks.iter().min_by_key(|track| {
            let bounds = track.bounds;
            let (at, from, to) = match self.options.axis {
                SpanAxis::Vertical => (point.x, bounds.origin.x, bounds.right()),
                SpanAxis::Horizontal => (point.y, bounds.origin.y, bounds.bottom()),
            };
            (from - at).max(at - to).max(gpui::px(0.))
        })
    }
}

fn replaced<T: Clone>(spans: &[Span<T>], span: Span<T>) -> Vec<Span<T>> {
    let mut next = spans.to_vec();
    let mut found = false;
    for other in &mut next {
        if other.id == span.id {
            *other = span.clone();
            found = true;
        }
    }
    if !found {
        next.push(span);
    }
    next
}

fn same_ranges<T>(a: &[Span<T>], b: &[Span<T>]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(a, b)| {
            a.id == b.id && a.track == b.track && a.start == b.start && a.end == b.end
        })
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "direct_manipulation")))]
mod tests {
    use super::*;
    use gpui::{point, px, size};

    fn tracks() -> [SpanTrack; 1] {
        [SpanTrack {
            id: "day".into(),
            bounds: Bounds::new(point(px(0.), px(0.)), size(px(100.), px(100.))),
        }]
    }

    fn span(id: &str, start: f64, end: f64) -> Span {
        Span {
            id: id.to_owned().into(),
            track: "day".into(),
            start,
            end,
            data: (),
        }
    }

    #[test]
    fn same_range_owner_edits_survive_drop_and_teardown_clears_a_held_draft() {
        let owner = Rc::new(RefCell::new(vec![
            Span {
                id: "a".into(),
                track: "day".into(),
                start: 20.,
                end: 40.,
                data: "old",
            },
            Span {
                id: "b".into(),
                track: "day".into(),
                start: 60.,
                end: 70.,
                data: "old",
            },
        ]));
        let read = owner.clone();
        let save = owner.clone();
        let held = Rc::new(std::cell::Cell::new(false));
        let write = held.clone();
        let mut editor = create_spans(
            Vec::new(),
            SpansOptions {
                key: Some(Box::new(move || read.borrow().clone())),
                draft: Some(crate::direct_manipulation::record_draft::<SpansDraft<_>>(
                    move |draft| write.set(draft.is_some()),
                )),
                set: Some(Box::new(move |next, _| {
                    save.replace(next.to_vec());
                    SpanCommit::Apply
                })),
                ..Default::default()
            },
        );
        assert!(editor.span_pointerdown(&tracks(), "a", None, point(px(50.), px(25.))));
        assert!(editor.pointer_move(&tracks(), point(px(50.), px(35.)), None));
        owner.borrow_mut()[0].data = "updated";
        owner.borrow_mut()[1].data = "neighbor";
        assert!(editor.pointer_up(None));
        assert_eq!(editor.value()[0].start, 30.);
        assert_eq!(editor.value()[0].data, "updated");
        assert_eq!(editor.value()[1].data, "neighbor");
        assert!(!held.get());
        assert!(editor.span_pointerdown(&tracks(), "a", None, point(px(50.), px(25.))));
        assert!(editor.pointer_move(&tracks(), point(px(50.), px(35.)), None));
        assert!(held.get());
        drop(editor);
        assert!(!held.get());
    }

    #[test]
    fn span_projection_uses_the_number_grid_at_decimal_ties() {
        let editor = create_spans::<()>(
            vec![],
            SpansOptions {
                max: 1_234_567_890_123_445.,
                ..Default::default()
            },
        );
        assert_eq!(
            editor.value_at(&tracks(), "day", point(px(50.), px(100.))),
            1_234_567_890_123_450.
        );
    }

    #[derive(Debug, PartialEq)]
    enum Notice {
        Held(f64),
        Resting(f64),
        Clear,
        Proposal(f64),
    }

    #[test]
    fn drop_proposes_while_held_and_publishes_only_its_final_draft() {
        for (decision, controlled, synchronous) in [
            (SpanCommit::Pending, true, false),
            (SpanCommit::Pending, true, true),
            (SpanCommit::Apply, false, false),
            (SpanCommit::Apply, true, true),
            (SpanCommit::Apply, true, false),
            (SpanCommit::Reject, true, false),
        ] {
            let before = span("a", 20., 40.);
            let after = span("a", 30., 50.);
            let owner = Rc::new(RefCell::new(vec![before.clone()]));
            let read = owner.clone();
            let notices = Rc::new(RefCell::new(Vec::new()));
            let drafts = notices.clone();
            let proposals = notices.clone();
            let mut editor = create_spans(
                vec![before.clone()],
                SpansOptions {
                    key: if controlled {
                        Some(Box::new(move || read.borrow().clone()))
                    } else {
                        None
                    },
                    draft: Some(crate::direct_manipulation::record_draft::<SpansDraft<_>>(
                        move |draft| {
                            let notice = match draft {
                                Some(draft) if draft.id.is_some() => {
                                    Notice::Held(draft.spans[0].start)
                                }
                                Some(draft) => Notice::Resting(draft.spans[0].start),
                                None => Notice::Clear,
                            };
                            drafts.borrow_mut().push(notice);
                        },
                    )),
                    set: Some(Box::new(move |spans, _| {
                        proposals
                            .borrow_mut()
                            .push(Notice::Proposal(spans[0].start));
                        if synchronous {
                            owner.replace(spans.to_vec());
                        }
                        decision
                    })),
                    ..Default::default()
                },
            );
            assert!(editor.span_pointerdown(&tracks(), "a", None, point(px(50.), px(25.))));
            assert!(editor.pointer_move(&tracks(), point(px(50.), px(35.)), None));
            assert_eq!(editor.pointer_up(None), decision != SpanCommit::Reject);
            let pending = controlled && decision != SpanCommit::Reject && !synchronous;
            assert_eq!(
                *notices.borrow(),
                [
                    Notice::Held(20.),
                    Notice::Held(30.),
                    Notice::Proposal(30.),
                    if pending {
                        Notice::Resting(30.)
                    } else {
                        Notice::Clear
                    },
                ]
            );
            assert_eq!(editor.pending_deadline().is_some(), pending);
            assert_eq!(
                editor.spans().as_ref(),
                &[if decision == SpanCommit::Reject {
                    before
                } else {
                    after
                }]
            );
        }
    }

    #[test]
    fn rejected_projection_and_canceled_press_leave_the_draft_writer_quiet() {
        let notices = Rc::new(RefCell::new(Vec::new()));
        let observed = notices.clone();
        let mut editor = create_spans(
            vec![span("a", 20., 40.), span("b", 40., 100.)],
            SpansOptions {
                overlap: false,
                draft: Some(crate::direct_manipulation::record_draft::<SpansDraft<_>>(
                    move |draft| {
                        observed
                            .borrow_mut()
                            .push(draft.map(|draft| draft.spans[0].start));
                    },
                )),
                set: Some(Box::new(|_, _| panic!("blocked span submitted"))),
                ..Default::default()
            },
        );
        let origin = point(px(50.), px(25.));
        assert!(editor.span_pointerdown(&tracks(), "a", None, origin));
        assert!(editor.cancel());
        assert!(notices.borrow().is_empty());
        assert!(editor.span_pointerdown(&tracks(), "a", None, origin));
        assert!(editor.pointer_move(&tracks(), point(px(50.), px(35.)), None));
        assert!(!editor.pointer_move(&tracks(), point(px(50.), px(50.)), None));
        assert!(!editor.pointer_up(None));
        assert_eq!(*notices.borrow(), [Some(20.), None]);
    }

    #[test]
    fn owner_removal_during_pickup_clears_the_draft_but_holds_input_until_release() {
        let owner = Rc::new(RefCell::new(vec![span("a", 20., 40.), span("b", 60., 80.)]));
        let read = owner.clone();
        let notices = Rc::new(RefCell::new(Vec::new()));
        let observed = notices.clone();
        let mut editor = create_spans(
            Vec::new(),
            SpansOptions {
                key: Some(Box::new(move || read.borrow().clone())),
                draft: Some(crate::direct_manipulation::record_draft::<SpansDraft<_>>(
                    move |draft| {
                        observed
                            .borrow_mut()
                            .push(draft.map(|draft| draft.spans.len()));
                        if draft.is_some() {
                            owner.borrow_mut().retain(|span| span.id.as_ref() != "a");
                        }
                    },
                )),
                set: Some(Box::new(|_, _| panic!("invalidated draft submitted"))),
                ..Default::default()
            },
        );
        let origin = point(px(50.), px(25.));
        assert!(editor.span_pointerdown(&tracks(), "a", None, origin));
        assert!(editor.pointer_move(&tracks(), point(px(50.), px(35.)), None));
        assert!(editor.draft().is_none());
        assert_eq!(editor.spans().as_ref(), [span("b", 60., 80.)]);
        assert!(editor.pointer_held());
        assert!(!editor.keydown(
            "b",
            &[],
            &gpui::KeyDownEvent {
                keystroke: Keystroke::parse("down").unwrap(),
                is_held: false,
                prefer_character_input: false
            }
        ));
        assert!(!editor.span_pointerdown(&tracks(), "b", None, origin));
        assert!(!editor.pointer_move(&tracks(), point(px(50.), px(45.)), None));
        assert!(!editor.pointer_up(None));
        assert!(!editor.pointer_held());
        assert_eq!(*notices.borrow(), [Some(2), None]);
    }

    #[test]
    fn pickup_uses_the_press_offset_but_projects_against_live_track_geometry() {
        let mut editor = create_spans(vec![span("a", 20., 40.)], SpansOptions::default());
        editor.press = editor.prepare_span_press(&tracks(), "a", None, point(px(50.), px(25.)));
        let mut shifted = tracks();
        shifted[0].bounds.origin.y -= px(10.);
        assert!(editor.pointer_move(&shifted, point(px(50.), px(35.)), None));
        assert_eq!(editor.spans().as_ref(), [span("a", 40., 60.)]);
    }

    #[test]
    fn held_span_uses_live_projection_options_and_release_setter() {
        let mut editor = create_spans(
            vec![span("a", 20., 40.)],
            SpansOptions {
                set: Some(Box::new(|_, _| panic!("the old setter was used"))),
                ..Default::default()
            },
        );
        assert!(editor.span_pointerdown(&tracks(), "a", None, point(px(50.), px(25.))));
        let moved_at = point(px(50.), px(31.));
        assert!(editor.pointer_move(
            &tracks(),
            moved_at,
            InputEvent::MouseMove(gpui::MouseMoveEvent {
                position: moved_at,
                pressed_button: Some(gpui::MouseButton::Left),
                modifiers: gpui::Modifiers::default(),
            }),
        ));
        assert_eq!(editor.spans().as_ref(), [span("a", 26., 46.)]);
        let options = editor.options_mut();
        options.step = 10.;
        options.set = Some(Box::new(move |spans, change| {
            assert_eq!(spans, [span("a", 30., 50.)]);
            assert!(matches!(&change.event, Some(InputEvent::MouseMove(event))
                if event.position == moved_at));
            SpanCommit::Apply
        }));
        assert!(editor.pointer_move(&tracks(), point(px(50.), px(32.)), None));
        assert!(editor.pointer_up(None));
        assert_eq!(editor.value(), [span("a", 30., 50.)]);
    }

    #[test]
    fn rejected_drop_reconciles_a_synchronous_owner_write() {
        let owner = Rc::new(RefCell::new(vec![span("a", 20., 40.)]));
        let read = owner.clone();
        let mut first = true;
        let mut editor = create_spans(
            vec![],
            SpansOptions {
                key: Some(Box::new(move || read.borrow().clone())),
                set: Some(Box::new(move |_, _| {
                    if std::mem::take(&mut first) {
                        SpanCommit::Pending
                    } else {
                        owner.replace(vec![span("a", 40., 60.)]);
                        SpanCommit::Reject
                    }
                })),
                ..Default::default()
            },
        );
        let press = point(px(50.), px(25.));
        let first = point(px(50.), px(35.));
        assert!(editor.span_pointerdown(&tracks(), "a", None, press));
        assert!(editor.pointer_move(&tracks(), first, None));
        assert!(editor.pointer_up(None));
        assert!(editor.pending_deadline().is_some());

        assert!(editor.span_pointerdown(&tracks(), "a", None, first));
        assert!(editor.pointer_move(&tracks(), point(px(50.), px(55.)), None));
        assert!(!editor.pointer_up(None));
        assert!(editor.pending_deadline().is_none());
        assert!(editor.draft().is_none());
        assert_eq!(editor.value(), [span("a", 40., 60.)]);
    }

    #[test]
    fn span_key_press_keeps_the_original_repeat_and_modifiers() {
        let mut editor = create_spans(
            vec![span("a", 20., 40.)],
            SpansOptions {
                set: Some(Box::new(|_, change| {
                    let Some(InputEvent::Key(event)) = &change.event else {
                        panic!("missing native key event");
                    };
                    assert!(event.is_held);
                    assert!(event.keystroke.modifiers.shift);
                    assert_eq!(change.action, SpanAction::Resize);
                    assert_eq!(change.reason, SpansReason::MoveKey);
                    SpanCommit::Apply
                })),
                ..Default::default()
            },
        );
        assert!(editor.keydown(
            "a",
            &[],
            &gpui::KeyDownEvent {
                keystroke: Keystroke::parse("shift-down").unwrap(),
                is_held: true,
                prefer_character_input: false,
            },
        ));
        assert_eq!(editor.value(), [span("a", 20., 41.)]);
    }

    #[test]
    fn visible_spans_follow_the_owner_between_gestures() {
        let owner = Rc::new(RefCell::new(vec![span("a", 20., 40.)]));
        let read = owner.clone();
        let editor = create_spans(
            Vec::new(),
            SpansOptions {
                key: Some(Box::new(move || read.borrow().clone())),
                ..Default::default()
            },
        );
        owner.replace(vec![span("b", 30., 50.)]);
        assert_eq!(editor.spans().as_ref(), [span("b", 30., 50.)]);
        assert_eq!(editor.spans_on("day").next().unwrap().id, "b");
    }

    #[test]
    fn external_draft_is_visible_and_a_replacement_survives_drop_expiry() {
        let written = Rc::new(RefCell::new(None::<SpansDraft>));
        let read = written.clone();
        let write = written.clone();
        let mut editor = create_spans(
            vec![span("a", 20., 40.)],
            SpansOptions {
                draft: Some(super::super::DraftKey {
                    read: Rc::new(move || read.borrow().clone()),
                    write: Rc::new(move |draft| {
                        write.replace(draft.cloned());
                    }),
                }),
                set: Some(Box::new(|_, _| SpanCommit::Pending)),
                ..Default::default()
            },
        );
        let point = |y| point(px(50.), px(y));
        assert!(editor.span_pointerdown(&tracks(), "a", None, point(25.)));
        assert!(editor.pointer_move(&tracks(), point(35.), None));
        written.borrow_mut().as_mut().unwrap().spans[0].end = 55.;
        assert_eq!(editor.spans_on("day").next().unwrap().end, 55.);
        assert!(editor.pointer_up(None));
        assert_eq!(editor.spans().as_ref(), [span("a", 30., 55.)]);
        let deadline = editor.pending_deadline().unwrap();
        written.replace(Some(SpansDraft {
            id: Some("b".into()),
            action: SpanAction::Draw,
            spans: vec![span("b", 5., 10.)],
        }));
        assert!(editor.expire_pending(deadline));
        assert_eq!(editor.action("b"), Some(SpanAction::Draw));
        assert_eq!(editor.spans().as_ref(), [span("b", 5., 10.)]);
    }
}
