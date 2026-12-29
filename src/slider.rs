//! Upstream `components/slider/slider.ts`.
//! Compose `Slider::new().child(SliderControl::new().child(SliderThumb::new()))`.
//! A native thumb takes focus and AccessKit actions directly. The form registry
//! submits the range without a hidden HTML input. GPUI needs explicit RTL.
use crate::{
    drag_and_drop::{BindDragOptions, DragBinding, bind_drag},
    field::Around,
    foundation::forms::{Control, FormData, Validity},
    kernel::{
        Attrs, Change, ChangeDetails, ChangeOptions, ChangeReason, ChangeSource, Controller,
        EventDetails, Focusable, InputEvent, PartContext, Primitive, PrimitiveContext,
        PrimitiveInstance, PropKind, PropSchema, Scope, SlotDefinition, SlotFactory, create_change,
        create_controller,
    },
    number::{self, NumberOrientation, StepRange},
    parts::{PartElement, PartSpec, Root, RootPart},
};
use gpui::{App, Bounds, IntoElement, Pixels, Point, Role, SharedString, Window};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
mod parts;
pub use parts::*;
mod binding;
pub use binding::SliderBinding;

/// One number or one per thumb. Calls preserve the owner's shape.
#[derive(Clone, Debug, serde::Serialize)]
#[serde(untagged)]
pub enum SliderValues {
    /// One thumb.
    Single(f64),
    /// A sorted range, including multi-thumb intervals.
    Range(Vec<f64>),
}
impl PartialEq for SliderValues {
    fn eq(&self, other: &Self) -> bool {
        std::mem::discriminant(self) == std::mem::discriminant(other)
            && self.as_ref().len() == other.as_ref().len()
            && self
                .as_ref()
                .iter()
                .zip(other.as_ref())
                .all(|(a, b)| a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan()))
    }
}
impl From<f64> for SliderValues {
    fn from(v: f64) -> Self {
        Self::Single(v)
    }
}
impl From<Vec<f64>> for SliderValues {
    fn from(v: Vec<f64>) -> Self {
        Self::Range(v)
    }
}
impl<const N: usize> From<[f64; N]> for SliderValues {
    fn from(v: [f64; N]) -> Self {
        Self::Range(v.into())
    }
}
impl AsRef<[f64]> for SliderValues {
    fn as_ref(&self) -> &[f64] {
        match self {
            Self::Single(n) => std::slice::from_ref(n),
            Self::Range(v) => v,
        }
    }
}
impl SliderValues {
    fn slice(&mut self) -> &mut [f64] {
        match self {
            Self::Single(n) => std::slice::from_mut(n),
            Self::Range(v) => v,
        }
    }
    fn normalized(mut self, o: &SliderOptions) -> Self {
        for v in self.slice() {
            *v = number::clamp(*v, o.min, o.max);
        }
        self.slice().sort_by(f64::total_cmp);
        self
    }
    fn move_thumb(&mut self, i: usize, target: f64, o: &SliderOptions) {
        let (lo, hi) = o.bounds(self.as_ref(), i);
        if let Some(v) = self.slice().get_mut(i) {
            let snapped =
                number::scrub_to(target, o.range().into(), false, number::ScrubEase::Off).value;
            let next = number::clamp(snapped, lo, hi);
            // A thumb staying put preserves even the sign of an existing zero.
            if *v != next {
                *v = next;
            }
        }
    }
    fn shaped(self, like: &Self, min: f64) -> Self {
        match (like, self) {
            (Self::Single(_), Self::Range(v)) => Self::Single(v.first().copied().unwrap_or(min)),
            (Self::Range(_), Self::Single(v)) => Self::Range(vec![v]),
            (_, v) => v,
        }
    }
    fn snapped(self, o: &SliderOptions) -> Self {
        let mut v = self.normalized(o);
        for i in 0..v.as_ref().len() {
            v.move_thumb(i, v.as_ref()[i], o);
        }
        v
    }
}

