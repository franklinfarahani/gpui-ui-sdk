use super::{PaneAxis, PaneContent};
use crate::agent::{Control, State};
use crate::platform::ValueStorage;
use gpui::accesskit::{Action, ActionData, Role};
use gpui::{
    Context, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement, IntoElement,
    KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels,
    Render, SharedString, StatefulInteractiveElement, Styled, Task, TouchDragEvent, TouchPhase,
    Window, canvas, div, px, relative, rgb,
};
use serde_json::{Value, json};
use std::{cell::Cell, collections::BTreeMap, rc::Rc, time::Duration};

const HANDLE_WIDTH: f32 = 8.;
const LAYOUT_EPSILON: f32 = 0.0001;

/// Panel content and constraints expressed as percentages of available panel space.
#[derive(Debug)]
pub struct ResizablePanel {
    /// Accessible panel name.
    pub label: SharedString,
    /// Live GPUI content.
    pub content: PaneContent,
    /// Initial size percentage. Unspecified sizes share the remaining space.
    pub default_size: Option<f32>,
    /// Minimum size while expanded.
    pub min_size: f32,
    /// Maximum size while expanded.
    pub max_size: f32,
    /// Size while collapsed, or absent when the panel cannot collapse.
    pub collapsed_size: Option<f32>,
    /// Whether the panel bars resizing through its adjacent splitters.
    pub disabled: bool,
}

impl ResizablePanel {
    /// Creates a flexible panel with no minimum beyond zero.
    pub fn new(label: impl Into<SharedString>, content: PaneContent) -> Self {
        Self {
            label: label.into(),
            content,
            default_size: None,
            min_size: 0.,
            max_size: 100.,
            collapsed_size: None,
            disabled: false,
        }
    }

    fn limits(&self) -> (f32, f32) {
        let min = self.min_size.clamp(0., 100.);
        (min, self.max_size.clamp(min, 100.))
    }
}

/// A panel size in percentage points, logical GPUI pixels, or rems.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ResizableSize {
    /// Percentage of available panel space, excluding splitters.
    Percent(f32),
    /// Logical length on the group's main axis.
    Pixels(Pixels),
    /// Multiple of the window’s root font size.
    Rems(f32),
}

impl ResizableSize {
    fn resolve(self, space: Pixels, rem: Pixels) -> Option<f32> {
        match self {
            Self::Percent(value) => Some(value),
            Self::Rems(value) => Self::Pixels(rem * value).resolve(space, rem),
            Self::Pixels(value) => (space > px(0.))
                .then(|| (f64::from(f32::from(value)) / f64::from(f32::from(space)) * 100.) as f32),
        }
        .filter(|value| value.is_finite())
    }

    fn is_valid(self) -> bool {
        match self {
            Self::Percent(value) => (0. ..=100.).contains(&value),
            Self::Rems(value) => value.is_finite() && value >= 0.,
            Self::Pixels(value) => value >= px(0.) && value < px(f32::INFINITY),
        }
    }
}

/// Unit-aware bounds for an expanded or collapsed panel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ResizablePanelBounds {
    /// Minimum size while expanded.
    pub min: ResizableSize,
    /// Maximum size while expanded.
    pub max: ResizableSize,
    /// Size while collapsed, or absent when the panel cannot collapse.
    pub collapsed: Option<ResizableSize>,
}

impl Default for ResizablePanelBounds {
    fn default() -> Self {
        Self {
            min: ResizableSize::Percent(0.),
            max: ResizableSize::Percent(100.),
            collapsed: None,
        }
    }
}

impl ResizablePanelBounds {
    fn resolve(self, space: Pixels, rem: Pixels) -> (f32, f32, Option<f32>) {
        let min = self.min.resolve(space, rem).unwrap_or(0.).clamp(0., 100.);
        let max = self
            .max
            .resolve(space, rem)
            .unwrap_or(100.)
            .clamp(min, 100.);
        let collapsed = self
            .collapsed
            .and_then(|size| size.resolve(space, rem))
            .map(|size| size.clamp(0., min));
        (min, max, collapsed)
    }

    fn needs_measurement(self) -> bool {
        [Some(self.min), Some(self.max), self.collapsed]
            .into_iter()
            .flatten()
            .any(|size| matches!(size, ResizableSize::Pixels(_) | ResizableSize::Rems(_)))
    }
}

/// Unit-aware initial size and bounds for a panel.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ResizablePanelSizing {
    /// Initial size. Panels without a default share the remaining space.
    pub default_size: Option<ResizableSize>,
    /// Constraints applied as the group is measured or resized.
    pub bounds: ResizablePanelBounds,
}

/// Cause of a proposed layout change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayoutReason {
    /// Pointer or touch movement, release, or cancellation.
    Drag,
    /// Arrow, endpoint or accessibility adjustment.
    StepKey,
    /// A splitter collapses or expands an adjacent panel.
    Collapse,
    /// Double-click returns a splitter to its starting position.
    HandleReset,
    /// Panel constraints or measured space changed.
    Resize,
    /// An explicit layout assignment.
    Imperative,
}

type LayoutFilter = Box<dyn Fn(&[f32], LayoutReason) -> bool>;

/// A resize update or a completed user transaction.
#[derive(Clone, Debug, PartialEq)]
pub struct ResizableLayout {
    /// All panel size percentages in visual order.
    pub sizes: Vec<f32>,
    /// True when a drag finishes or a discrete adjustment completes.
    pub committed: bool,
}

/// A layout notification with the cause of the change or commit.
#[derive(Clone, Debug, PartialEq)]
pub struct ResizableLayoutChange {
    /// The layout proposed or committed.
    pub layout: ResizableLayout,
    /// The interaction that produced the notification.
    pub reason: LayoutReason,
}

#[derive(Debug)]
struct Drag {
    splitter: usize,
    touch: bool,
    start: Pixels,
    initial: Vec<f32>,
    restore_sizes: Vec<Option<f32>>,
    available: Pixels,
    requested: Option<Vec<f32>>,
}

/// Panels separated by draggable, focusable splitters.
pub struct Resizable {
    axis: PaneAxis,
    rtl: bool,
    panels: Vec<ResizablePanel>,
    sizes: Vec<f32>,
    panel_sizing: Vec<ResizablePanelSizing>,
    measured_space: Pixels,
    rem_size: Pixels,
    use_measured_defaults: bool,
    initial_layout: Vec<f32>,
    pending_initial_layout: Option<Vec<f32>>,
    pending_pixel_bounds: bool,
    restore_sizes: Vec<Option<f32>>,
    focus: FocusHandle,
    handles: Vec<FocusHandle>,
    disabled: bool,
    locked_handles: Vec<bool>,
    drag: Option<Drag>,
    controlled: bool,
    filter: Option<LayoutFilter>,
    pending_commit: Option<(Vec<f32>, LayoutReason, Task<()>)>,
    keyboard: Option<(Vec<f32>, Vec<f32>)>,
    changed_bounds: BTreeMap<usize, Option<f32>>,
    blur: Vec<gpui::Subscription>,
    activation: Option<gpui::Subscription>,
    step: f32,
    large_step: f32,
    storage: Option<(Entity<ValueStorage>, String, String)>,
}

impl std::fmt::Debug for Resizable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Resizable")
            .field("axis", &self.axis)
            .field("rtl", &self.rtl)
            .field("panels", &self.panels)
            .field("sizes", &self.sizes)
            .field("panel_sizing", &self.panel_sizing)
            .field("measured_space", &self.measured_space)
            .field("rem_size", &self.rem_size)
            .field("use_measured_defaults", &self.use_measured_defaults)
            .field("initial_layout", &self.initial_layout)
            .field("pending_initial_layout", &self.pending_initial_layout)
            .field("pending_pixel_bounds", &self.pending_pixel_bounds)
            .field("restore_sizes", &self.restore_sizes)
            .field("focus", &self.focus)
            .field("handles", &self.handles)
            .field("disabled", &self.disabled)
            .field("locked_handles", &self.locked_handles)
            .field("drag", &self.drag)
            .field("controlled", &self.controlled)
            .field("pending_commit", &self.pending_commit)
            .field("keyboard", &self.keyboard)
            .field("changed_bounds", &self.changed_bounds)
            .field("blur", &self.blur)
            .field("activation", &self.activation)
            .field("step", &self.step)
            .field("large_step", &self.large_step)
            .field("storage", &self.storage)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<ResizableLayout> for Resizable {}
impl EventEmitter<ResizableLayoutChange> for Resizable {}

impl Resizable {
    /// Creates a split view with the given axis and panel definitions.
    pub fn new(axis: PaneAxis, panels: Vec<ResizablePanel>, cx: &mut Context<Self>) -> Self {
        let panels = panels
            .into_iter()
            .map(|panel| {
                let sizing = ResizablePanelSizing {
                    default_size: panel.default_size.map(ResizableSize::Percent),
                    bounds: ResizablePanelBounds {
                        min: ResizableSize::Percent(panel.min_size),
                        max: ResizableSize::Percent(panel.max_size),
                        collapsed: panel.collapsed_size.map(ResizableSize::Percent),
                    },
                };
                (panel, sizing)
            })
            .collect();
        Self::new_with_sizing(axis, panels, cx)
    }

    /// Creates a split view using explicit percentage or pixel sizing for each panel.
    /// Pixel sizes resolve once the view has positive space for its panels.
    pub fn new_with_sizing(
        axis: PaneAxis,
        panels: Vec<(ResizablePanel, ResizablePanelSizing)>,
        cx: &mut Context<Self>,
    ) -> Self {
        let (mut panels, panel_sizing): (Vec<_>, Vec<_>) = panels.into_iter().unzip();
        for (panel, sizing) in panels.iter_mut().zip(&panel_sizing) {
            (panel.min_size, panel.max_size, panel.collapsed_size) =
                sizing.bounds.resolve(px(0.), px(16.));
        }
        let count = panels.len();
        let use_measured_defaults = panel_sizing.iter().any(|sizing| {
            sizing.bounds.needs_measurement()
                || matches!(
                    sizing.default_size,
                    Some(ResizableSize::Pixels(_) | ResizableSize::Rems(_))
                )
        });
        let handles = (0..count.saturating_sub(1))
            .map(|index| {
                cx.focus_handle()
                    .tab_stop(!panels[index].disabled && !panels[index + 1].disabled)
            })
            .collect();
        let mut view = Self {
            axis,
            rtl: false,
            panels,
            sizes: Self::default_layout(&panel_sizing, px(0.), px(16.)),
            panel_sizing,
            measured_space: px(0.),
            rem_size: px(16.),
            use_measured_defaults,
            initial_layout: Vec::new(),
            pending_initial_layout: None,
            pending_pixel_bounds: false,
            restore_sizes: vec![None; count],
            focus: cx.focus_handle(),
            handles,
            disabled: false,
            locked_handles: vec![false; count.saturating_sub(1)],
            drag: None,
            controlled: false,
            filter: None,
            pending_commit: None,
            keyboard: None,
            changed_bounds: BTreeMap::new(),
            blur: Vec::new(),
            activation: None,
            step: 1.,
            large_step: 10.,
            storage: None,
        };
        view.normalize();
        view.initial_layout.clone_from(&view.sizes);
        view
    }

