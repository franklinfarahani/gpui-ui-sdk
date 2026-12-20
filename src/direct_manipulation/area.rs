use super::*;
use crate::number::StepRange;

/// A point in the area's value units.
pub type AreaValue = Point;

/// A source of area changes and commits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AreaReason {
    /// A press on the surface.
    #[doc(alias = "track-press")]
    TrackPress,
    /// Pointer movement during a drag.
    #[doc(alias = "drag")]
    Drag,
    /// Keyboard navigation.
    #[doc(alias = "step-key")]
    StepKey,
    /// A programmatic change.
    #[doc(alias = "imperative")]
    Imperative,
}

/// Range, step, and optional accessible label for one axis.
#[derive(Clone, Debug, PartialEq)]
pub struct AreaAxis {
    /// Minimum value.
    pub min: f64,
    /// Maximum value.
    pub max: f64,
    /// Increment between values. Zero allows continuous values.
    pub step: f64,
    /// Accessible axis label.
    pub label: Option<String>,
}

impl Default for AreaAxis {
    fn default() -> Self {
        Self {
            min: 0.0,
            max: 1.0,
            step: 0.01,
            label: None,
        }
    }
}

impl AreaAxis {
    fn fraction(&self, value: f64) -> f64 {
        if self.min == self.max {
            0.0
        } else {
            (value - self.min) / (self.max - self.min)
        }
    }

    fn snap(&self, value: f64) -> f64 {
        StepRange::new(self.min, self.max, self.step.max(0.0)).map_or_else(
            || value.max(self.min).min(self.max),
            |range| range.snap(value),
        )
    }
}

type CommitHandler = Box<dyn FnMut(AreaValue, Change<'_, AreaReason>)>;

/// Area policy and change callbacks.
#[derive(Default)]
pub struct AreaOptions {
    /// Initial value. Use `Area::sync_value` after an owner update.
    pub value: AreaValue,
    /// Receives proposed snapped values and may reject them.
    pub set: Option<ChangeHandler<AreaValue, AreaReason>>,
    /// Resolves the horizontal axis. Defaults to a 0–1 range.
    pub x: Option<Box<dyn Fn() -> AreaAxis>>,
    /// Resolves the vertical axis. Defaults to a 0–1 range.
    pub y: Option<Box<dyn Fn() -> AreaAxis>>,
    /// Formats the accessible two-axis value.
    #[doc(alias = "valueText")]
    pub value_text: Option<Box<dyn Fn(AreaValue) -> String>>,
    /// Receives completed pointer or keyboard gestures.
    #[doc(alias = "onCommit")]
    pub on_commit: Option<CommitHandler>,
    /// Resolves whether user interaction is disabled.
    pub disabled: Option<Box<dyn Fn() -> bool>>,
}

impl std::fmt::Debug for AreaOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AreaOptions").finish_non_exhaustive()
    }
}

/// Native thumb placement. Each coordinate is a fraction of the surface extent.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AreaThumbStyle {
    /// Horizontal distance from the logical leading edge.
    pub inline_start: f64,
    /// Vertical distance from the top edge.
    pub top: f64,
    /// Value fractions, with y measured upward.
    pub fractions: Point,
}

/// Accessible slider properties for the native thumb.
#[derive(Clone, Debug, PartialEq)]
pub struct AreaThumbAttrs {
    /// Native accessibility role for the thumb.
    pub role: gpui::accesskit::Role,
    /// Whether the thumb participates in keyboard focus traversal.
    pub focusable: bool,
    /// Whether the thumb is disabled.
    pub disabled: bool,
    /// Accessible role description.
    pub role_description: &'static str,
    /// Minimum horizontal value.
    pub min: f64,
    /// Maximum horizontal value.
    pub max: f64,
    /// Current horizontal value.
    pub now: f64,
    /// Accessible description of both current values.
    pub text: String,
}