/// Where a thumb meets the ends of its track.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ThumbAlignment {
    /// Centered on its value.
    #[default]
    Center,
    /// Its outer edge meets the track end.
    Edge,
}

/// What initiated the value request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SliderValueChangeReason {
    /// Press on the control.
    #[doc(alias = "track-press")]
    TrackPress,
    /// Pointer motion.
    #[doc(alias = "drag")]
    Drag,
    /// Keyboard adjustment.
    #[doc(alias = "step-key")]
    StepKey,
    /// Screen reader adjustment.
    #[doc(alias = "accessibility-adjust")]
    AccessibilityAdjust,
    /// Form reset.
    #[doc(alias = "reset")]
    Reset,
    /// Restored form data.
    #[doc(alias = "restore")]
    Restore,
    /// API call.
    #[doc(alias = "imperative")]
    Imperative,
}
use SliderValueChangeReason as Reason;
impl From<Reason> for ChangeReason {
    fn from(r: Reason) -> Self {
        match r {
            Reason::TrackPress => Self::TrackPress,
            Reason::Drag => Self::Drag,
            Reason::StepKey => Self::StepKey,
            Reason::AccessibilityAdjust => Self::AccessibilityAdjust,
            Reason::Reset => Self::Reset,
            Reason::Restore => Self::Restore,
            Reason::Imperative => Self::Imperative,
        }
    }
}
/// Overrides for a controller request.
pub type SliderChangeOptions = ChangeOptions<Reason>;
/// A cancelable proposal with the index that moved.
#[derive(Clone, Debug)]
pub struct SliderValueChangeDetails {
    /// None for a whole-value request.
    pub thumb: Option<usize>,
    details: ChangeDetails<Reason, InputEvent>,
}
impl std::ops::Deref for SliderValueChangeDetails {
    type Target = ChangeDetails<Reason, InputEvent>;
    fn deref(&self) -> &Self::Target {
        &self.details
    }
}
impl std::ops::DerefMut for SliderValueChangeDetails {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.details
    }
}
/// A completed interaction.
#[derive(Clone, Debug)]
pub struct SliderValueCommitDetails {
    /// The thumb that moved.
    pub thumb: Option<usize>,
    details: EventDetails<Reason, InputEvent>,
}
impl std::ops::Deref for SliderValueCommitDetails {
    type Target = EventDetails<Reason, InputEvent>;
    fn deref(&self) -> &Self::Target {
        &self.details
    }
}