    fn default_layout(sizing: &[ResizablePanelSizing], space: Pixels, rem: Pixels) -> Vec<f32> {
        let defaults: Vec<_> = sizing
            .iter()
            .map(|panel| {
                panel
                    .default_size
                    .and_then(|size| size.resolve(space, rem))
                    .map(|size| size.clamp(0., 100.))
            })
            .collect();
        let specified: f32 = defaults.iter().flatten().sum();
        let missing = defaults.iter().filter(|size| size.is_none()).count();
        let share = (100. - specified).max(0.) / missing.max(1) as f32;
        defaults
            .into_iter()
            .map(|size| size.unwrap_or(share))
            .collect()
    }

    /// Returns the current layout as panel size percentages.
    #[must_use]
    pub fn layout(&self) -> &[f32] {
        &self.sizes
    }

    /// Reject a proposed layout by returning false. Acknowledgments from a controlled
    /// owner and initial layout restoration bypass the filter.
    #[must_use]
    pub fn with_layout_filter(
        mut self,
        filter: impl Fn(&[f32], LayoutReason) -> bool + 'static,
    ) -> Self {
        self.filter = Some(Box::new(filter));
        self
    }

    fn allows(&self, next: &[f32], reason: LayoutReason) -> bool {
        self.filter
            .as_ref()
            .is_none_or(|filter| filter(next, reason))
    }

    /// Sets panel percentages and redistributes remaining space within constraints.
    pub fn set_layout(&mut self, sizes: &[f32], cx: &mut Context<Self>) {
        if sizes.len() == self.sizes.len() && sizes.iter().all(|size| size.is_finite()) {
            if self.controlled {
                self.pending_initial_layout = None;
                self.use_measured_defaults = false;
                self.accept_layout(sizes, cx);
                return;
            }
            let old = std::mem::replace(&mut self.sizes, sizes.to_vec());
            self.normalize();
            if !self.allows(&self.sizes, LayoutReason::Imperative) {
                self.sizes = old;
                return;
            }
            self.pending_initial_layout = None;
            self.use_measured_defaults = false;
            self.restore_sizes.fill(None);
            self.save(cx);
            self.emit(true, LayoutReason::Imperative, cx);
        }
    }

    /// Resizes one panel through the adjacent splitter that comes closest
    /// to the target. Pixel targets require a measured group.
    pub fn resize_panel(&mut self, index: usize, size: ResizableSize, cx: &mut Context<Self>) {
        let Some((&current, target)) = self
            .sizes
            .get(index)
            .zip(size.resolve(self.measured_space, self.rem_size))
        else {
            return;
        };
        let next = self.panel_resize(index, current, target, 0.5);
        self.apply(next, true, LayoutReason::Imperative, cx);
    }

    fn panel_resize(&self, index: usize, current: f32, target: f32, threshold: f32) -> Vec<f32> {
        let mut next = self.sizes.clone();
        for (splitter, delta) in [
            (Some(index), target - current),
            (index.checked_sub(1), current - target),
        ] {
            let Some(splitter) = splitter.filter(|&i| i < self.handles.len()) else {
                continue;
            };
            let candidate = self.resize_at(&self.sizes, splitter, delta, threshold);
            if (candidate[index] - target).abs() + LAYOUT_EPSILON < (next[index] - target).abs() {
                next = candidate;
            }
        }
        next
    }

    /// Replaces a panel's percentage bounds and optional collapsed size. Changes
    /// in one GPUI update are fitted together. While dragging, the next movement
    /// or release applies them. A controlled layout receives a proposal.
    pub fn set_panel_bounds(
        &mut self,
        index: usize,
        min: f32,
        max: f32,
        collapsed: Option<f32>,
        cx: &mut Context<Self>,
    ) -> bool {
        if !(0.0..=100.).contains(&min)
            || !(min..=100.).contains(&max)
            || collapsed.is_some_and(|size| !(0.0..=min).contains(&size))
        {
            return false;
        }
        self.set_panel_size_bounds(
            index,
            ResizablePanelBounds {
                min: ResizableSize::Percent(min),
                max: ResizableSize::Percent(max),
                collapsed: collapsed.map(ResizableSize::Percent),
            },
            cx,
        )
    }

    /// Replaces a panel's bounds using percentages, pixels, or a mix of both.
    /// Mixed-unit bounds are ordered after they resolve against the panel space.
    pub fn set_panel_size_bounds(
        &mut self,
        index: usize,
        bounds: ResizablePanelBounds,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(sizing) = self.panel_sizing.get_mut(index) else {
            return false;
        };
        if sizing.bounds == bounds
            || !bounds.min.is_valid()
            || !bounds.max.is_valid()
            || bounds.collapsed.is_some_and(|size| !size.is_valid())
        {
            return false;
        }
        let needs_measurement = bounds.needs_measurement() || sizing.bounds.needs_measurement();
        sizing.bounds = bounds;
        if needs_measurement {
            self.pending_pixel_bounds = true;
            cx.notify();
            return true;
        }
        let schedule = self.changed_bounds.is_empty();
        self.resolve_bounds(index);
        if schedule {
            let view = cx.weak_entity();
            cx.defer(move |cx| {
                let _ = view.update(cx, |this, cx| {
                    if this.drag.is_none()
                        && !this.pending_pixel_bounds
                        && !this.changed_bounds.is_empty()
                    {
                        let next = this.fit_bounds(this.sizes.clone());
                        this.apply(next, false, LayoutReason::Resize, cx);
                    }
                    cx.notify();
                });
            });
        }
        true
    }

    fn resolve_bounds(&mut self, index: usize) {
        let bounds = self.panel_sizing[index]
            .bounds
            .resolve(self.measured_space, self.rem_size);
        let panel = &mut self.panels[index];
        if bounds != (panel.min_size, panel.max_size, panel.collapsed_size) {
            self.changed_bounds
                .entry(index)
                .or_insert(panel.collapsed_size.filter(|c| *c < panel.min_size));
            (panel.min_size, panel.max_size, panel.collapsed_size) = bounds;
        }
    }

    fn measure_space(&mut self, space: Pixels, rem: Pixels, cx: &mut Context<Self>) {
        if space <= px(0.)
            || (space == self.measured_space && rem == self.rem_size && !self.pending_pixel_bounds)
        {
            return;
        }
        self.measured_space = space;
        self.rem_size = rem;
        self.pending_pixel_bounds = false;
        for index in 0..self.panels.len() {
            self.resolve_bounds(index);
        }
        if std::mem::take(&mut self.use_measured_defaults) {
            self.changed_bounds.clear();
            self.sizes = Self::default_layout(&self.panel_sizing, space, rem);
            self.normalize();
            if let Some(saved) = self.pending_initial_layout.take() {
                self.restore_layout(saved);
            }
            self.initial_layout.clone_from(&self.sizes);
        } else if self.drag.is_none() && !self.changed_bounds.is_empty() {
            self.apply(self.sizes.clone(), false, LayoutReason::Resize, cx);
        }
        cx.notify();
    }

    fn fit_bounds(&mut self, mut next: Vec<f32>) -> Vec<f32> {
        for (&index, &prior) in &self.changed_bounds {
            let panel = &self.panels[index];
            if prior == Some(next[index]) {
                next[index] = panel.collapsed_size.unwrap_or(panel.limits().0);
            } else if panel.collapsed_size != Some(next[index]) {
                next[index] = Self::settle(panel, next[index], next[index], 0.5);
            }
        }
        if self.drag.is_none() {
            self.changed_bounds.clear();
        }
        let previous = std::mem::replace(&mut self.sizes, next);
        self.distribute_remaining();
        std::mem::replace(&mut self.sizes, previous)
    }

    /// Switches between owner-managed and internally managed layout.
    pub fn set_controlled(&mut self, controlled: bool) {
        if self.controlled != controlled {
            self.controlled = controlled;
            self.keyboard = None;
            self.pending_commit = None;
        }
    }

    fn accept_layout(&mut self, sizes: &[f32], cx: &mut Context<Self>) {
        let previous = self.sizes.clone();
        self.sizes.copy_from_slice(sizes);
        self.normalize();
        if Self::same_layout(&previous, &self.sizes) {
            return;
        }
        for (index, (panel, restore)) in self.panels.iter().zip(&mut self.restore_sizes).enumerate()
        {
            if panel.collapsed_size != Some(self.sizes[index]) {
                *restore = None;
            } else if panel.collapsed_size != Some(previous[index]) {
                restore.get_or_insert_with(|| {
                    self.drag.as_ref().map_or(previous[index], |drag| {
                        if panel.collapsed_size == Some(drag.initial[index]) {
                            previous[index]
                        } else {
                            drag.initial[index]
                        }
                    })
                });
            }
        }
        self.complete_pending(cx);
        cx.notify();
    }

    fn same_layout(left: &[f32], right: &[f32]) -> bool {
        left.iter()
            .zip(right)
            .all(|(left, right)| (left - right).abs() <= LAYOUT_EPSILON)
    }

    /// Restores and saves committed layouts under a group key and ordered panel IDs.
    ///
    /// Use stable, unique panel IDs in the same order as the panel definitions.
    /// Returns false if the IDs do not match the panels.
    ///
    /// # Panics
    ///
    /// Never in practice: it serializes the panel IDs to JSON, which can't fail
    /// for strings.
    pub fn set_auto_save(
        &mut self,
        storage: Entity<ValueStorage>,
        id: &str,
        panel_ids: &[&str],
        cx: &mut Context<Self>,
    ) -> bool {
        if panel_ids.len() != self.panels.len()
            || panel_ids
                .iter()
                .enumerate()
                .any(|(index, id)| panel_ids[..index].contains(id))
        {
            return false;
        }
        let key = format!("ui-sdk-resizable:{id}");
        let panel_key = serde_json::to_string(panel_ids).expect("string slices serialize");
        let layouts = storage.read(cx).get::<BTreeMap<String, Vec<f32>>>(&key);
        if !self.controlled
            && let Some(saved) = layouts.as_ref().and_then(|layouts| layouts.get(&panel_key))
            && saved.len() == self.sizes.len()
            && saved.iter().all(|size| size.is_finite())
        {
            if self.use_measured_defaults {
                self.pending_initial_layout = Some(saved.clone());
            } else {
                self.restore_layout(saved.clone());
                self.initial_layout.clone_from(&self.sizes);
            }
            cx.notify();
        }
        self.storage = Some((storage, key, panel_key));
        true
    }