/// Two-dimensional bounded value selection.
#[derive(Debug)]
pub struct Area {
    value: AreaValue,
    options: AreaOptions,
    disabled: bool,
    gesture: Option<(Gesture, AreaReason)>,
}

/// Creates an area model from its initial value and interaction policy.
#[must_use]
#[doc(alias = "createArea")]
pub fn create_area(options: AreaOptions) -> Area {
    Area {
        value: options.value,
        options,
        disabled: false,
        gesture: None,
    }
}

impl Area {
    /// The current value.
    #[must_use]
    pub fn value(&self) -> AreaValue {
        self.value
    }

    /// Syncs the externally managed value and observes any disabled-state changes.
    pub fn sync_value(&mut self, value: AreaValue) {
        self.value = value;
        self.refresh();
    }

    /// Sets the local disabled state, committing the current drag if it becomes disabled.
    pub fn set_disabled(&mut self, disabled: bool) {
        self.disabled = disabled;
        self.refresh();
    }

    /// Ends a drag if the dynamic disabled policy now forbids interaction.
    pub fn refresh(&mut self) {
        if self.disabled() {
            self.cancel();
        }
    }

    fn disabled(&self) -> bool {
        self.disabled
            || self
                .options
                .disabled
                .as_ref()
                .is_some_and(|disabled| disabled())
    }

    fn axes(&self) -> (AreaAxis, AreaAxis) {
        (
            self.options
                .x
                .as_ref()
                .map_or_else(AreaAxis::default, |axis| axis()),
            self.options
                .y
                .as_ref()
                .map_or_else(AreaAxis::default, |axis| axis()),
        )
    }

    /// Sets the value on the axis grids.
    pub fn set(&mut self, value: AreaValue) -> bool {
        self.apply(value, Change::new(AreaReason::Imperative, None))
    }

    fn apply(&mut self, value: AreaValue, details: Change<'_, AreaReason>) -> bool {
        let (x, y) = self.axes();
        let value = Point {
            x: x.snap(value.x),
            y: y.snap(value.y),
        };
        if value == self.value
            || self
                .options
                .set
                .as_mut()
                .is_some_and(|set| !set(value, details))
        {
            return false;
        }
        self.value = value;
        true
    }

    fn at(&self, position: Point, area: Rect, rtl: bool) -> Point {
        let (x, y) = self.axes();
        let mut fx = if area.width() == 0.0 {
            0.0
        } else {
            (position.x - area.left) / area.width()
        };
        if rtl {
            fx = 1.0 - fx;
        }
        let fy = if area.height() == 0.0 {
            0.0
        } else {
            1.0 - (position.y - area.top) / area.height()
        };
        Point {
            x: x.min + fx.clamp(0.0, 1.0) * (x.max - x.min),
            y: y.min + fy.clamp(0.0, 1.0) * (y.max - y.min),
        }
    }

    /// Moves the thumb to the press. On acceptance the view should focus its thumb.
    /// Route each press once. A repeated primary press of the same kind recovers a lost release.
    pub fn pointerdown(&mut self, event: Pointer, area: Rect, rtl: bool) -> bool {
        if !can_start_or_recover_lost_release(
            self.gesture.as_ref().map(|(gesture, _)| gesture),
            event,
        ) {
            return false;
        }
        self.cancel();
        if self.disabled() {
            return false;
        }
        self.apply(
            self.at(event.position, area, rtl),
            Change::new(AreaReason::TrackPress, Some(Input::Pointer(event))),
        );
        self.gesture = Some((Gesture::new(event, true), AreaReason::TrackPress));
        true
    }

    /// Follows the captured pointer using the current surface bounds.
    ///
    /// # Panics
    ///
    /// Only on a broken internal invariant: the gesture stays active while it moves.
    pub fn pointer_move(&mut self, event: Pointer, area: Rect, rtl: bool) {
        self.refresh();
        let Some((gesture, _)) = &mut self.gesture else {
            return;
        };
        if !gesture.update(event) {
            return;
        }
        if self.apply(
            self.at(event.position, area, rtl),
            Change::new(AreaReason::Drag, Some(Input::Pointer(event))),
        ) {
            self.gesture.as_mut().unwrap().1 = AreaReason::Drag;
        }
    }