type Changed = Rc<dyn Fn(&SliderValues, &mut SliderValueChangeDetails)>;
type Committed = Rc<dyn Fn(&SliderValues, &SliderValueCommitDetails)>;
/// Settings for the slider primitive.
#[derive(Clone)]
pub struct SliderOptions {
    /// The controlled value.
    pub value: Option<SliderValues>,
    /// Initial value and reset target.
    #[doc(alias = "defaultValue")]
    pub default_value: Option<SliderValues>,
    /// May cancel a proposed change.
    #[doc(alias = "onValueChange")]
    pub on_value_change: Option<Changed>,
    /// Runs once per completed edit.
    #[doc(alias = "onValueCommit")]
    pub on_value_commit: Option<Committed>,
    /// Lower endpoint.
    pub min: f64,
    /// Upper endpoint.
    pub max: f64,
    /// Increment from the lower bound.
    pub step: f64,
    /// Page or shifted arrow increment.
    #[doc(alias = "largeStep")]
    pub large_step: Option<f64>,
    /// Required distance expressed in steps.
    #[doc(alias = "minStepsBetweenThumbs")]
    pub min_steps_between_thumbs: f64,
    /// Vertical values increase upward.
    pub orientation: NumberOrientation,
    /// Where thumbs sit at either end.
    #[doc(alias = "thumbAlignment")]
    pub thumb_alignment: ThumbAlignment,
    /// Horizontal values increase leftward.
    pub rtl: bool,
    /// Prevents focus and submission.
    pub disabled: bool,
    /// Keeps focus and submission while refusing edits.
    #[doc(alias = "readOnly")]
    pub read_only: bool,
    /// Marks the value as required.
    pub required: bool,
    /// Field name for submission.
    pub name: Option<SharedString>,
    /// Form identifier.
    pub form: Option<SharedString>,
    /// Localized formatting or a custom number formatter.
    pub format: Option<number::NumberFormat<'static>>,
    /// Number formatting locale.
    pub locale: Option<SharedString>,
    /// External controller.
    pub controller: Option<SliderController>,
    /// Enables primitive diagnostics.
    pub debug: bool,
}
impl Default for SliderOptions {
    fn default() -> Self {
        Self {
            value: None,
            default_value: None,
            on_value_change: None,
            on_value_commit: None,
            min: 0.,
            max: 100.,
            step: 1.,
            large_step: None,
            min_steps_between_thumbs: 0.,
            orientation: Default::default(),
            thumb_alignment: Default::default(),
            rtl: false,
            disabled: false,
            read_only: false,
            required: false,
            name: None,
            form: None,
            format: None,
            locale: None,
            controller: None,
            debug: false,
        }
    }
}
impl std::fmt::Debug for SliderOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SliderOptions")
            .field("value", &self.value)
            .field("range", &self.range())
            .finish_non_exhaustive()
    }
}
impl SliderOptions {
    fn range(&self) -> StepRange {
        StepRange {
            min: self.min,
            max: self.max,
            step: if self.step > 0. { self.step } else { 1. },
        }
    }
    fn bounds(&self, v: &[f64], i: usize) -> (f64, f64) {
        let gap = self.min_steps_between_thumbs * self.range().step;
        let end = number::max_on_grid(self.range());
        let lo = number::clamp(
            i.checked_sub(1)
                .and_then(|n| v.get(n))
                .map_or(self.min, |v| v + gap),
            self.min,
            end,
        );
        (
            lo,
            number::clamp(v.get(i.saturating_add(1)).map_or(end, |v| v - gap), lo, end),
        )
    }
    fn format(&self, v: f64) -> String {
        let opts;
        let format = match self.format {
            Some(f @ number::NumberFormat::Custom(_)) => f,
            other => {
                opts = match other {
                    Some(number::NumberFormat::Options(o)) => o.clone(),
                    _ => Default::default(),
                }
                .with_step_precision(self.range().step);
                number::NumberFormat::Options(&opts)
            }
        };
        number::format_number(Some(v), self.locale.as_deref(), Some(format))
    }
    fn percent(&self, v: f64) -> f64 {
        if self.max > self.min {
            (((v - self.min) / (self.max - self.min)).clamp(0., 1.) * 1e6).round() / 1e4
        } else {
            0.
        }
    }
    fn change(
        &self,
        v: &SliderValues,
        d: &mut ChangeDetails<Reason, InputEvent>,
        thumb: Option<usize>,
    ) {
        if let Some(cb) = &self.on_value_change {
            let mut change = SliderValueChangeDetails {
                thumb,
                details: d.clone(),
            };
            cb(v, &mut change);
            if change.canceled() {
                d.cancel();
            }
        }
    }
    fn locked(&self) -> bool {
        self.disabled || self.read_only
    }
}
/// Persistent value and form reset baseline.
#[derive(Clone, Debug, PartialEq)]
pub struct SliderStore {
    value: SliderValues,
    initial: SliderValues,
}
#[derive(Debug)]
struct Edit {
    start: SliderValues,
    index: Option<usize>,
    reason: Reason,
    event: Option<InputEvent>,
}
#[derive(Debug)]
struct Gesture {
    edit: Edit,
    release: Option<InputEvent>,
    track: Bounds<Pixels>,
    offset: f64,
    stack: (usize, usize),
}
/// Slider behavior shared by every part.
#[derive(Debug)]
pub struct SliderApi {
    context: PrimitiveContext<Self>,
    value: Change<SliderStore, (), SliderValues>,
    last: Cell<Option<usize>>,
    keys: RefCell<Option<Edit>>,
    gesture: RefCell<Option<Gesture>>,
    locked_edit: RefCell<Option<Edit>>,
    drag: RefCell<Option<DragBinding>>,
}
/// The slider definition.
pub type SliderPrimitive = SliderApi;
impl Primitive for SliderApi {
    const NAME: &'static str = "slider";
    type Options = SliderOptions;
    type State = SliderStore;
    type Key = ();
    fn options() -> PropSchema {
        Self::options()
    }
    fn slots() -> SlotFactory<Self> {
        Self::slots()
    }
    fn controller(o: &SliderOptions) -> Option<Controller<Self>> {
        o.controller.as_ref().map(|c| c.0.clone())
    }
    fn project(
        o: &SliderOptions,
        held: &SliderStore,
    ) -> crate::kernel::StatePatch<SliderStore, ()> {
        let mut patch = crate::kernel::StatePatch::default();
        if o.value.is_some() || o.min <= o.max {
            let v = o
                .value
                .clone()
                .unwrap_or_else(|| held.value.clone())
                .normalized(o);
            patch.set((), |s: &mut SliderStore| &mut s.value, v);
        }
        patch
    }
    fn controlled(o: &Self::Options, mut visit: impl FnMut(&'static str, bool, bool)) {
        visit("value", o.value.is_some(), o.default_value.is_some());
    }

    fn state(o: &SliderOptions) -> SliderStore {
        let value = o
            .value
            .clone()
            .or_else(|| o.default_value.clone())
            .unwrap_or(o.min.into())
            .normalized(o);
        let initial = o
            .default_value
            .clone()
            .unwrap_or_else(|| value.clone())
            .normalized(o);
        SliderStore { value, initial }
    }
    fn setup(context: &PrimitiveContext<Self>) -> Self {
        let value = create_change(
            context.store().clone(),
            (),
            |s| &s.value,
            |s, v| s.value = v,
        );
        let o = context.options();
        value.sync(o.value.clone().map(|v| v.normalized(&o)));
        Self {
            context: context.clone(),
            value,
            last: Default::default(),
            keys: Default::default(),
            gesture: Default::default(),
            locked_edit: Default::default(),
            drag: Default::default(),
        }
    }
    fn sync(&self, _: &SliderOptions, ctx: &PrimitiveContext<Self>) {
        let o = ctx.options();
        self.value.sync(o.value.clone().map(|v| v.normalized(&o)));
        let mut state = ctx.store().get();
        if o.value.is_none() && o.min <= o.max {
            state.value = state.value.normalized(&o);
        }
        if let Some(v) = o.default_value.clone() {
            state.initial = v.normalized(&o);
        }
        if state != ctx.store().get() {
            ctx.store().update(vec![()], true, |s| *s = state);
        }
        if o.locked()
            && let Some(g) = self.gesture.take()
        {
            if let Some(drag) = self.drag.borrow().as_ref() {
                drag.stop();
            }
            self.locked_edit.replace(Some(g.edit));
        }
    }
}
impl SliderApi {
    /// Option names for adapters.
    #[must_use]
    pub fn options() -> PropSchema {
        PropSchema::default()
            .with("value", PropKind::Value)
            .with("defaultValue", PropKind::Value)
            .with("format", PropKind::Value)
            .with("controller", PropKind::Value)
            .with("onValueChange", PropKind::Callback)
            .with("onValueCommit", PropKind::Callback)
            .with("min", PropKind::Number)
            .with("max", PropKind::Number)
            .with("step", PropKind::Number)
            .with("largeStep", PropKind::Number)
            .with("minStepsBetweenThumbs", PropKind::Number)
            .with("orientation", PropKind::String)
            .with("thumbAlignment", PropKind::String)
            .with("name", PropKind::String)
            .with("form", PropKind::String)
            .with("locale", PropKind::String)
            .with("disabled", PropKind::Boolean)
            .with("readOnly", PropKind::Boolean)
            .with("required", PropKind::Boolean)
            .with("debug", PropKind::Boolean)
    }
    /// Current value in the shape provided at creation.
    #[must_use]
    #[doc(alias = "getValue")]
    pub fn get_value(&self) -> SliderValues {
        self.context.store().get().value
    }
    /// Proposes a snapped and sorted value.
    #[doc(alias = "setValue")]
    pub fn set_value(
        &self,
        value: impl Into<SliderValues>,
        details: SliderChangeOptions,
        cx: &mut App,
    ) -> bool {
        let o = self.context.options();
        if o.locked() {
            return false;
        }
        let next = value.into().snapped(&o).shaped(&self.get_value(), o.min);
        self.request(
            next,
            details.reason.unwrap_or(Reason::Imperative),
            details.event,
            None,
            cx,
        )
    }
    /// Focuses a thumb, defaulting to the first.
    pub fn focus(&self, index: Option<usize>, window: &mut Window, cx: &mut App) {
        if !self.context.options().disabled
            && let Some(h) = self
                .context
                .parts()
                .get("thumb", &index.unwrap_or_default().to_string())
        {
            h.focus().focus(window, cx);
        }
    }
    fn propose(
        &self,
        value: SliderValues,
        details: EventDetails<Reason, InputEvent>,
        thumb: Option<usize>,
    ) -> bool {
        let o = self.context.options();
        self.value.request(value, details, |v, d| {
            o.change(v, d, thumb);
            #[cfg(debug_assertions)]
            crate::kernel::dev::events::Write {
                component: Self::NAME,
                id: self.context.id(),
                key: "value",
                reason: d.reason.into(),
                source: d.source,
            }
            .change(serde_json::json!(v), d.canceled(), o.value.is_some());
        })
    }