    fn restore_layout(&mut self, saved: Vec<f32>) {
        let original = std::mem::replace(&mut self.sizes, saved);
        self.normalize();
        if (self.sizes.iter().sum::<f32>() - 100.).abs() > 0.01 {
            self.sizes = original;
            return;
        }
        for (index, restore) in self.restore_sizes.iter_mut().enumerate() {
            let collapsed = self.panels[index].collapsed_size;
            if collapsed != Some(self.sizes[index]) {
                *restore = None;
            } else if collapsed != Some(original[index]) {
                *restore = Some(original[index]);
            }
        }
    }

    /// Stops saving layouts to the previously bound storage.
    pub fn clear_auto_save(&mut self) {
        self.storage = None;
        self.pending_initial_layout = None;
    }

    /// Reverses horizontal layout and splitter input for right-to-left reading.
    pub fn set_rtl(&mut self, rtl: bool, cx: &mut Context<Self>) {
        if self.rtl != rtl {
            self.finish_drag(cx);
            self.finish_keys(cx);
            self.rtl = rtl;
            cx.notify();
        }
    }

    /// Sets the increments in percentage points for arrows and modified arrows.
    pub fn set_steps(&mut self, step: f32, large_step: f32) {
        if step.is_finite() && step > 0. {
            self.step = step;
        }
        if large_step.is_finite() && large_step > 0. {
            self.large_step = large_step;
        }
    }

    fn normalize(&mut self) {
        let total: f32 = self.sizes.iter().sum();
        let scale = if total.is_finite() && total > LAYOUT_EPSILON {
            100. / total
        } else {
            1.
        };
        for (panel, size) in self.panels.iter().zip(&mut self.sizes) {
            let scaled = *size * scale;
            *size = Self::settle(panel, scaled, scaled, 0.5);
        }
        self.distribute_remaining();
    }

    fn distribute_remaining(&mut self) {
        let mut remaining = 100. - self.sizes.iter().sum::<f32>();
        for (panel, size) in self.panels.iter().zip(&mut self.sizes) {
            if panel.collapsed_size == Some(*size) && *size < panel.limits().0 {
                continue;
            }
            let (min, max) = panel.limits();
            let change = remaining.clamp(min - *size, max - *size);
            *size += change;
            remaining -= change;
        }
        if remaining.abs() <= LAYOUT_EPSILON || self.sizes.is_empty() {
            return;
        }
        let target = self
            .panels
            .iter()
            .zip(&self.sizes)
            .rposition(|(panel, size)| {
                let next = size + remaining;
                let (min, max) = panel.limits();
                (min..=max).contains(&next) || panel.collapsed_size == Some(next)
            })
            .or_else(|| {
                self.panels
                    .iter()
                    .zip(&self.sizes)
                    .rposition(|(panel, size)| panel.collapsed_size != Some(*size))
            })
            .unwrap_or(self.sizes.len() - 1);
        self.sizes[target] += remaining;
    }

    /// Stops a live resize before removing the splitters from keyboard navigation.
    pub fn set_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        if self.disabled == disabled {
            return;
        }
        self.disabled = disabled;
        self.update_handles(cx);
    }

    /// Locks one boundary, including changes that would cascade through it.
    pub fn set_splitter_disabled(
        &mut self,
        index: usize,
        disabled: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(locked) = self.locked_handles.get_mut(index) else {
            return false;
        };
        if *locked == disabled {
            return false;
        }
        *locked = disabled;
        self.update_handles(cx);
        true
    }

    fn update_handles(&mut self, cx: &mut Context<Self>) {
        if self.drag.as_ref().is_some_and(|d| !self.usable(d.splitter)) {
            self.finish_drag(cx);
        }
        for i in 0..self.handles.len() {
            let enabled = self.usable(i);
            if !enabled && self.handles[i].tab_stop {
                self.finish_keys(cx);
            }
            self.handles[i] = self.handles[i].clone().tab_stop(enabled);
        }
        cx.notify();
    }

    fn usable(&self, splitter: usize) -> bool {
        !self.disabled
            && !self.locked_handles[splitter]
            && !self.panels[splitter].disabled
            && !self.panels[splitter + 1].disabled
    }

    fn limits(&self, splitter: usize) -> (f32, f32) {
        let min = self.resize_at(&self.sizes, splitter, -100., 1.)[splitter];
        let max = self.resize_at(&self.sizes, splitter, 100., 1.)[splitter];
        (min, max)
    }

    fn resize_at(&self, sizes: &[f32], splitter: usize, delta: f32, threshold: f32) -> Vec<f32> {
        let mut next = sizes.to_vec();
        if splitter >= self.handles.len()
            || !self.usable(splitter)
            || !delta.is_finite()
            || delta.abs() < 0.0001
        {
            return next;
        }
        let forward = delta > 0.;
        let pivot = if forward { splitter } else { splitter + 1 };
        let shrinking: Vec<_> = if forward {
            (splitter + 1..sizes.len())
                .take_while(|&index| self.usable(index - 1))
                .collect()
        } else {
            (0..=splitter)
                .rev()
                .take_while(|&index| self.usable(index))
                .collect()
        };
        let start = sizes[pivot];
        let room = self.panels[pivot].limits().1 - start;
        let capacity = shrinking
            .iter()
            .map(|&index| {
                let panel = &self.panels[index];
                (sizes[index] - panel.collapsed_size.unwrap_or(panel.limits().0)).max(0.)
            })
            .sum::<f32>();
        let asked = delta.abs().min(room).min(capacity);
        let wanted = Self::settle(&self.panels[pivot], start + asked, start, threshold) - start;
        if wanted <= 0.0001 {
            return next;
        }
        let mut given = 0.;
        for index in shrinking {
            let remaining = wanted - given;
            if remaining <= 0.0001 {
                break;
            }
            let panel = &self.panels[index];
            let size = sizes[index];
            let mut settled = Self::settle(panel, size - remaining, size, threshold).min(size);
            if given + size - settled > room + 0.0001 {
                settled = (size - remaining).max(panel.limits().0).min(size);
            }
            given += size - settled;
            next[index] = settled;
        }
        if given <= 0.0001 || start + given < self.panels[pivot].limits().0 - 0.0001 {
            return sizes.to_vec();
        }
        next[pivot] = start + given;
        next
    }

    fn settle(panel: &ResizablePanel, target: f32, current: f32, threshold: f32) -> f32 {
        let (min, max) = panel.limits();
        let Some(collapsed) = panel.collapsed_size.filter(|_| target < min) else {
            return target.clamp(min, max);
        };
        let span = min - collapsed;
        let opens = if current <= collapsed {
            target > collapsed + span * (1. - threshold)
        } else {
            target >= collapsed + span * threshold
        };
        if opens { min } else { collapsed }
    }

    fn save(&self, cx: &mut Context<Self>) {
        if let Some((storage, key, panel_key)) = &self.storage {
            storage.update(cx, |storage, cx| {
                let mut layouts = storage
                    .get::<BTreeMap<String, Vec<f32>>>(key)
                    .unwrap_or_default();
                layouts.insert(panel_key.clone(), self.sizes.clone());
                let _ = storage.set(key, layouts, cx);
            });
        }
    }

    fn finish_keys(&mut self, cx: &mut Context<Self>) {
        if let Some((initial, last)) = self.keyboard.take() {
            self.commit_when_accepted(&last, initial, LayoutReason::StepKey, cx);
            cx.notify();
        }
    }

    fn finish_drag(&mut self, cx: &mut Context<Self>) {
        if let Some(drag) = &self.drag
            && !self.changed_bounds.is_empty()
        {
            let latest = drag.requested.clone().unwrap_or_else(|| self.sizes.clone());
            self.apply(latest, false, LayoutReason::Drag, cx);
        }
        if let Some(drag) = self.drag.take() {
            self.changed_bounds.clear();
            if self.controlled {
                if let Some(next) = drag.requested {
                    self.commit_when_accepted(&next, drag.initial, LayoutReason::Drag, cx);
                }
            } else {
                self.commit_changed(&drag.initial, LayoutReason::Drag, cx);
            }
        }
    }

    fn commit_when_accepted(
        &mut self,
        next: &[f32],
        initial: Vec<f32>,
        reason: LayoutReason,
        cx: &mut Context<Self>,
    ) {
        if Self::same_layout(next, &self.sizes) {
            self.commit_changed(&initial, reason, cx);
        } else {
            self.pending_commit = Some((
                initial,
                reason,
                cx.spawn(async |view, cx| {
                    cx.background_executor()
                        .timer(Duration::from_millis(100))
                        .await;
                    let _ = view.update(cx, |this, cx| this.complete_pending(cx));
                }),
            ));
        }
    }

    fn complete_pending(&mut self, cx: &mut Context<Self>) {
        if let Some((initial, reason, _task)) = self.pending_commit.take() {
            self.commit_changed(&initial, reason, cx);
        }
    }

    fn commit_changed(&self, initial: &[f32], reason: LayoutReason, cx: &mut Context<Self>) {
        if !Self::same_layout(initial, &self.sizes) {
            self.save(cx);
            self.emit(true, reason, cx);
        }
    }

    fn cancel_drag(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(drag) = self.drag.take() else {
            return false;
        };
        let restored = if self.changed_bounds.is_empty() {
            drag.initial.clone()
        } else {
            self.fit_bounds(drag.initial.clone())
        };
        if !self.allows(&restored, LayoutReason::Drag) {
            self.commit_changed(&drag.initial, LayoutReason::Drag, cx);
            return true;
        }
        self.restore_sizes = drag.restore_sizes;
        if self.controlled {
            if self.sizes != restored || drag.requested.is_some() {
                Self::emit_layout(restored.clone(), false, LayoutReason::Drag, cx);
            }
            self.commit_when_accepted(&restored, drag.initial, LayoutReason::Drag, cx);
        } else if self.sizes != restored {
            self.sizes = restored;
            self.emit(false, LayoutReason::Drag, cx);
            self.commit_changed(&drag.initial, LayoutReason::Drag, cx);
        }
        true
    }

    fn emit_layout(sizes: Vec<f32>, committed: bool, reason: LayoutReason, cx: &mut Context<Self>) {
        let layout = ResizableLayout { sizes, committed };
        cx.emit(ResizableLayoutChange {
            layout: layout.clone(),
            reason,
        });
        cx.emit(layout);
    }

    fn emit(&self, committed: bool, reason: LayoutReason, cx: &mut Context<Self>) {
        Self::emit_layout(self.sizes.clone(), committed, reason, cx);
        cx.notify();
    }

    fn resize(
        &mut self,
        splitter: usize,
        target: f32,
        reason: LayoutReason,
        cx: &mut Context<Self>,
    ) {
        let next = self.resize_at(&self.sizes, splitter, target - self.sizes[splitter], 1.);
        self.apply(next, true, reason, cx);
    }

    fn apply(
        &mut self,
        next: Vec<f32>,
        committed: bool,
        reason: LayoutReason,
        cx: &mut Context<Self>,
    ) -> bool {
        let next = if self.changed_bounds.is_empty() {
            next
        } else {
            self.fit_bounds(next)
        };
        let current = self
            .drag
            .as_ref()
            .and_then(|d| d.requested.as_deref())
            .or_else(|| {
                (reason == LayoutReason::StepKey && !committed)
                    .then_some(self.keyboard.as_ref())
                    .flatten()
                    .map(|(_, last)| last.as_slice())
            })
            .unwrap_or(&self.sizes);
        if Self::same_layout(current, &next) {
            return true;
        }
        if !self.allows(&next, reason) {
            return false;
        }
        self.pending_commit = None;
        if reason == LayoutReason::StepKey && !committed {
            let initial = self
                .keyboard
                .take()
                .map_or_else(|| self.sizes.clone(), |(initial, _)| initial);
            self.keyboard = Some((initial, next.clone()));
        }
        if self.controlled {
            if let Some(drag) = &mut self.drag {
                drag.requested = Some(next.clone());
            }
            Self::emit_layout(next.clone(), false, reason, cx);
            if committed {
                self.commit_when_accepted(&next, self.sizes.clone(), reason, cx);
            }
            return true;
        }
        for (index, (&size, &previous)) in next.iter().zip(&self.sizes).enumerate() {
            let panel = &self.panels[index];
            if panel.collapsed_size == Some(size) && size != previous {
                self.restore_sizes[index].get_or_insert(previous);
            } else if panel.collapsed_size != Some(size) {
                self.restore_sizes[index] = None;
            }
        }
        self.sizes = next;
        if committed {
            self.save(cx);
        }
        self.emit(committed, reason, cx);
        true
    }

    fn reset_splitter(&mut self, splitter: usize, cx: &mut Context<Self>) {
        if self.panels[splitter..=splitter + 1]
            .iter()
            .any(|panel| panel.collapsed_size.is_some())
        {
            self.toggle(splitter, cx);
            return;
        }
        let previous = std::mem::replace(&mut self.sizes, self.initial_layout.clone());
        self.normalize();
        let target = self.sizes[..=splitter].iter().sum::<f32>();
        self.sizes = previous;
        let delta = target - self.sizes[..=splitter].iter().sum::<f32>();
        let next = self.resize_at(&self.sizes, splitter, delta, 1.);
        self.apply(next, true, LayoutReason::HandleReset, cx);
    }

    fn toggle(&mut self, splitter: usize, cx: &mut Context<Self>) {
        let index = if self.panels[splitter].collapsed_size.is_some() {
            splitter
        } else {
            splitter + 1
        };
        let panel = &self.panels[index];
        if let Some(collapsed) = panel.collapsed_size {
            let current = self.sizes[index];
            let target = if current <= collapsed {
                self.restore_sizes[index]
                    .unwrap_or(panel.limits().0)
                    .max(panel.limits().0)
            } else {
                collapsed
            };
            let target = if index == splitter {
                target
            } else {
                self.sizes[splitter] + current - target
            };
            self.resize(splitter, target, LayoutReason::Collapse, cx);
        }
    }
}