    /// Commits where the gesture ended, with the reason of its last change.
    ///
    /// # Panics
    ///
    /// Only on a broken internal invariant: the gesture was checked just before.
    pub fn pointer_up(&mut self, event: Pointer) {
        if self
            .gesture
            .as_ref()
            .is_none_or(|(gesture, _)| !gesture.matches(event))
        {
            return;
        }
        let (_, reason) = self.gesture.take().unwrap();
        self.commit(Change::new(reason, Some(Input::Pointer(event))));
    }

    /// Ends the gesture and commits the value reached so far.
    pub fn cancel(&mut self) {
        if let Some((gesture, _)) = &self.gesture {
            self.pointer_up(gesture.down);
        }
    }

    /// Discards the gesture without committing during view teardown.
    pub fn teardown(&mut self) {
        self.gesture = None;
    }

    fn commit(&mut self, details: Change<'_, AreaReason>) {
        if let Some(commit) = &mut self.options.on_commit {
            commit(self.value, details);
        }
    }

    /// Handles thumb arrow, Page Up/Down, Home and End keys.
    pub fn keydown(&mut self, event: &Keystroke, rtl: bool, prevented: bool) -> bool {
        let mods = event.modifiers;
        if prevented || self.disabled() || mods.alt || mods.control || mods.platform {
            return false;
        }
        let mut next = self.value;
        let (x, y) = self.axes();
        let times = if mods.shift { 10.0 } else { 1.0 };
        match event.key.as_str() {
            "left" | "right" => {
                let positive = (event.key == "right") != rtl;
                next.x += if positive {
                    x.step * times
                } else {
                    -x.step * times
                };
            }
            "up" => next.y += y.step * times,
            "down" => next.y -= y.step * times,
            "pageup" => next.y += (y.max - y.min) / 10.0,
            "pagedown" => next.y -= (y.max - y.min) / 10.0,
            "home" => next.x = x.min,
            "end" => next.x = x.max,
            _ => return false,
        }
        let details = Change::new(AreaReason::StepKey, Some(Input::Key(event)));
        if self.apply(next, details) {
            self.commit(details);
        }
        true
    }

    /// Value fractions with the vertical axis increasing upward.
    #[must_use]
    pub fn fractions(&self) -> Point {
        let (x, y) = self.axes();
        Point {
            x: x.fraction(self.value.x),
            y: y.fraction(self.value.y),
        }
    }

    /// Thumb position relative to the top and logical leading edge.
    #[must_use]
    #[doc(alias = "thumbStyle")]
    pub fn thumb_style(&self) -> AreaThumbStyle {
        let fractions = self.fractions();
        AreaThumbStyle {
            inline_start: (fractions.x * 10000.0).round() / 10000.0,
            top: ((1.0 - fractions.y) * 10000.0).round() / 10000.0,
            fractions,
        }
    }

    /// Accessible slider properties, with x as the numeric axis and both axes in the value text.
    #[must_use]
    #[doc(alias = "thumbAttrs")]
    pub fn thumb_attrs(&self) -> AreaThumbAttrs {
        let (x, y) = self.axes();
        let disabled = self.disabled();
        let text = self.options.value_text.as_ref().map_or_else(
            || {
                format!(
                    "{} {:.0}%, {} {:.0}%",
                    x.label.as_deref().unwrap_or("X"),
                    (x.fraction(self.value.x) * 100.0).round(),
                    y.label.as_deref().unwrap_or("Y"),
                    (y.fraction(self.value.y) * 100.0).round()
                )
            },
            |text| text(self.value),
        );
        AreaThumbAttrs {
            role: gpui::accesskit::Role::Slider,
            focusable: !disabled,
            disabled,
            role_description: "2D slider",
            min: x.min,
            max: x.max,
            now: self.value.x,
            text,
        }
    }
}