    fn request(
        &self,
        value: SliderValues,
        reason: Reason,
        event: Option<InputEvent>,
        thumb: Option<usize>,
        cx: &mut App,
    ) -> bool {
        let o = self.context.options();
        let prev = self.get_value();
        let details = interaction(reason, event);
        let accepted = self.propose(value, details.clone(), thumb);
        if accepted {
            if thumb.is_some() {
                self.last.set(thumb);
            }
            self.context.notify(cx);
            if let Some(binding) = o.controller.as_ref().and_then(|c| c.1.as_ref()) {
                binding::changed(binding, prev, self.get_value(), thumb, &details, cx);
            }
        }
        accepted
    }
    fn commit(&self, edit: Edit, cx: &mut App) {
        let v = self.get_value();
        let o = self.context.options();
        if edit.start == v {
            if let Some(binding) = o.controller.as_ref().and_then(|c| c.1.as_ref()) {
                binding::end_edit(binding, cx);
            }
            return;
        }
        let details = SliderValueCommitDetails {
            thumb: edit.index,
            details: interaction(edit.reason, edit.event),
        };
        #[cfg(debug_assertions)]
        crate::kernel::dev::events::Write {
            component: Self::NAME,
            id: self.context.id(),
            key: "value",
            reason: details.reason.into(),
            source: details.source,
        }
        .commit(serde_json::json!(v));
        if let Some(cb) = &o.on_value_commit {
            crate::kernel::with_source(details.source, || cb(&v, &details));
        }
        if let Some(binding) = o.controller.as_ref().and_then(|c| c.1.as_ref()) {
            binding::committed(binding, edit.start, v, &details, cx);
        }
    }
    fn adjust(
        &self,
        i: usize,
        target: f64,
        reason: Reason,
        event: Option<InputEvent>,
        cx: &mut App,
    ) -> bool {
        let o = self.context.options();
        if o.locked() {
            return false;
        }
        let mut v = self.get_value();
        v.move_thumb(i, target, &o);
        self.request(v, reason, event, Some(i), cx)
    }
}
fn interaction(reason: Reason, event: Option<InputEvent>) -> EventDetails<Reason, InputEvent> {
    let source = if reason == Reason::AccessibilityAdjust {
        ChangeSource::Virtual
    } else {
        ChangeOptions {
            reason: Some(reason.into()),
            event: event.clone(),
        }
        .resolve(ChangeReason::Imperative)
        .source
    };
    EventDetails {
        reason,
        event,
        source,
    }
}
/// A handle to a mounted slider.
#[derive(Clone, Debug, Default)]
pub struct SliderController(
    Controller<SliderApi>,
    Option<gpui::WeakEntity<SliderBinding>>,
);
/// Creates an unattached slider controller.
#[must_use]
#[doc(alias = "createSliderController")]
pub fn create_slider_controller() -> SliderController {
    SliderController(create_controller(), None)
}
impl SliderController {
    /// Reads the mounted slider.
    #[must_use]
    #[doc(alias = "getValue")]
    pub fn get_value(&self) -> Option<SliderValues> {
        self.0.instance().map(|p| p.get_value())
    }
    /// Asks the mounted slider to change.
    #[doc(alias = "setValue")]
    pub fn set_value(
        &self,
        value: impl Into<SliderValues>,
        options: SliderChangeOptions,
        cx: &mut App,
    ) -> bool {
        self.0
            .instance()
            .is_some_and(|p| p.set_value(value, options, cx))
    }
    /// Focuses the requested thumb.
    pub fn focus(&self, index: Option<usize>, window: &mut Window, cx: &mut App) {
        if let Some(p) = self.0.instance() {
            p.api().focus(index, window, cx);
        }
    }
}
impl Control for PrimitiveInstance<SliderApi> {
    fn disabled(&self) -> bool {
        self.context.options().disabled
    }
    fn required(&self) -> bool {
        self.context.options().required
    }
    fn validity(&self) -> Validity {
        Validity::default()
    }
    fn entries(&self, data: &mut FormData) {
        if let Some(name) = &self.context.options().name {
            data.append(
                name.clone(),
                self.get_value()
                    .as_ref()
                    .iter()
                    .copied()
                    .map(submitted_number)
                    .collect::<Vec<_>>()
                    .join("/"),
            );
        }
    }
    fn focus(&self, w: &mut Window, cx: &mut App) {
        self.api().focus(None, w, cx);
    }
    fn is_focused(&self, w: &Window, _: &App) -> bool {
        self.context
            .parts()
            .all("thumb")
            .iter()
            .any(|h| h.focus().is_focused(w))
    }
    fn part(&self) -> Option<std::rc::Rc<crate::kernel::PartHandle>> {
        self.context.parts().first("root")
    }

    fn bounds(&self) -> Option<Bounds<Pixels>> {
        Control::part(self)?.bounds()
    }
    fn reset(&self, _: &mut Window, cx: &mut App) {
        let o = self.context.options();
        if o.value.is_none() || o.default_value.is_some() {
            self.request(self.get().initial, Reason::Reset, None, None, cx);
        }
    }
}

fn submitted_number(value: f64) -> String {
    if value == 0.0 {
        return "0".to_string();
    }
    if value.is_finite() && value.abs() >= 1e21 {
        return format!("{value:e}").replace('e', "e+");
    }
    if value.abs() < 1e-6 {
        return format!("{value:e}");
    }
    value.to_string()
}
#[cfg(all(test, any(not(sdk_focus), sdk_focus = "slider")))]
mod tests;

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "slider")))]
mod assertions;