impl Resizable {
    fn requested_layout(&mut self, action: &str, args: &[Value]) -> Result<Vec<f32>, String> {
        if self.disabled {
            return Err("Resizable group is disabled".into());
        }
        let next = match (action, args) {
            ("setLayout", [Value::Array(sizes)]) if sizes.len() == self.panels.len() => {
                let sizes: Vec<_> = sizes
                    .iter()
                    .map(|size| {
                        size.as_f64()
                            .map(|size| size as f32)
                            .filter(|size| size.is_finite())
                    })
                    .collect::<Option<_>>()
                    .ok_or("Expected finite panel sizes")?;
                let old = std::mem::replace(&mut self.sizes, sizes);
                self.normalize();
                let next = std::mem::replace(&mut self.sizes, old);
                let mut difference = 0.;
                for (index, (&next, &current)) in next
                    .iter()
                    .zip(&self.sizes)
                    .enumerate()
                    .take(self.handles.len())
                {
                    difference += next - current;
                    if !self.usable(index) && difference.abs() > LAYOUT_EPSILON {
                        return Err("Layout moves a locked splitter".into());
                    }
                }
                next
            }
            ("collapse" | "expand", [panel]) => {
                let index = panel
                    .as_u64()
                    .and_then(|i| usize::try_from(i).ok())
                    .or_else(|| {
                        panel.as_str().and_then(|name| {
                            self.panels
                                .iter()
                                .position(|panel| panel.label.as_ref() == name)
                        })
                    })
                    .filter(|&index| index < self.panels.len())
                    .ok_or("Expected a panel index or label")?;
                let panel = &self.panels[index];
                let collapsed = panel.collapsed_size.ok_or("Panel cannot collapse")?;
                let current = self.sizes[index];
                let expanding = action == "expand";
                if (current != collapsed) == expanding {
                    return Ok(self.sizes.clone());
                }
                let target = if expanding {
                    self.restore_sizes[index]
                        .or(panel.default_size)
                        .unwrap_or(panel.limits().0)
                        .max(panel.limits().0)
                } else {
                    collapsed
                };
                let next = self.panel_resize(index, current, target, 1.);
                if (next[index] != collapsed) != expanding {
                    return Err("Panel cannot move past its current constraints".into());
                }
                next
            }
            _ => return Err("Invalid resizable action or arguments".into()),
        };
        Ok(next)
    }
}

impl Control for Resizable {
    fn name(&self) -> (&str, &str) {
        ("resizable", "")
    }

    fn inspect(&self) -> State {
        State {
            value: json!(self.sizes),
            properties: [
                ("layout".into(), json!(self.sizes)),
                (
                    "orientation".into(),
                    json!(match self.axis {
                        PaneAxis::Horizontal => "horizontal",
                        PaneAxis::Vertical => "vertical",
                    }),
                ),
                ("disabled".into(), json!(self.disabled)),
                ("dragging".into(), json!(self.drag.is_some())),
            ]
            .into(),
            items: self
                .panels
                .iter()
                .map(|panel| panel.label.to_string())
                .collect(),
            actions: if self.disabled {
                vec![]
            } else {
                vec!["setLayout", "collapse", "expand"]
            },
            editing: self.drag.is_some() || self.keyboard.is_some(),
            ..State::default()
        }
    }

    fn apply(
        &mut self,
        action: &str,
        args: &[Value],
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let next = self.requested_layout(action, args)?;
        if self.controlled && !Self::same_layout(&self.sizes, &next) {
            return Err("A controlled layout requires a window to await its owner".into());
        }
        if !self.apply(next, true, LayoutReason::Imperative, cx) {
            return Err("Layout change was refused".into());
        }
        Ok(())
    }

    fn apply_in(
        &mut self,
        action: &str,
        args: &[Value],
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Option<Task<Result<(), String>>>, String> {
        let next = self.requested_layout(action, args)?;
        if !self.apply(next.clone(), true, LayoutReason::Imperative, cx) {
            return Err("Layout change was refused".into());
        }
        if Self::same_layout(&self.sizes, &next) {
            return Ok(None);
        }
        Ok(Some(cx.spawn(async move |view, cx| {
            for _ in 0..=100 {
                if view
                    .read_with(cx, |view, _| Self::same_layout(&view.sizes, &next))
                    .map_err(|_| "Panel group was removed")?
                {
                    return Ok(());
                }
                cx.background_executor()
                    .timer(Duration::from_millis(10))
                    .await;
            }
            Err("The owner did not apply the requested layout".into())
        })))
    }

    fn restore(&mut self, value: &Value, cx: &mut Context<Self>) -> Result<(), String> {
        Control::apply(self, "setLayout", std::slice::from_ref(value), cx)
    }
}

impl Focusable for Resizable {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.handles
            .iter()
            .find(|handle| handle.tab_stop)
            .unwrap_or(&self.focus)
            .clone()
    }
}

impl Render for Resizable {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = crate::theme::Palette::get(cx);
        if self.activation.is_none() {
            self.activation = Some(cx.observe_window_activation(window, |this, window, cx| {
                if !window.is_window_active() {
                    this.finish_drag(cx);
                    this.finish_keys(cx);
                }
            }));
        }
        for handle in &self.handles[self.blur.len()..] {
            self.blur
                .push(cx.on_blur(handle, window, |this, _, cx| this.finish_keys(cx)));
        }
        let axis = self.axis;
        let reversed = self.rtl && axis == PaneAxis::Horizontal;
        let direction_sign = if reversed { -1. } else { 1. };
        let available = Rc::new(Cell::new(px(0.)));
        let measured = available.clone();
        let handles_width = px(HANDLE_WIDTH * self.handles.len() as f32);
        let motion = cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
            if let Some(drag) = &this.drag
                && !drag.touch
            {
                if event.pressed_button == Some(MouseButton::Left) {
                    let delta = (axis.coordinate(event.position) - drag.start) / drag.available;
                    let next = this.resize_at(
                        &drag.initial,
                        drag.splitter,
                        100. * delta * direction_sign,
                        0.5,
                    );
                    this.apply(next, false, LayoutReason::Drag, cx);
                    cx.stop_propagation();
                } else {
                    this.finish_drag(cx);
                }
            }
        });
        let release = cx.listener(|this, event: &MouseUpEvent, _, cx| {
            if event.button == MouseButton::Left
                && this.drag.as_ref().is_some_and(|drag| !drag.touch)
            {
                this.finish_drag(cx);
            }
        });
        let last_space = self.measured_space;
        let last_rem = self.rem_size;
        let pending_bounds = self.pending_pixel_bounds;
        let view = cx.weak_entity();
        let measure = canvas(
            move |bounds, window, cx| {
                let space = (axis.dimension(bounds.size) - handles_width).max(px(0.));
                measured.set(space);
                let rem = window.rem_size();
                if space > px(0.) && (space != last_space || rem != last_rem || pending_bounds) {
                    window.defer(cx, move |_, cx| {
                        let _ = view.update(cx, |this, cx| this.measure_space(space, rem, cx));
                    });
                }
            },
            move |_, (), window, _| {
                window.on_mouse_event(move |event, phase, window, cx| {
                    if phase.capture() {
                        motion(event, window, cx);
                    }
                });
                window.on_mouse_event(move |event, phase, window, cx| {
                    if phase.capture() {
                        release(event, window, cx);
                    }
                });
            },
        )
        .absolute()
        .inset_0();
        let mut root = axis
            .flex(div())
            .relative()
            .size_full()
            .overflow_hidden()
            .child(measure);
        if reversed {
            root = root.flex_row_reverse();
        }
        for (index, (panel, portion)) in self.panels.iter().zip(&self.sizes).enumerate() {
            let element = div()
                .id(("panel", index))
                .role(Role::Group)
                .aria_label(panel.label.clone())
                .overflow_hidden()
                .min_w_0()
                .min_h_0()
                .flex_shrink_0()
                .flex_basis(px(0.))
                .flex_grow(*portion);
            let element = if panel.collapsed_size == Some(*portion) {
                element
            } else {
                element.child(panel.content.render(window, cx))
            };
            root = root.child(element);
            if index >= self.handles.len() {
                continue;
            }
            let (min, max) = self.limits(index);
            let enabled = self.usable(index);
            let measured = available.clone();
            let mut splitter = div()
                .id(("splitter", index))
                .track_focus(&self.handles[index])
                .focus(|style| style.bg(rgb(palette.accent)))
                .role(Role::Splitter)
                .aria_label(panel.label.clone())
                .aria_orientation(match axis {
                    PaneAxis::Horizontal => PaneAxis::Vertical.orientation(),
                    PaneAxis::Vertical => PaneAxis::Horizontal.orientation(),
                })
                .aria_min_numeric_value(f64::from(min))
                .aria_max_numeric_value(f64::from(max))
                .aria_numeric_value(f64::from(*portion))
                .flex_none()
                .bg(rgb(palette.border));
            if enabled {
                let touch_measured = measured.clone();
                let touch =
                    cx.listener(move |this, event: &TouchDragEvent, window, cx| {
                        match event.phase {
                            TouchPhase::Started
                                if this.usable(index)
                                    && this.drag.is_none()
                                    && touch_measured.get() > px(0.) =>
                            {
                                this.handles[index].focus(window, cx);
                                this.pending_commit = None;
                                this.drag = Some(Drag {
                                    splitter: index,
                                    touch: true,
                                    start: axis.coordinate(event.start_position),
                                    initial: this.sizes.clone(),
                                    restore_sizes: this.restore_sizes.clone(),
                                    available: touch_measured.get(),
                                    requested: None,
                                });
                                window.prevent_default();
                                cx.stop_propagation();
                            }
                            TouchPhase::Moved | TouchPhase::Ended | TouchPhase::Cancelled => {
                                let Some(drag) = this
                                    .drag
                                    .as_ref()
                                    .filter(|drag| drag.touch && drag.splitter == index)
                                else {
                                    return;
                                };
                                if event.phase == TouchPhase::Cancelled {
                                    this.finish_drag(cx);
                                } else {
                                    let delta = (axis.coordinate(event.position) - drag.start)
                                        / drag.available;
                                    let next = this.resize_at(
                                        &drag.initial,
                                        index,
                                        100. * delta * direction_sign,
                                        0.5,
                                    );
                                    this.apply(next, false, LayoutReason::Drag, cx);
                                    if event.phase == TouchPhase::Ended {
                                        this.finish_drag(cx);
                                    }
                                }
                                cx.stop_propagation();
                            }
                            _ => {}
                        }
                    });
                let touch_target = canvas(
                    |bounds, window, _| window.insert_hitbox(bounds, gpui::HitboxBehavior::Normal),
                    move |_, hitbox, window, _| {
                        window.on_mouse_event(move |event: &TouchDragEvent, phase, window, cx| {
                            if phase.bubble()
                                && (event.phase != TouchPhase::Started
                                    || (hitbox.is_hovered(window) && !window.default_prevented()))
                            {
                                touch(event, window, cx);
                            }
                        });
                    },
                )
                .absolute()
                .inset_0();
                splitter = splitter
                    .relative()
                    .child(touch_target)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                            if !this.usable(index) || this.drag.is_some() {
                                cx.stop_propagation();
                                return;
                            }
                            this.handles[index].focus(window, cx);
                            if event.click_count == 2 {
                                this.reset_splitter(index, cx);
                                cx.stop_propagation();
                                return;
                            }
                            let available = measured.get();
                            if available > px(0.) {
                                this.pending_commit = None;
                                this.drag = Some(Drag {
                                    splitter: index,
                                    touch: false,
                                    start: axis.coordinate(event.position),
                                    initial: this.sizes.clone(),
                                    restore_sizes: this.restore_sizes.clone(),
                                    available,
                                    requested: None,
                                });
                            }
                            cx.stop_propagation();
                        }),
                    )
                    .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| {
                        let key = &event.keystroke;
                        if key.key == "escape" && this.cancel_drag(cx) {
                            cx.stop_propagation();
                            return;
                        }
                        if key.modifiers.alt || key.modifiers.platform || key.modifiers.control {
                            return;
                        }
                        let current = this
                            .keyboard
                            .as_ref()
                            .map_or(this.sizes.as_slice(), |(_, last)| last);
                        let delta = match key.key.as_str() {
                            "home" => {
                                this.panels[index]
                                    .collapsed_size
                                    .unwrap_or(this.panels[index].limits().0)
                                    - current[index]
                            }
                            "end" => this.panels[index].limits().1 - current[index],
                            "enter" => {
                                this.toggle(index, cx);
                                cx.stop_propagation();
                                return;
                            }
                            key_name => match axis.direction(key_name) {
                                Some(direction) => {
                                    let step = if key.modifiers.shift {
                                        this.large_step
                                    } else {
                                        this.step
                                    };
                                    direction as f32 * step * direction_sign
                                }
                                None => return,
                            },
                        };
                        let next = this.resize_at(current, index, delta, 1.);
                        this.apply(next, false, LayoutReason::StepKey, cx);
                        cx.stop_propagation();
                    }))
                    .on_key_up(cx.listener(move |this, event: &gpui::KeyUpEvent, _, cx| {
                        let key = event.keystroke.key.as_str();
                        if matches!(key, "home" | "end") || axis.direction(key).is_some() {
                            this.finish_keys(cx);
                        }
                    }))
                    .on_a11y_action(Action::SetValue, {
                        let entity = cx.weak_entity();
                        move |data, _, cx| {
                            if let Some(ActionData::NumericValue(value)) = data {
                                let _ = entity.update(cx, |this, cx| {
                                    this.resize(index, *value as f32, LayoutReason::StepKey, cx)
                                });
                            }
                        }
                    });
                for (action, direction) in [(Action::Increment, 1.), (Action::Decrement, -1.)] {
                    let entity = cx.weak_entity();
                    splitter = splitter.on_a11y_action(action, move |_, _, cx| {
                        let _ = entity.update(cx, |this, cx| {
                            this.resize(
                                index,
                                this.sizes[index] + direction * this.step,
                                LayoutReason::StepKey,
                                cx,
                            );
                        });
                    });
                }
            }
            if enabled {
                splitter = match axis {
                    PaneAxis::Horizontal => splitter.cursor_ew_resize(),
                    PaneAxis::Vertical => splitter.cursor_ns_resize(),
                };
            }
            root = root.child(match axis {
                PaneAxis::Horizontal => splitter.w(px(HANDLE_WIDTH)).h(relative(1.)),
                PaneAxis::Vertical => splitter.h(px(HANDLE_WIDTH)).w(relative(1.)),
            });
        }
        root.id("resizable").track_focus(&self.focus)
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "panes")))]
mod tests {
    use super::*;
    use gpui::{AppContext, TestAppContext, VisualTestContext};

    fn panel(label: &'static str) -> ResizablePanel {
        ResizablePanel::new(label, PaneContent::new(|_, _| div()))
    }

    #[test]
    fn resizable_resolves_native_units_and_clamps_bounds() {
        let rem = px(20.);
        assert_eq!(ResizableSize::Percent(30.).resolve(px(0.), rem), Some(30.));
        assert_eq!(
            ResizableSize::Pixels(px(200.)).resolve(px(800.), rem),
            Some(25.)
        );
        assert_eq!(ResizableSize::Rems(10.).resolve(px(800.), rem), Some(25.));
        assert_eq!(ResizableSize::Pixels(px(200.)).resolve(px(0.), rem), None);
        let bounds = ResizablePanelBounds {
            min: ResizableSize::Pixels(px(200.)),
            ..ResizablePanelBounds::default()
        };
        assert_eq!(bounds.resolve(px(0.), rem).0, 0.);
        let bounds = ResizablePanelBounds {
            min: ResizableSize::Percent(30.),
            max: ResizableSize::Percent(20.),
            collapsed: Some(ResizableSize::Percent(40.)),
        };
        assert_eq!(bounds.resolve(px(1000.), rem), (30., 30., Some(30.)));
    }

    #[gpui::test]
    fn repeated_splitter_keys_commit_one_observation_on_release(app: &mut TestAppContext) {
        use crate::agent::{Access, Agent, Observation, observe};
        let (view, cx) = app.add_window_view(|_, cx| {
            Resizable::new(PaneAxis::Horizontal, vec![panel("a"), panel("b")], cx)
        });
        let commits = Rc::new(std::cell::RefCell::new(Vec::new()));
        let (_agent, _sub) = cx.update(|window, cx| {
            view.read(cx).handles[0].clone().focus(window, cx);
            let agent = cx.new(|_| Agent::default());
            agent.update(cx, |agent, cx| agent.track(&view, Access::Interactive, cx));
            let log = commits.clone();
            let sub = observe(
                &agent,
                Observation::Committed,
                move |change, _| log.borrow_mut().push(change.clone()),
                cx,
            );
            (agent, sub)
        });
        cx.simulate_keystrokes("right right");
        assert!(commits.borrow().is_empty());
        cx.simulate_event(gpui::KeyUpEvent {
            keystroke: gpui::Keystroke::parse("right").unwrap(),
        });
        let log = commits.borrow();
        assert_eq!(log.len(), 1);
        assert_eq!(log[0].key, "layout");
        assert_eq!(log[0].previous, json!([50., 50.]));
        assert_eq!(log[0].value, json!([52., 48.]));
    }

    #[gpui::test]
    fn resizable_native_arrows_follow_axis_and_rtl(app: &mut TestAppContext) {
        for (axis, rtl, effective, ignored, expected) in [
            (PaneAxis::Horizontal, false, "right", "down", 51.),
            (PaneAxis::Horizontal, true, "right", "down", 49.),
            (PaneAxis::Vertical, true, "down", "right", 51.),
        ] {
            let (view, cx) = app.add_window_view(|_, cx| {
                let mut view = Resizable::new(axis, vec![panel("a"), panel("b")], cx);
                view.set_rtl(rtl, cx);
                view
            });
            cx.update(|window, app| view.read(app).handles[0].clone().focus(window, app));
            cx.simulate_keystrokes(ignored);
            assert_eq!(view.read_with(cx, |view, _| view.layout()[0]), 50.);
            cx.simulate_keystrokes(effective);
            assert_eq!(view.read_with(cx, |view, _| view.layout()[0]), expected);
        }
    }

    #[gpui::test]
    async fn controlled_layout_action_waits_for_owner(app: &mut TestAppContext) {
        let (view, cx) = app.add_window_view(|_, cx| {
            let mut view = Resizable::new(PaneAxis::Horizontal, vec![panel("A"), panel("B")], cx);
            view.set_controlled(true);
            view
        });
        let _owner = cx.update(|_, cx| {
            cx.subscribe(&view, |view, event: &ResizableLayout, cx| {
                if !event.committed {
                    view.update(cx, |view, cx| view.set_layout(&event.sizes, cx));
                }
            })
        });
        let result = view
            .update_in(cx, |view, window, cx| {
                view.apply_in("setLayout", &[json!([40, 60])], window, cx)
            })
            .unwrap()
            .unwrap();
        result.await.unwrap();
        assert_eq!(view.read_with(cx, |view, _| view.sizes.clone()), [40., 60.]);
    }

    #[gpui::test]
    fn resizable_agent_reports_rejected_proposals(app: &mut TestAppContext) {
        for controlled in [false, true] {
            let view = app.new(|cx| {
                let mut view =
                    Resizable::new(PaneAxis::Horizontal, vec![panel("A"), panel("B")], cx);
                view.controlled = controlled;
                view.with_layout_filter(move |_, _| controlled)
            });
            view.update(app, |view, cx| {
                assert!(Control::apply(view, "setLayout", &[json!([40, 60])], cx).is_err());
                assert_eq!(view.layout(), [50., 50.]);
            });
        }
    }

    #[gpui::test]
    fn resizable_agent_respects_locked_boundaries_and_restores_collapsed_size(
        app: &mut TestAppContext,
    ) {
        let view = app.new(|cx| {
            let mut left = panel("Left");
            left.default_size = Some(30.);
            left.min_size = 20.;
            left.collapsed_size = Some(0.);
            Resizable::new(PaneAxis::Horizontal, vec![left, panel("Right")], cx)
        });
        view.update(app, |view, cx| {
            assert_eq!(view.inspect().properties["layout"], json!([30., 70.]));
            view.set_splitter_disabled(0, true, cx);
            assert!(Control::apply(view, "setLayout", &[json!([40, 60])], cx).is_err());
            assert!(Control::apply(view, "collapse", &[json!("Left")], cx).is_err());
            assert_eq!(view.layout(), [30., 70.]);
            view.set_splitter_disabled(0, false, cx);
            Control::apply(view, "collapse", &[json!("Left")], cx).unwrap();
            assert_eq!(view.layout(), [0., 100.]);
            Control::apply(view, "expand", &[json!(0)], cx).unwrap();
            assert_eq!(view.layout(), [30., 70.]);
            Control::apply(view, "setLayout", &[json!([40, 60])], cx).unwrap();
            assert_eq!(view.layout(), [40., 60.]);
        });
    }

    #[gpui::test]
    fn resizable_moves_equal_space_and_observes_panel_limits(app: &mut TestAppContext) {
        let view =
            app.new(|cx| Resizable::new(PaneAxis::Horizontal, vec![panel("a"), panel("b")], cx));
        view.update(app, |view, _| {
            assert_eq!(view.resize_at(&[30., 70.], 0, 10., 0.5), [40., 60.]);
            assert_eq!(view.resize_at(&[30., 70.], 0, -10., 0.5), [20., 80.]);
            view.panels[0].max_size = 40.;
            assert_eq!(view.resize_at(&[20., 80.], 0, 50., 0.5), [40., 60.]);
            view.panels[0].min_size = 20.;
            assert_eq!(Resizable::settle(&view.panels[0], 5., 30., 0.5), 20.);
            view.panels[0].collapsed_size = Some(0.);
            view.panels[1].max_size = 75.;
            assert_eq!(view.resize_at(&[30., 70.], 0, -25., 0.5), [25., 75.]);
            view.panels[0].min_size = 30.;
            view.panels[1].min_size = 80.;
            view.panels[1].max_size = 100.;
            assert_eq!(view.resize_at(&[0., 100.], 0, 40., 0.5), [0., 100.]);
        });
    }

    #[gpui::test]
    fn mounted_panels_fit_new_bounds_and_preserve_collapse(app: &mut TestAppContext) {
        let view = app.new(|cx| {
            let mut first = panel("First");
            first.min_size = 10.;
            first.default_size = Some(20.);
            Resizable::new(PaneAxis::Horizontal, vec![first, panel("Second")], cx)
        });
        view.update(app, |v, cx| {
            assert!(v.set_panel_bounds(0, 40., 100., Some(0.), cx));
            assert_eq!(v.layout(), [20., 80.]);
        });
        view.update(app, |v, cx| {
            assert_eq!(v.layout(), [40., 60.]);
            v.toggle(0, cx);
            assert_eq!(v.layout(), [0., 100.]);
            assert!(v.set_panel_bounds(0, 40., 100., Some(10.), cx));
        });
        assert_eq!(view.read_with(app, |v, _| v.layout().to_vec()), [10., 90.]);
    }

    #[gpui::test]
    fn controlled_bounds_are_proposed_once_per_update(app: &mut TestAppContext) {
        let view = app.new(|cx| {
            let mut first = panel("First");
            first.default_size = Some(20.);
            let mut v = Resizable::new(PaneAxis::Horizontal, vec![first, panel("Second")], cx);
            v.set_controlled(true);
            v
        });
        let changes = Rc::new(std::cell::RefCell::new(Vec::new()));
        let capture = changes.clone();
        let _events = app.update(|cx| {
            cx.subscribe(&view, move |_, event: &ResizableLayout, _| {
                capture.borrow_mut().push(event.clone())
            })
        });
        view.update(app, |v, cx| {
            v.set_panel_bounds(0, 40., 100., None, cx);
            v.set_panel_bounds(1, 0., 50., None, cx);
            assert!(changes.borrow().is_empty());
        });
        assert_eq!(changes.borrow().len(), 1);
        assert_eq!(changes.borrow()[0].sizes, [50., 50.]);
        assert!(!changes.borrow()[0].committed);
        assert_eq!(view.read_with(app, |v, _| v.layout().to_vec()), [20., 80.]);
    }

    #[gpui::test]
    fn resizable_controlled_drag_commits_owner_layout_with_drag_reason(app: &mut TestAppContext) {
        let (view, cx) = app.add_window_view(|_, cx| {
            let mut first = panel("First");
            first.default_size = Some(20.);
            let mut view = Resizable::new(PaneAxis::Horizontal, vec![first, panel("Second")], cx);
            view.set_controlled(true);
            view
        });
        redraw(cx);
        let events = Rc::new(std::cell::RefCell::new(Vec::new()));
        let capture = events.clone();
        let _subscription = cx.update(|_, cx| {
            cx.subscribe(&view, move |_, event: &ResizableLayoutChange, _| {
                capture.borrow_mut().push(event.clone())
            })
        });
        let space = cx.update(|window, _| window.viewport_size().width - px(8.));
        let start = gpui::point(space * 0.2 + px(4.), px(20.));
        let end = start + gpui::point(space * 0.05, px(0.));
        let modifiers = gpui::Modifiers::default();

        cx.simulate_mouse_down(start, MouseButton::Left, modifiers);
        view.update(cx, |view, cx| {
            assert!(view.drag.is_some());
            view.set_panel_bounds(0, 40., 100., None, cx);
        });
        assert!(events.borrow().is_empty());
        cx.simulate_mouse_move(end, MouseButton::Left, modifiers);
        assert_eq!(events.borrow()[0].layout.sizes, [40., 60.]);

        view.update(cx, |view, cx| {
            view.set_layout(&[40., 60.], cx);
            view.set_panel_bounds(0, 50., 100., None, cx);
        });
        cx.simulate_mouse_up(end, MouseButton::Left, modifiers);
        assert_eq!(events.borrow()[1].layout.sizes, [50., 50.]);
        assert_eq!(
            view.read_with(cx, |view, _| view.layout().to_vec()),
            [40., 60.]
        );
        view.update(cx, |view, cx| view.set_layout(&[50., 50.], cx));
        let events = events.borrow();
        assert_eq!(events.len(), 3);
        assert_eq!(events[2].layout.sizes, [50., 50.]);
        assert_eq!(
            events
                .iter()
                .map(|event| (event.reason, event.layout.committed))
                .collect::<Vec<_>>(),
            [
                (LayoutReason::Drag, false),
                (LayoutReason::Drag, false),
                (LayoutReason::Drag, true)
            ]
        );
    }

    #[gpui::test]
    fn resizable_controlled_layout_applies_owner_changes_without_proposal(
        app: &mut TestAppContext,
    ) {
        let view = app.new(|cx| {
            let mut view = Resizable::new(
                PaneAxis::Horizontal,
                vec![panel("First"), panel("Second")],
                cx,
            );
            view.set_controlled(true);
            view.set_layout(&[60., 40.], cx);
            view
        });
        assert_eq!(
            view.read_with(app, |view, _| view.layout().to_vec()),
            [60., 40.]
        );
        view.update(app, |view, cx| view.set_layout(&[50.], cx));
        assert_eq!(
            view.read_with(app, |view, _| view.layout().to_vec()),
            [60., 40.]
        );
        view.update(app, |view, cx| view.set_layout(&[50., 50.], cx));
        assert_eq!(
            view.read_with(app, |view, _| view.layout().to_vec()),
            [50., 50.]
        );
    }

    #[gpui::test]
    fn resizable_splitter_bounds_and_collapse_thresholds(app: &mut TestAppContext) {
        let view = app.new(|cx| {
            let mut left = panel("Left");
            left.min_size = 20.;
            left.collapsed_size = Some(0.);
            Resizable::new(PaneAxis::Horizontal, vec![left, panel("Right")], cx)
        });
        view.update(app, |view, _| {
            assert_eq!(view.resize_at(&[30., 70.], 0, -15., 0.5), [20., 80.]);
            assert_eq!(view.resize_at(&[30., 70.], 0, -21., 0.5), [0., 100.]);
            assert_eq!(view.resize_at(&[0., 100.], 0, 5., 0.5), [0., 100.]);
            assert_eq!(view.resize_at(&[0., 100.], 0, 12., 0.5), [20., 80.]);
            assert_eq!(view.resize_at(&[20., 80.], 0, -1., 1.), [0., 100.]);
            assert_eq!(view.resize_at(&[0., 100.], 0, 1., 1.), [20., 80.]);
            assert_eq!(view.resize_at(&[30., 70.], 1, 10., 0.5), [30., 70.]);
        });
    }

    #[gpui::test]
    fn resizable_disabled_boundary_limits_both_resize_directions(app: &mut TestAppContext) {
        let view = app.new(|cx| {
            let mut second = panel("Second");
            second.min_size = 20.;
            let mut fourth = panel("Fourth");
            fourth.min_size = 10.;
            Resizable::new(
                PaneAxis::Horizontal,
                vec![panel("First"), second, panel("Third"), fourth],
                cx,
            )
        });
        view.update(app, |view, cx| {
            let layout = [20., 30., 30., 20.];
            view.set_layout(&layout, cx);
            assert!(view.set_splitter_disabled(1, true, cx));
            assert_eq!(view.resize_at(&layout, 0, 30., 0.5), [30., 20., 30., 20.]);
            assert_eq!(view.resize_at(&layout, 2, -40., 0.5), [20., 30., 0., 50.]);
            assert_eq!(
                view.resize_at(&[20., 30., 0., 50.], 2, -5., 0.5),
                [20., 30., 0., 50.]
            );
            assert_eq!(view.limits(0), (0., 30.));
            assert!(view.set_splitter_disabled(1, false, cx));
            assert_eq!(view.resize_at(&layout, 0, 30., 0.5), [50., 20., 10., 20.]);
            assert_eq!(view.limits(0), (0., 70.));
        });
    }

    #[gpui::test]
    fn middle_panel_uses_nearest_splitter_and_home_only_shrinks_its_own_panel(
        app: &mut TestAppContext,
    ) {
        let (view, cx) = app.add_window_view(|_, cx| {
            let mut panels = vec![panel("First"), panel("Middle"), panel("Last")];
            panels[2].min_size = 30.;
            let mut view = Resizable::new(PaneAxis::Horizontal, panels, cx);
            view.set_layout(&[30., 40., 30.], cx);
            view
        });
        view.update(cx, |view, cx| {
            view.resize_panel(1, ResizableSize::Percent(50.), cx);
            assert_eq!(view.layout(), [20., 50., 30.]);
            view.set_layout(&[30., 40., 30.], cx);
        });
        cx.update(|w, a| view.read(a).handles[1].clone().focus(w, a));
        cx.simulate_keystrokes("home");
        view.read_with(cx, |view, _| assert_eq!(view.layout(), [30., 0., 70.]));
    }

    #[gpui::test]
    fn resizable_imperative_panel_resize_survives_ignored_bounds_proposal(
        app: &mut TestAppContext,
    ) {
        let view = app.new(|cx| {
            let mut first = panel("First");
            first.min_size = 10.;
            first.default_size = Some(20.);
            let mut view = Resizable::new(PaneAxis::Horizontal, vec![first, panel("Second")], cx);
            view.set_controlled(true);
            view
        });
        let events = Rc::new(std::cell::RefCell::new(Vec::new()));
        let capture = events.clone();
        let _subscription = app.update(|cx| {
            cx.subscribe(&view, move |_, event: &ResizableLayoutChange, _| {
                capture.borrow_mut().push(event.clone())
            })
        });
        view.update(app, |view, cx| {
            view.set_panel_bounds(0, 40., 100., None, cx);
        });
        view.update(app, |view, cx| {
            assert_eq!(view.layout(), [20., 80.]);
            view.set_panel_bounds(0, 10., 100., None, cx);
        });
        view.update(app, |view, cx| {
            view.resize_panel(0, ResizableSize::Percent(40.), cx)
        });
        let events = events.borrow();
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].reason, LayoutReason::Resize);
        assert_eq!(events[1].reason, LayoutReason::Imperative);
        for event in events.iter() {
            assert_eq!(event.layout.sizes, [40., 60.]);
            assert!(!event.layout.committed);
        }
    }

    #[gpui::test]
    fn resizable_panel_resize_uses_the_adjacent_splitter(app: &mut TestAppContext) {
        let view = app.new(|cx| {
            Resizable::new(
                PaneAxis::Horizontal,
                vec![panel("First"), panel("Second"), panel("Third")],
                cx,
            )
        });
        view.update(app, |view, cx| {
            view.set_layout(&[30., 40., 30.], cx);
            view.resize_panel(0, ResizableSize::Percent(20.), cx);
            assert_eq!(view.layout(), [20., 50., 30.]);
            view.set_layout(&[30., 40., 30.], cx);
            view.resize_panel(2, ResizableSize::Percent(40.), cx);
            assert_eq!(view.layout(), [30., 30., 40.]);
        });
    }

    fn redraw(cx: &mut VisualTestContext) {
        cx.update(|window, app| window.draw(app).clear(app));
        cx.run_until_parked();
        cx.update(|window, app| window.draw(app).clear(app));
    }

    #[gpui::test]
    fn resizable_window_deactivation_commits_native_drag_once(app: &mut TestAppContext) {
        let (view, cx) = app.add_window_view(|_, cx| {
            Resizable::new(PaneAxis::Horizontal, vec![panel("a"), panel("b")], cx)
        });
        let commits = Rc::new(Cell::new(0));
        let capture = commits.clone();
        let _sub = cx.update(|_, cx| {
            cx.subscribe(&view, move |_, change: &ResizableLayout, _| {
                if change.committed {
                    capture.set(capture.get() + 1);
                }
            })
        });
        let width = cx.update(|window, app| {
            window.activate_window();
            window.draw(app).clear(app);
            window.viewport_size().width
        });
        let start = gpui::point(width / 2., px(10.));
        let end = start + gpui::point((width - px(8.)) * 0.1, px(0.));
        cx.simulate_mouse_down(start, MouseButton::Left, Default::default());
        cx.simulate_mouse_move(end, MouseButton::Left, Default::default());
        assert!(view.read_with(cx, |v, _| v.inspect().editing));
        cx.deactivate_window();
        assert!(!view.read_with(cx, |v, _| v.inspect().editing));
        cx.simulate_mouse_up(end, MouseButton::Left, Default::default());
        assert_eq!(commits.get(), 1);
        assert!((view.read_with(cx, |v, _| v.layout()[0]) - 60.).abs() < 0.001);
    }

    #[gpui::test]
    fn disabling_a_splitter_ends_its_drag_and_fits_changed_bounds(app: &mut TestAppContext) {
        for whole_group in [false, true] {
            let (view, cx) = app.add_window_view(|_, cx| {
                Resizable::new(PaneAxis::Horizontal, vec![panel("a"), panel("b")], cx)
            });
            let commits = Rc::new(Cell::new(0));
            let capture = commits.clone();
            let _sub = cx.update(|_, cx| {
                cx.subscribe(&view, move |_, change: &ResizableLayout, _| {
                    if change.committed {
                        capture.set(capture.get() + 1)
                    }
                })
            });
            let width = cx.update(|w, cx| {
                w.draw(cx).clear(cx);
                w.viewport_size().width
            });
            let start = gpui::point(width / 2., px(10.));
            let end = start + gpui::point((width - px(8.)) * 0.1, px(0.));
            cx.simulate_mouse_down(start, MouseButton::Left, Default::default());
            cx.simulate_mouse_move(end, MouseButton::Left, Default::default());
            view.update(cx, |v, cx| {
                assert!(v.drag.is_some());
                if whole_group {
                    v.set_panel_bounds(0, 70., 100., None, cx);
                    v.set_disabled(true, cx);
                } else {
                    v.set_splitter_disabled(0, true, cx);
                }
                assert!(!v.handles[0].tab_stop);
                assert!(v.drag.is_none());
            });
            cx.simulate_mouse_move(start, MouseButton::Left, Default::default());
            cx.simulate_mouse_up(start, MouseButton::Left, Default::default());
            let expected = if whole_group { 70. } else { 60. };
            assert!((view.read_with(cx, |v, _| v.layout()[0]) - expected).abs() < 0.001);
            assert_eq!(commits.get(), 1);
        }
    }

    #[gpui::test]
    fn layout_filter_can_veto_assignment_drag_and_constraints(app: &mut TestAppContext) {
        let reasons = Rc::new(std::cell::RefCell::new(Vec::new()));
        let capture = reasons.clone();
        let (view, cx) = app.add_window_view(|_, cx| {
            let mut a = panel("a");
            a.default_size = Some(20.);
            Resizable::new(PaneAxis::Horizontal, vec![a, panel("b")], cx).with_layout_filter(
                move |_, why| {
                    capture.borrow_mut().push(why);
                    false
                },
            )
        });
        let width = cx.update(|w, cx| {
            w.draw(cx).clear(cx);
            w.viewport_size().width
        });
        view.update(cx, |v, cx| v.set_layout(&[40., 60.], cx));
        let pointer = gpui::point((width - px(8.)) * 0.2 + px(4.), px(10.));
        cx.simulate_mouse_down(pointer, MouseButton::Left, Default::default());
        view.update(cx, |v, cx| {
            v.set_panel_bounds(0, 40., 100., None, cx);
        });
        cx.simulate_mouse_up(pointer, MouseButton::Left, Default::default());
        cx.simulate_keystrokes("right");
        assert_eq!(
            *reasons.borrow(),
            [
                LayoutReason::Imperative,
                LayoutReason::Drag,
                LayoutReason::StepKey
            ]
        );
        assert_eq!(view.read_with(cx, |v, _| v.layout().to_vec()), [20., 80.]);
    }

    #[gpui::test]
    fn saved_and_controlled_collapses_preserve_expanded_size(app: &mut TestAppContext) {
        let storage = app.update(crate::platform::ValueStorage::session);
        storage.update(app, |store, cx| {
            store
                .set(
                    "ui-sdk-resizable:split",
                    BTreeMap::from([(r#"["a","b"]"#.to_string(), vec![4., 96.])]),
                    cx,
                )
                .unwrap();
        });
        let view = app.new(|cx| {
            let mut view = Resizable::new_with_sizing(
                PaneAxis::Horizontal,
                vec![
                    (
                        panel("a"),
                        ResizablePanelSizing {
                            default_size: Some(ResizableSize::Percent(30.)),
                            bounds: ResizablePanelBounds {
                                min: ResizableSize::Percent(20.),
                                collapsed: Some(ResizableSize::Pixels(px(40.))),
                                ..Default::default()
                            },
                        },
                    ),
                    (panel("b"), Default::default()),
                ],
                cx,
            );
            view.set_auto_save(storage, "split", &["a", "b"], cx);
            view
        });
        view.update(app, |v, cx| {
            v.measure_space(px(1000.), px(16.), cx);
            assert_eq!(v.layout(), [4., 96.]);
            v.toggle(0, cx);
            assert_eq!(v.layout(), [30., 70.]);
            v.set_controlled(true);
            v.set_layout(&[4., 96.], cx);
            v.measure_space(px(500.), px(16.), cx);
            v.set_layout(&[8., 92.], cx);
            assert_eq!(v.restore_sizes[0], Some(30.));
            v.set_controlled(false);
            v.toggle(0, cx);
            assert_eq!(v.layout(), [30., 70.]);
        });
    }

    #[gpui::test]
    fn cancel_drag_fits_new_bounds_and_shrinking_past_midpoint_collapses(app: &mut TestAppContext) {
        let view = app.new(|cx| {
            Resizable::new_with_sizing(
                PaneAxis::Horizontal,
                vec![
                    (
                        panel("a"),
                        ResizablePanelSizing {
                            default_size: Some(ResizableSize::Percent(20.)),
                            bounds: ResizablePanelBounds {
                                min: ResizableSize::Pixels(px(100.)),
                                ..Default::default()
                            },
                        },
                    ),
                    (panel("b"), Default::default()),
                ],
                cx,
            )
        });
        view.update(app, |v, cx| {
            v.measure_space(px(1000.), px(16.), cx);
            v.drag = Some(Drag {
                splitter: 0,
                touch: false,
                start: px(200.),
                initial: v.sizes.clone(),
                restore_sizes: v.restore_sizes.clone(),
                available: px(1000.),
                requested: None,
            });
            v.measure_space(px(250.), px(16.), cx);
            assert!(v.cancel_drag(cx));
            assert_eq!(v.layout(), [40., 60.]);
            v.measure_space(px(1000.), px(16.), cx);
            v.reset_splitter(0, cx);
            assert_eq!(v.layout(), [20., 80.]);
            let mut bounds = v.panel_sizing[0].bounds;
            bounds.collapsed = Some(ResizableSize::Percent(0.));
            v.set_panel_size_bounds(0, bounds, cx);
            v.measure_space(px(200.), px(16.), cx);
            assert_eq!(v.layout(), [0., 100.]);
        });
    }

    #[gpui::test]
    fn pixel_minimum_tracks_native_panel_space(app: &mut TestAppContext) {
        let window = app.open_window(gpui::size(px(1008.), px(300.)), |_, cx| {
            Resizable::new_with_sizing(
                PaneAxis::Horizontal,
                vec![
                    (
                        panel("First"),
                        ResizablePanelSizing {
                            default_size: Some(ResizableSize::Pixels(px(300.))),
                            bounds: ResizablePanelBounds {
                                min: ResizableSize::Pixels(px(300.)),
                                ..Default::default()
                            },
                        },
                    ),
                    (panel("Second"), ResizablePanelSizing::default()),
                ],
                cx,
            )
        });
        let view = window.root(app).unwrap();
        let mut cx = VisualTestContext::from_window(window.into(), app);
        let cx = &mut cx;
        let changes = Rc::new(std::cell::RefCell::new(Vec::new()));
        let capture = changes.clone();
        let _events = cx.update(|_, cx| {
            cx.subscribe(&view, move |_, event: &ResizableLayout, _| {
                capture.borrow_mut().push(event.clone())
            })
        });
        redraw(cx);
        assert!(view.read_with(cx, |v, _| Resizable::same_layout(v.layout(), &[30., 70.])));
        assert!(changes.borrow().is_empty());
        cx.simulate_resize(gpui::size(px(608.), px(300.)));
        redraw(cx);
        assert_eq!(view.read_with(cx, |v, _| v.layout().to_vec()), [50., 50.]);
        assert_eq!(
            *changes.borrow(),
            [ResizableLayout {
                sizes: vec![50., 50.],
                committed: false
            }]
        );
    }

    #[gpui::test]
    fn pixel_bounds_and_native_resize_reconcile_together(app: &mut TestAppContext) {
        struct Group {
            width: Pixels,
            panels: Entity<Resizable>,
        }

        impl Render for Group {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div().w(self.width).h(px(200.)).child(self.panels.clone())
            }
        }

        let (group, cx) = app.add_window_view(|_, cx| Group {
            width: px(1008.),
            panels: cx.new(|cx| {
                Resizable::new_with_sizing(
                    PaneAxis::Horizontal,
                    vec![
                        (
                            panel("First"),
                            ResizablePanelSizing {
                                default_size: Some(ResizableSize::Percent(40.)),
                                bounds: ResizablePanelBounds {
                                    min: ResizableSize::Pixels(px(300.)),
                                    ..Default::default()
                                },
                            },
                        ),
                        (panel("Second"), ResizablePanelSizing::default()),
                    ],
                    cx,
                )
            }),
        });
        redraw(cx);
        let panels = group.read_with(cx, |group, _| group.panels.clone());
        assert_eq!(panels.read_with(cx, |v, _| v.layout().to_vec()), [40., 60.]);

        for (width, min, expected) in [(508., 100., 20.), (1008., 300., 30.)] {
            group.update(cx, |group, cx| {
                group.width = px(width);
                group.panels.update(cx, |v, cx| {
                    assert!(v.set_panel_size_bounds(
                        0,
                        ResizablePanelBounds {
                            min: ResizableSize::Pixels(px(min)),
                            ..Default::default()
                        },
                        cx,
                    ));
                    assert_eq!(v.layout(), [40., 60.]);
                });
                cx.notify();
            });
            redraw(cx);
            panels.read_with(cx, |v, _| {
                assert_eq!(v.layout(), [40., 60.]);
                assert!((v.limits(0).0 - expected).abs() < LAYOUT_EPSILON);
            });
        }
    }

    #[gpui::test]
    fn pixel_minimum_reconciles_when_native_drag_ends(app: &mut TestAppContext) {
        let window = app.open_window(gpui::size(px(1008.), px(300.)), |_, cx| {
            Resizable::new_with_sizing(
                PaneAxis::Horizontal,
                vec![
                    (
                        panel("First"),
                        ResizablePanelSizing {
                            default_size: Some(ResizableSize::Percent(20.)),
                            bounds: ResizablePanelBounds {
                                min: ResizableSize::Pixels(px(100.)),
                                ..Default::default()
                            },
                        },
                    ),
                    (panel("Second"), ResizablePanelSizing::default()),
                ],
                cx,
            )
        });
        let view = window.root(app).unwrap();
        let mut cx = VisualTestContext::from_window(window.into(), app);
        redraw(&mut cx);
        let events = Rc::new(std::cell::RefCell::new(Vec::new()));
        let capture = events.clone();
        let _subscription = cx.update(|_, cx| {
            cx.subscribe(&view, move |_, event: &ResizableLayout, _| {
                capture.borrow_mut().push(event.clone())
            })
        });
        let pointer = gpui::point(px(204.), px(30.));
        let mods = gpui::Modifiers::default();
        cx.simulate_mouse_down(pointer, MouseButton::Left, mods);
        cx.simulate_resize(gpui::size(px(258.), px(300.)));
        redraw(&mut cx);
        assert_eq!(view.read_with(&cx, |v, _| v.layout().to_vec()), [20., 80.]);
        assert!(events.borrow().is_empty());
        cx.simulate_mouse_up(pointer, MouseButton::Left, mods);
        assert_eq!(view.read_with(&cx, |v, _| v.layout().to_vec()), [40., 60.]);
        assert_eq!(
            *events.borrow(),
            [
                ResizableLayout {
                    sizes: vec![40., 60.],
                    committed: false
                },
                ResizableLayout {
                    sizes: vec![40., 60.],
                    committed: true
                },
            ]
        );
    }

    #[gpui::test]
    fn controlled_pixel_bounds_propose_again_after_an_ignored_resize(app: &mut TestAppContext) {
        let window = app.open_window(gpui::size(px(300.), px(1008.)), |_, cx| {
            let mut view = Resizable::new_with_sizing(
                PaneAxis::Vertical,
                vec![
                    (
                        panel("First"),
                        ResizablePanelSizing {
                            default_size: None,
                            bounds: ResizablePanelBounds {
                                max: ResizableSize::Pixels(px(500.)),
                                ..Default::default()
                            },
                        },
                    ),
                    (panel("Second"), ResizablePanelSizing::default()),
                ],
                cx,
            );
            view.set_controlled(true);
            view.set_layout(&[50., 50.], cx);
            view
        });
        let view = window.root(app).unwrap();
        let mut cx = VisualTestContext::from_window(window.into(), app);
        let events = Rc::new(std::cell::RefCell::new(Vec::new()));
        let capture = events.clone();
        let _subscription = cx.update(|_, cx| {
            cx.subscribe(&view, move |_, event: &ResizableLayout, _| {
                capture.borrow_mut().push(event.clone())
            })
        });
        redraw(&mut cx);
        assert_eq!(view.read_with(&cx, |v, _| v.layout().to_vec()), [50., 50.]);
        assert!(events.borrow().is_empty());
        cx.simulate_resize(gpui::size(px(300.), px(1258.)));
        redraw(&mut cx);
        assert_eq!(view.read_with(&cx, |v, _| v.layout().to_vec()), [50., 50.]);
        cx.simulate_resize(gpui::size(px(300.), px(2008.)));
        redraw(&mut cx);
        assert_eq!(view.read_with(&cx, |v, _| v.layout().to_vec()), [50., 50.]);
        assert!(events.borrow().iter().all(|event| !event.committed));
        assert_eq!(
            events
                .borrow()
                .iter()
                .map(|event| event.sizes.clone())
                .collect::<Vec<_>>(),
            [vec![40., 60.], vec![25., 75.]]
        );
        view.update(&mut cx, |v, cx| v.set_layout(&[25., 75.], cx));
        assert_eq!(view.read_with(&cx, |v, _| v.layout().to_vec()), [25., 75.]);
        assert_eq!(events.borrow().len(), 2);
    }

    #[gpui::test]
    fn saved_layout_restores_only_for_the_same_panel_order(app: &mut TestAppContext) {
        let path = std::env::temp_dir().join(format!(
            "gpui-resizable-{}-{}.json",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        app.update(|cx| {
            let store = ValueStorage::local(&path, cx).unwrap();
            let bind = |ids: [&str; 2], cx: &mut gpui::App| {
                cx.new(|cx| {
                    let mut first = panel("First");
                    first.min_size = 20.;
                    first.collapsed_size = Some(0.);
                    let mut view =
                        Resizable::new(PaneAxis::Horizontal, vec![first, panel("Second")], cx);
                    assert!(view.set_auto_save(store.clone(), "workspace", &ids, cx));
                    view
                })
            };
            let first = bind(["sidebar", "editor"], cx);
            first.update(cx, |view, cx| {
                view.set_layout(&[35., 65.], cx);
                view.toggle(0, cx);
            });
            let reordered = bind(["editor", "sidebar"], cx);
            assert_eq!(reordered.read(cx).layout(), &[50., 50.]);
            reordered.update(cx, |view, cx| view.set_layout(&[45., 55.], cx));
            let restored = bind(["sidebar", "editor"], cx);
            assert_eq!(restored.read(cx).layout(), &[0., 100.]);
            restored.update(cx, |view, cx| view.toggle(0, cx));
            assert_eq!(restored.read(cx).layout(), &[50., 50.]);
            assert_eq!(
                bind(["editor", "sidebar"], cx).read(cx).layout(),
                &[45., 55.]
            );
            let reopened = ValueStorage::local(&path, cx).unwrap();
            let saved = reopened
                .read(cx)
                .get::<BTreeMap<String, Vec<f32>>>("ui-sdk-resizable:workspace")
                .unwrap();
            assert_eq!(saved.len(), 2);
        });
        std::fs::remove_file(path).unwrap();
    }
}
