//! A mounted native canvas to exercise the unstyled primitives together.

use super::*;
mod canvas_manipulation;
use crate::canvas::ViewportPadding;
use crate::canvas::{
    CanvasViewport, Viewport, ViewportChange, ViewportOptions, ViewportReason, create_viewport,
};
use crate::direct_manipulation::Pointer;
use crate::direct_manipulation::{
    Resize as BoxResize, ResizeBox, ResizeChange, ResizeDraft, ResizeHandle, ResizeLimits,
};
use crate::direct_manipulation::{ResizeReason, SnapGuide, create_resize, resize_box};
use canvas_manipulation::CanvasManipulation;

fn mouse(screen: Point) -> Pointer {
    Pointer::mouse(screen, Default::default())
}

impl BoxResize {
    fn pointer_move(
        &mut self,
        position: Point,
        scale: f64,
        shift: bool,
        limits: ResizeLimits,
        snap: impl FnOnce(&mut ResizeDraft),
    ) -> bool {
        let mut event = mouse(position);
        event.modifiers.shift = shift;
        self.drag_with(event, scale, limits, |_| {}, snap)
    }

    fn commit_on_grid(&mut self, step: f64) -> Option<ResizeChange> {
        self.finish_with(self.press.as_ref()?.gesture.last, step)
    }
}

fn message(change: &ResizeChange, label: &str) -> String {
    crate::direct_manipulation::resize_message(crate::direct_manipulation::ResizeMessage {
        key: &change.key,
        label,
        handle: change.handle,
        r#box: change.rect,
    })
}

const BOX_EDGE_HANDLES: [ResizeHandle; 8] = [
    ResizeHandle::N,
    ResizeHandle::E,
    ResizeHandle::S,
    ResizeHandle::W,
    ResizeHandle::Ne,
    ResizeHandle::Nw,
    ResizeHandle::Se,
    ResizeHandle::Sw,
];
const BOX_HANDLE_SIZE: f64 = 8.;

fn box_handle_offset(handle: ResizeHandle, width: f64, height: f64) -> Point {
    let (x, y) = handle.axes();
    Point {
        x: (x + 1.) * width / 2. - BOX_HANDLE_SIZE / 2.,
        y: (y + 1.) * height / 2. - BOX_HANDLE_SIZE / 2.,
    }
}

/// Native canvas surface combining viewport controls and arbitrary box handles.
#[derive(Debug)]
struct CanvasView {
    viewport: CanvasViewport,
    resize: BoxResize,
    focus: gpui::FocusHandle,
    handles: std::collections::BTreeMap<(String, ResizeHandle), gpui::FocusHandle>,
    surface: std::rc::Rc<std::cell::Cell<ResizeBox>>,
    pan_button: Option<gpui::MouseButton>,
    draw_key: Option<String>,
    manipulation: CanvasManipulation,
    options: CanvasResizeOptions,
    message: Option<String>,
    _activation: gpui::Subscription,
}

type BoxContent = Box<dyn Fn(&str, ResizeBox) -> gpui::AnyElement>;
type SnapBox = Box<dyn Fn(&mut ResizeDraft, gpui::Modifiers)>;

/// Configures box presentation and editing on a native canvas.
struct CanvasResizeOptions {
    /// Per-box constraints.
    limits: Box<dyn Fn(&str) -> ResizeLimits>,
    /// Returns whether the box can be manipulated interactively.
    enabled: Box<dyn Fn(&str) -> bool>,
    /// Accessible and visible box name.
    label: Box<dyn Fn(&str) -> String>,
    /// Optional custom world content inside each box.
    content: Option<BoxContent>,
    /// Optional snapping policy and guides.
    snap: Option<SnapBox>,
    /// Grid and arrow step in canvas units.
    step: f64,
    /// Shift-arrow and page step in canvas units.
    large_step: f64,
}

impl std::fmt::Debug for CanvasResizeOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CanvasResizeOptions")
            .field("step", &self.step)
            .field("large_step", &self.large_step)
            .finish_non_exhaustive()
    }
}

impl Default for CanvasResizeOptions {
    fn default() -> Self {
        Self {
            limits: Box::new(|_| ResizeLimits::default()),
            enabled: Box::new(|_| true),
            label: Box::new(str::to_owned),
            content: None,
            snap: None,
            step: 1.,
            large_step: 10.,
        }
    }
}

/// Reports changes to the visible resize preview and guides.
#[derive(Clone, Debug, PartialEq)]
struct ResizePreviewChanged(Option<ResizeDraft>);

impl gpui::EventEmitter<ResizePreviewChanged> for CanvasView {}
impl gpui::EventEmitter<ResizeChange> for CanvasView {}
impl gpui::EventEmitter<ViewportChange> for CanvasView {}

impl gpui::Focusable for CanvasView {
    fn focus_handle(&self, _: &gpui::App) -> gpui::FocusHandle {
        self.focus.clone()
    }
}

impl CanvasView {
    /// Creates a surface that fills its parent. Box content is positioned in canvas coordinates.
    fn new(
        viewport: Viewport,
        resize: BoxResize,
        options: CanvasResizeOptions,
        window: &mut gpui::Window,
        cx: &mut gpui::Context<Self>,
    ) -> Self {
        let surface = std::rc::Rc::new(std::cell::Cell::new(ResizeBox::default()));
        let focus = cx.focus_handle().tab_stop(true);
        cx.on_focus_out(&focus, window, |this, _, _, cx| {
            if this.viewport.space_held {
                this.viewport.set_space_held(false);
                cx.notify();
            }
        })
        .detach();
        let bounds = surface.clone();
        let mut controller = create_viewport(ViewportOptions {
            surface: Some(std::rc::Rc::new(move || Some(bounds.get()))),
            ..Default::default()
        });
        controller.set_viewport(viewport, ViewportReason::Imperative);
        Self {
            viewport: controller,
            resize,
            focus,
            handles: Default::default(),
            surface,
            pan_button: None,
            draw_key: None,
            manipulation: CanvasManipulation::default(),
            options,
            message: None,
            _activation: cx.observe_window_activation(window, |this, window, cx| {
                if !window.is_window_active() {
                    this.cancel(cx);
                }
            }),
        }
    }

    /// Enables drawing a named box on an empty-space primary press. Pass None to pan instead.
    fn set_draw_key(&mut self, key: Option<String>) {
        self.draw_key = key;
    }

    /// The committed boxes and any current preview.
    #[must_use]
    fn resize(&self) -> &BoxResize {
        &self.resize
    }

    /// Edits the viewport using its latest native surface bounds and emits any returned change.
    fn update_viewport(
        &mut self,
        update: impl FnOnce(&mut CanvasViewport) -> Option<ViewportChange>,
        cx: &mut gpui::Context<Self>,
    ) {
        let change = update(&mut self.viewport);
        self.viewport_changed(change, cx);
    }

    /// Sets a box directly and publishes the resize change.
    fn resize_to(&mut self, key: &str, rect: ResizeBox, cx: &mut gpui::Context<Self>) {
        let change = self.resize.resize_to(key, rect);
        self.resize_changed(change, cx);
    }

    fn viewport_changed(&mut self, change: Option<ViewportChange>, cx: &mut gpui::Context<Self>) {
        if let Some(change) = change {
            cx.emit(change);
            cx.notify();
        }
    }

    fn resize_changed(&mut self, change: Option<ResizeChange>, cx: &mut gpui::Context<Self>) {
        if let Some(change) = change {
            self.message = Some(message(&change, &(self.options.label)(&change.key)));
            cx.emit(change);
            cx.notify();
        }
    }

    fn cancel(&mut self, cx: &mut gpui::Context<Self>) {
        self.viewport.cancel();
        self.pan_button = None;
        let preview = self.resize.draft().is_some();
        self.resize.cancel();
        self.manipulation.cancel();
        if preview {
            cx.emit(ResizePreviewChanged(None));
        }
        cx.notify();
    }

    fn screen(position: gpui::Point<gpui::Pixels>) -> Point {
        Point {
            x: position.x.into(),
            y: position.y.into(),
        }
    }

    fn press_pan(&mut self, button: gpui::MouseButton, screen: Point) -> bool {
        if self.resize.press.is_none()
            && !self.manipulation.pointer_active()
            && self.viewport.pointer_down(0, screen, true)
        {
            self.pan_button = Some(button);
            true
        } else {
            false
        }
    }

    fn step_resize(
        &mut self,
        screen: Point,
        modifiers: gpui::Modifiers,
        cx: &mut gpui::Context<Self>,
    ) {
        let Some(press) = &self.resize.press else {
            return;
        };
        let limits = (self.options.limits)(&press.key);
        let snap = &self.options.snap;
        let event = Pointer {
            position: screen,
            modifiers,
            ..press.gesture.down
        };
        if self.resize.drag_with(
            event,
            self.viewport.get().zoom,
            limits,
            |draft| cx.emit(ResizePreviewChanged(Some(draft))),
            |draft| {
                if let Some(snap) = snap {
                    snap(draft, modifiers);
                }
            },
        ) {
            cx.emit(ResizePreviewChanged(
                self.resize.draft().map(std::borrow::Cow::into_owned),
            ));
            cx.notify();
        }
    }

    fn finish_resize(&mut self, cx: &mut gpui::Context<Self>) -> bool {
        let preview = self.resize.draft().is_some();
        let change = self.resize.commit_on_grid(self.options.step);
        if preview {
            cx.emit(ResizePreviewChanged(None));
            cx.notify();
        }
        self.resize_changed(change, cx);
        preview
    }

    fn handle_element(
        &mut self,
        key: &str,
        handle: ResizeHandle,
        cx: &mut gpui::Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        use gpui::{InteractiveElement, StatefulInteractiveElement, Styled, accesskit::Role, div};
        let focus = self
            .handles
            .entry((key.into(), handle))
            .or_insert_with(|| cx.focus_handle().tab_stop(true))
            .clone();
        let label = (self.options.label)(key);
        let cursor = self.resize.handle_attrs(handle);
        let id: gpui::SharedString = format!("{key}-{handle:?}").into();
        let pointer_key = key.to_owned();
        let keyboard_key = pointer_key.clone();
        div()
            .debug_selector(|| id.to_string())
            .id(id)
            .track_focus(&focus)
            .tab_stop(true)
            .role(Role::Group)
            .aria_label(format!("{label} {handle:?}"))
            .aria_description("Use arrow keys to adjust.")
            .cursor(cursor)
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                    if window.default_prevented() {
                        cx.stop_propagation();
                        return;
                    }
                    if this.viewport.space_held {
                        return;
                    }
                    if this.pan_button.is_none()
                        && !this.manipulation.pointer_active()
                        && (this.options.enabled)(&pointer_key)
                        && this
                            .resize
                            .pointerdown(&pointer_key, handle, Pointer::from(event))
                    {
                        focus.focus(window, cx);
                        cx.stop_propagation();
                    }
                }),
            )
            .on_key_down(cx.listener(move |this, event: &gpui::KeyDownEvent, _, cx| {
                let stroke = &event.keystroke;
                let modifiers = stroke.modifiers;
                if !(modifiers.control || modifiers.platform || modifiers.alt || modifiers.function)
                    && !this.manipulation.connection_active()
                    && (this.options.enabled)(&keyboard_key)
                    && stroke.key != "escape"
                {
                    let (handled, change) = this.resize.keydown_with(
                        stroke,
                        &keyboard_key,
                        handle,
                        Some((this.options.step, this.options.large_step)),
                        (this.options.limits)(&keyboard_key),
                    );
                    if handled {
                        this.resize_changed(change, cx);
                        cx.stop_propagation();
                    }
                }
            }))
    }
}

impl gpui::Render for CanvasView {
    fn render(
        &mut self,
        window: &mut gpui::Window,
        cx: &mut gpui::Context<Self>,
    ) -> impl gpui::IntoElement {
        use gpui::{
            CursorStyle, InteractiveElement, ParentElement, StatefulInteractiveElement, Styled,
            accesskit::Role, canvas, div, point, prelude::FluentBuilder, px, rgb,
        };
        let transform = self.viewport.get();
        let surface = self.surface.clone();
        let touch = cx.listener(Self::touch_manipulation);
        let movement = cx.listener(|this, event: &gpui::MouseMoveEvent, _, cx| {
            if this.manipulation.touch_start.is_some() {
                return;
            }
            let screen = Self::screen(event.position);
            if this.manipulation.pointer_active() {
                if event.pressed_button == Some(gpui::MouseButton::Left) {
                    this.manipulation.pointer_move(event.into());
                    cx.notify();
                } else {
                    this.cancel(cx);
                }
                cx.stop_propagation();
            } else if let Some(button) = this.pan_button {
                if event.pressed_button == Some(button) {
                    this.update_viewport(
                        |viewport| {
                            viewport.pointer_move(gpui::PlatformInput::MouseMove(event.clone()))
                        },
                        cx,
                    );
                    cx.stop_propagation();
                } else {
                    this.cancel(cx);
                }
            } else if this.resize.press.is_some() {
                if event.pressed_button != Some(gpui::MouseButton::Left) {
                    this.cancel(cx);
                    return;
                }
                this.step_resize(screen, event.modifiers, cx);
                cx.stop_propagation();
            }
        });
        let release = cx.listener(|this, event: &gpui::MouseUpEvent, _, cx| {
            if this.manipulation.touch_start.is_some() {
                return;
            }
            if event.button == gpui::MouseButton::Left && this.manipulation.pointer_active() {
                this.manipulation.pointer_up(
                    event.into(),
                    crate::kernel::InputEvent::MouseUp(event.clone()),
                );
                cx.notify();
                cx.stop_propagation();
            } else if this.pan_button == Some(event.button) {
                this.pan_button = None;
                if this.viewport.pointer_up(0) {
                    cx.stop_propagation();
                }
                cx.notify();
            } else if event.button == gpui::MouseButton::Left
                && this.resize.press.is_some()
                && this.finish_resize(cx)
            {
                cx.stop_propagation();
            }
        });
        let guides = self
            .resize
            .draft()
            .map(|draft| draft.guides.clone())
            .unwrap_or_default();
        let (draft, connection_preview) = self.manipulation.previews(transform, self.surface.get());
        let lasso_preview = draft.as_ref().map(|draft| draft.rect());
        let input_layer = canvas(
            move |bounds, window, _| {
                surface.set(ResizeBox {
                    x: bounds.origin.x.into(),
                    y: bounds.origin.y.into(),
                    width: bounds.size.width.into(),
                    height: bounds.size.height.into(),
                });
                window.insert_hitbox(bounds, gpui::HitboxBehavior::Normal)
            },
            move |bounds, hitbox, window, _| {
                window.on_mouse_event(move |event: &gpui::TouchDragEvent, phase, window, cx| {
                    let started = event.phase == gpui::TouchPhase::Started;
                    if (started
                        && phase.bubble()
                        && hitbox.is_hovered_at(event.start_position, window))
                        || (!started && phase.capture())
                    {
                        touch(event, window, cx);
                    }
                });
                window.on_mouse_event(move |event, phase, window, cx| {
                    if phase.capture() {
                        movement(event, window, cx);
                    }
                });
                window.on_mouse_event(move |event, phase, window, cx| {
                    if phase.capture() {
                        release(event, window, cx);
                    }
                });
                canvas_manipulation::paint_previews(
                    bounds,
                    window,
                    lasso_preview,
                    connection_preview,
                );
                for guide in guides {
                    let to_pixels = |p| {
                        let p = transform.to_screen(p);
                        bounds.origin + point(px(p.x as f32), px(p.y as f32))
                    };
                    let mut path = gpui::PathBuilder::stroke(px(1.));
                    path.move_to(to_pixels(Point {
                        x: guide.x1,
                        y: guide.y1,
                    }));
                    path.line_to(to_pixels(Point {
                        x: guide.x2,
                        y: guide.y2,
                    }));
                    if let Ok(path) = path.build() {
                        window.paint_path(path, rgb(0x145fc0));
                    }
                }
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();

        let mut root = div()
            .id("canvas-viewport")
            .track_focus(&self.focus)
            .tab_stop(true)
            .role(Role::Group)
            .aria_label("Canvas")
            .relative()
            .size_full()
            .overflow_hidden()
            .cursor(if self.viewport.is_panning() {
                CursorStyle::ClosedHand
            } else {
                CursorStyle::Arrow
            })
            .on_scroll(cx.listener(|this, event: &gpui::ScrollEvent, window, cx| {
                this.update_viewport(|viewport| viewport.wheel(event, window), cx);
                cx.stop_propagation();
            }))
            .on_pinch(cx.listener(|this, event: &gpui::PinchEvent, _, cx| {
                this.update_viewport(|viewport| viewport.pinch(event), cx);
                cx.stop_propagation();
            }))
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(|this, event: &gpui::MouseDownEvent, window, cx| {
                    this.focus.focus(window, cx);
                    let screen = Self::screen(event.position);
                    if this.manipulation.lasso.is_some() && !this.viewport.space_held {
                        if this.pan_button.is_none()
                            && this.resize.press.is_none()
                            && this.begin_lasso(Pointer::from(event))
                        {
                            cx.notify();
                            cx.stop_propagation();
                        }
                    } else if !this.viewport.space_held
                        && !this.manipulation.pointer_active()
                        && let Some(key) = &this.draw_key
                    {
                        if (this.options.enabled)(key)
                            && this.resize.surface_pointerdown(
                                key,
                                this.viewport.to_canvas(screen),
                                Pointer::from(event),
                            )
                        {
                            cx.stop_propagation();
                        }
                    } else {
                        this.press_pan(event.button, screen);
                    }
                }),
            )
            .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, window, cx| {
                let stroke = &event.keystroke;
                if stroke.key == "escape"
                    && (this.resize.press.is_some()
                        || this.pan_button.is_some()
                        || this.manipulation.pointer_active()
                        || this.manipulation.connection_active())
                {
                    this.cancel(cx);
                    cx.stop_propagation();
                } else if this.manipulation.connection_active() {
                    if this.connection_key(event) {
                        cx.notify();
                        if stroke.key != "tab" {
                            window.prevent_default();
                            cx.stop_propagation();
                        }
                    }
                } else {
                    let (handled, change) = this.viewport.key_change(event, None, window, cx);
                    this.viewport_changed(change, cx);
                    if handled {
                        cx.stop_propagation();
                    }
                }
            }));
        root = CanvasViewport::bind_pan(
            root,
            "canvas-pan-binding",
            &self.focus,
            |view: &mut Self| &mut view.viewport,
            |view, window| {
                view.manipulation.connection_active()
                    || !(view.focus.is_focused(window)
                        || view
                            .handles
                            .values()
                            .any(|handle| handle.is_focused(window)))
            },
            Self::viewport_changed,
            window,
            cx,
        );

        let mut keys: Vec<_> = self.resize.boxes().keys().cloned().collect();
        if let Some(draft) = self.resize.draft()
            && !self.resize.boxes().contains_key(&draft.key)
        {
            keys.push(draft.key.clone());
        }
        self.handles.retain(|(key, _), _| keys.contains(key));
        // A controlled draft is an owned snapshot. Read and index it once per frame.
        let draft_keys = draft.map(|draft| {
            draft
                .keys
                .into_iter()
                .collect::<std::collections::HashSet<_>>()
        });
        for key in keys {
            let Some(rect) = self.resize.r#box(&key) else {
                continue;
            };
            let left = transform.to_screen(rect.origin());
            let width = rect.width * transform.zoom;
            let height = rect.height * transform.zoom;
            let enabled = (self.options.enabled)(&key);
            let body = if enabled {
                self.handle_element(&key, ResizeHandle::r#move, cx)
            } else {
                div()
                    .id(gpui::SharedString::from(key.clone()))
                    .role(Role::Group)
                    .aria_label((self.options.label)(&key))
            };
            let body = body.size_full().child(match &self.options.content {
                Some(content) => content(&key, rect),
                None => {
                    gpui::IntoElement::into_any_element(div().child((self.options.label)(&key)))
                }
            });
            let selected = draft_keys.as_ref().map_or_else(
                || {
                    self.lasso()
                        .is_some_and(|lasso| lasso.selection().contains(&key))
                },
                |draft| draft.contains(&key),
            );
            let mut item = div()
                .absolute()
                .left(px(left.x as f32))
                .top(px(left.y as f32))
                .w(px(width as f32))
                .h(px(height as f32))
                .border_1()
                .border_color(rgb(if selected { 0x103f83 } else { 0x145fc0 }))
                .when(selected, |item| item.bg(gpui::rgb(0x145fc0).opacity(0.14)))
                .child(body);
            if enabled {
                for handle in BOX_EDGE_HANDLES {
                    let offset = box_handle_offset(handle, width, height);
                    item = item.child(
                        self.handle_element(&key, handle, cx)
                            .absolute()
                            .left(px(offset.x as f32))
                            .top(px(offset.y as f32))
                            .size(px(BOX_HANDLE_SIZE as f32))
                            .bg(rgb(0x145fc0)),
                    );
                }
            }
            root = root.child(item);
        }
        root.children(self.port_elements(transform, cx))
            .child(input_layer)
            .children(self.message.as_ref().map(|message| {
                div()
                    .id(gpui::SharedString::from(message.clone()))
                    .absolute()
                    .size(px(1.))
                    .overflow_hidden()
                    .role(Role::Alert)
                    .aria_label(message.clone())
            }))
    }
}

fn rectangle(x: f64, y: f64, width: f64, height: f64) -> ResizeBox {
    ResizeBox {
        x,
        y,
        width,
        height,
    }
}

#[test]
fn resize_preserves_anchors_and_centers_the_coupled_axis() {
    let from = rectangle(20., 20., 40., 20.);
    let limits = ResizeLimits {
        aspect: Some(2.),
        bounds: Some(rectangle(0., 0., 100., 60.)),
        ..ResizeLimits::default()
    };
    assert_eq!(
        resize_box(from, ResizeHandle::W, Point { x: -30., y: 0. }, limits),
        Some(rectangle(0., 15., 60., 30.))
    );
    assert_eq!(
        resize_box(from, ResizeHandle::Nw, Point { x: -10., y: -10. }, limits),
        Some(rectangle(0., 10., 60., 30.))
    );
}

#[test]
fn resize_preview_snaps_cancels_and_commits_once() {
    let start = rectangle(20., 20., 40., 20.);
    let mut resize = create_resize([("crop".into(), start)]);
    let press = Point { x: 10., y: 10. };
    assert!(resize.pointerdown("crop", ResizeHandle::r#move, mouse(press)));
    assert!(!resize.pointer_move(
        Point { x: 12., y: 10. },
        2.,
        false,
        ResizeLimits::default(),
        |_| {}
    ));
    assert!(resize.pointer_move(
        Point { x: 20., y: 10. },
        2.,
        false,
        ResizeLimits::default(),
        |draft| {
            assert_eq!(draft.r#box.x, 25.);
            draft.r#box.x = 28.;
            draft.guides.push(SnapGuide {
                x1: 0.,
                y1: 0.,
                x2: press.x,
                y2: press.y,
            });
        }
    ));
    assert_eq!(resize.boxes()["crop"], start);
    assert_eq!(resize.r#box("crop").unwrap().x, 28.);
    assert_eq!(resize.draft().unwrap().guides.len(), 1);
    assert!(resize.cancel());
    assert_eq!(resize.r#box("crop"), Some(start));
    assert!(resize.surface_pointerdown("new", press, mouse(press)));
    assert!(resize.pointer_move(
        Point { x: 2., y: 5. },
        1.,
        true,
        ResizeLimits::default(),
        |_| {}
    ));
    let change = resize.commit_on_grid(1.).unwrap();
    assert_eq!(change.handle, ResizeHandle::Nw);
    assert_eq!(change.rect, rectangle(2., 2., 8., 8.));
    assert!(resize.commit_on_grid(1.).is_none());
}

#[test]
fn resize_edge_keys_follow_the_edge_and_obey_limits() {
    let start = rectangle(20., 20., 40., 20.);
    let mut resize = create_resize([("crop".into(), start)]);
    let limits = ResizeLimits {
        max: Point { x: 50., y: 30. },
        ..ResizeLimits::default()
    };
    assert!(
        !resize
            .keydown_with(
                &gpui::Keystroke::parse("right").unwrap(),
                "crop",
                ResizeHandle::N,
                None,
                limits
            )
            .0
    );
    let (_, change) = resize.keydown_with(
        &gpui::Keystroke::parse("pageup").unwrap(),
        "crop",
        ResizeHandle::N,
        None,
        limits,
    );
    assert_eq!(change.unwrap().rect, rectangle(20., 10., 40., 30.));
    let (_, change) = resize.keydown_with(
        &gpui::Keystroke::parse("home").unwrap(),
        "crop",
        ResizeHandle::N,
        None,
        limits,
    );
    assert_eq!(change.unwrap().rect, rectangle(20., 39., 40., 1.));
    let (_, change) = resize.keydown_with(
        &gpui::Keystroke::parse("end").unwrap(),
        "crop",
        ResizeHandle::W,
        None,
        limits,
    );
    assert_eq!(
        message(&change.unwrap(), "Crop"),
        "Crop resized to 50 by 1."
    );
}

#[test]
fn viewport_fit_reveal_and_pinch_use_surface_coordinates() {
    let surface = rectangle(100., 50., 200., 100.);
    let mut canvas = create_viewport(ViewportOptions {
        surface: Some(std::rc::Rc::new(move || Some(surface))),
        ..Default::default()
    });
    canvas
        .fit(
            rectangle(20., 30., 400., 200.),
            Some(ViewportPadding::uniform(0.)),
            None,
            ViewportReason::Imperative,
        )
        .unwrap();
    assert_eq!(canvas.visible(), rectangle(20., 30., 400., 200.).into());
    let target = rectangle(420., 50., 20., 20.);
    canvas
        .reveal(
            target,
            Some(ViewportPadding::uniform(0.)),
            ViewportReason::FocusIn,
        )
        .unwrap();
    assert_eq!(canvas.visible(), rectangle(40., 30., 400., 200.).into());
    let center = Point { x: 200., y: 100. };
    let pinned = canvas.to_canvas(center);
    assert!(canvas.pointer_down(1, Point { x: 180., y: 100. }, true));
    assert!(canvas.pointer_down(2, Point { x: 220., y: 100. }, true));
    let change = canvas
        .pointer_move(gpui::PlatformInput::Touch(gpui::TouchEvent {
            id: gpui::TouchId(2),
            phase: gpui::TouchPhase::Moved,
            position: gpui::point(gpui::px(260.), gpui::px(100.)),
            ..Default::default()
        }))
        .unwrap();
    assert_eq!(change.reason, ViewportReason::Pinch);
    assert_eq!(change.viewport.zoom, 1.);
    assert_eq!(canvas.to_screen(pinned), Point { x: 220., y: 100. });
    assert!(!canvas.pointer_up(2));
    assert!(canvas.pointer_up(1));
    assert!(!canvas.is_panning());
}

#[gpui::test]
#[cfg(debug_assertions)]
fn native_canvas_handles_resize_keyboard_and_pointer_cancel(cx: &mut gpui::TestAppContext) {
    use gpui::{Modifiers, MouseButton, point, px};
    let initial = rectangle(50., 50., 100., 80.);
    let (view, cx) = cx.add_window_view(|window, cx| {
        CanvasView::new(
            Viewport::default(),
            create_resize([("crop".into(), initial)]),
            CanvasResizeOptions::default(),
            window,
            cx,
        )
    });
    let start = cx.debug_bounds("crop-E").expect("east handle").center();
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(
        start + point(px(30.), px(0.)),
        MouseButton::Left,
        Modifiers::default(),
    );
    assert_eq!(
        view.read_with(cx, |view, _| view.resize().r#box("crop").unwrap().width),
        130.
    );
    cx.simulate_keystrokes("escape");
    cx.simulate_mouse_up(start, MouseButton::Left, Modifiers::default());
    assert_eq!(
        view.read_with(cx, |view, _| view.resize().r#box("crop").unwrap()),
        initial
    );
    cx.simulate_keystrokes("right");
    assert_eq!(
        view.read_with(cx, |view, _| view.resize().boxes()["crop"].width),
        101.
    );
    cx.simulate_keystrokes("=");
    assert_eq!(view.read_with(cx, |view, _| view.viewport.get().zoom), 1.25);
}

#[gpui::test]
#[cfg(debug_assertions)]
fn native_resize_emits_start_step_clear_then_commit(cx: &mut gpui::TestAppContext) {
    use gpui::{Modifiers, MouseButton, point, px};
    use std::{cell::RefCell, rc::Rc};

    let (view, cx) = cx.add_window_view(|window, cx| {
        CanvasView::new(
            Viewport::default(),
            create_resize([("box".into(), rectangle(50., 50., 40., 40.))]),
            CanvasResizeOptions::default(),
            window,
            cx,
        )
    });
    let events = Rc::new(RefCell::new(Vec::new()));
    cx.update(|_, app| {
        let previews = events.clone();
        app.subscribe(&view, move |_, event: &ResizePreviewChanged, _| {
            previews
                .borrow_mut()
                .push((false, event.0.as_ref().map(|draft| draft.r#box.width)));
        })
        .detach();
        let commits = events.clone();
        app.subscribe(&view, move |_, event: &ResizeChange, _| {
            commits.borrow_mut().push((true, Some(event.rect.width)));
        })
        .detach();
    });
    let start = cx.debug_bounds("box-Se").unwrap().center();
    let end = start + point(px(20.), px(20.));
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    assert!(events.borrow().is_empty());
    cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
    assert_eq!(*events.borrow(), [(false, Some(40.)), (false, Some(60.))]);
    assert_eq!(
        view.read_with(cx, |view, _| view.resize().boxes()["box"].width),
        40.
    );
    cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    assert_eq!(
        *events.borrow(),
        [
            (false, Some(40.)),
            (false, Some(60.)),
            (false, None),
            (true, Some(60.)),
        ]
    );
    assert_eq!(
        view.read_with(cx, |view, _| view.resize().boxes()["box"].width),
        60.
    );
}

#[gpui::test]
#[cfg(debug_assertions)]
fn native_middle_pan_captures_press_on_canvas_item(cx: &mut gpui::TestAppContext) {
    use gpui::{
        InteractiveElement, IntoElement, Modifiers, MouseButton, StatefulInteractiveElement,
        Styled, div, point, px,
    };
    use std::{cell::Cell, rc::Rc};

    let presses = Rc::new(Cell::new(0));
    let count = presses.clone();
    let aux_clicks = Rc::new(Cell::new(0));
    let aux = aux_clicks.clone();
    let (view, cx) = cx.add_window_view(|window, cx| {
        CanvasView::new(
            Viewport::default(),
            create_resize([("box".into(), rectangle(30., 30., 100., 100.))]),
            CanvasResizeOptions {
                content: Some(Box::new(move |_, _| {
                    let count = count.clone();
                    let aux = aux.clone();
                    div()
                        .id("middle-pan-item")
                        .size_full()
                        .on_aux_click(move |_, _, _| aux.set(aux.get() + 1))
                        .on_mouse_down(MouseButton::Middle, move |_, _, _| {
                            count.set(count.get() + 1);
                        })
                        .into_any_element()
                })),
                ..Default::default()
            },
            window,
            cx,
        )
    });
    let start = cx.debug_bounds("box-move").unwrap().center();
    let end = start + point(px(40.), px(0.));
    cx.simulate_mouse_down(start, MouseButton::Middle, Modifiers::default());
    assert_eq!(presses.get(), 0);
    assert!(!view.read_with(cx, |view, _| view.viewport.is_panning()));
    cx.simulate_mouse_move(end, MouseButton::Middle, Modifiers::default());
    assert!(view.read_with(cx, |view, _| view.viewport.is_panning()));
    cx.simulate_mouse_up(end, MouseButton::Middle, Modifiers::default());
    let (offset, panning) = view.read_with(cx, |view, _| {
        (view.viewport.get().offset(), view.viewport.is_panning())
    });
    assert_eq!(offset, Point { x: 40., y: 0. });
    assert!(!panning);
    assert_eq!(aux_clicks.get(), 0);
}

#[gpui::test]
#[cfg(debug_assertions)]
fn native_space_pan_takes_primary_press_from_focused_handle(cx: &mut gpui::TestAppContext) {
    use gpui::{KeyDownEvent, KeyUpEvent, Keystroke, Modifiers, MouseButton, point, px};

    let initial = rectangle(30., 30., 100., 100.);
    let (view, cx) = cx.add_window_view(|window, cx| {
        CanvasView::new(
            Viewport::default(),
            create_resize([("box".into(), initial)]),
            CanvasResizeOptions::default(),
            window,
            cx,
        )
    });
    let start = cx.debug_bounds("box-move").unwrap().center();
    let end = start + point(px(30.), px(-10.));
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(start, MouseButton::Left, Modifiers::default());
    let space = Keystroke::parse("space").unwrap();
    cx.simulate_event(KeyDownEvent {
        keystroke: space.clone(),
        is_held: false,
        prefer_character_input: false,
    });
    assert!(view.read_with(cx, |view, _| view.viewport.is_panning()));
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    assert!(!view.read_with(cx, |view, _| view.resize.press.is_some()));
    cx.simulate_keystrokes("escape");
    cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    cx.simulate_event(KeyUpEvent { keystroke: space });
    let (rect, offset, panning) = view.read_with(cx, |view, _| {
        (
            view.resize().boxes()["box"],
            view.viewport.get().offset(),
            view.viewport.is_panning(),
        )
    });
    assert_eq!(rect, initial);
    assert_eq!(offset, Point { x: 30., y: -10. });
    assert!(!panning);
    cx.simulate_mouse_down(end, MouseButton::Left, Modifiers::default());
    assert!(view.read_with(cx, |view, _| view.resize.press.is_some()));
    cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
}

#[gpui::test]
fn native_pan_releases_space_when_focus_leaves_the_canvas(cx: &mut gpui::TestAppContext) {
    use gpui::{KeyDownEvent, Keystroke};

    let (view, cx) = cx.add_window_view(|window, cx| {
        let view = CanvasView::new(
            Viewport::default(),
            create_resize([]),
            CanvasResizeOptions::default(),
            window,
            cx,
        );
        view.focus.focus(window, cx);
        view
    });
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.simulate_event(KeyDownEvent {
        keystroke: Keystroke::parse("space").unwrap(),
        is_held: false,
        prefer_character_input: false,
    });
    assert!(view.read_with(cx, |view, _| view.viewport.is_panning()));
    cx.update(|window, cx| {
        window.blur(cx);
        window.draw(cx).clear(cx);
    });
    cx.run_until_parked();
    assert!(!view.read_with(cx, |view, _| view.viewport.is_panning()));
}

#[gpui::test]
fn native_canvas_pan_consumes_drag_release_but_keeps_click(cx: &mut gpui::TestAppContext) {
    use gpui::{
        AppContext, InteractiveElement, Modifiers, MouseButton, ParentElement,
        StatefulInteractiveElement, Styled, div, point, px,
    };
    use std::{cell::Cell, rc::Rc};

    struct Surface {
        view: gpui::Entity<CanvasView>,
        clicks: Rc<Cell<usize>>,
    }

    impl gpui::Render for Surface {
        fn render(
            &mut self,
            _: &mut gpui::Window,
            _: &mut gpui::Context<Self>,
        ) -> impl gpui::IntoElement {
            let clicks = self.clicks.clone();
            div()
                .id("canvas-test-parent")
                .size_full()
                .child(self.view.clone())
                .on_click(move |_, _, _| clicks.set(clicks.get() + 1))
        }
    }

    let clicks = Rc::new(Cell::new(0));
    let (surface, cx) = cx.add_window_view(|window, cx| Surface {
        view: cx.new(|cx| {
            CanvasView::new(
                Viewport::default(),
                create_resize([]),
                CanvasResizeOptions::default(),
                window,
                cx,
            )
        }),
        clicks: clicks.clone(),
    });
    let view = surface.read_with(cx, |surface, _| surface.view.clone());
    let start = point(px(100.), px(100.));
    let end = point(px(140.), px(100.));
    let panning =
        |cx: &gpui::VisualTestContext| view.read_with(cx, |view, _| view.viewport.is_panning());
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    assert!(!panning(cx));
    cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
    assert!(panning(cx));
    cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    assert!(!panning(cx));
    assert_eq!(clicks.get(), 0);
    cx.simulate_click(start, Modifiers::default());
    assert_eq!(clicks.get(), 1);
}

#[gpui::test]
fn native_canvas_leaves_space_to_focused_button(cx: &mut gpui::TestAppContext) {
    use crate::button::{AgentButton, Pressed};
    use gpui::{AppContext, Focusable, IntoElement, KeyDownEvent, KeyUpEvent, Keystroke};
    use std::{cell::Cell, rc::Rc};

    let button = cx.new(|cx| AgentButton::new("Activate", cx));
    let presses = Rc::new(Cell::new(0));
    let content = button.clone();
    let (view, cx) = cx.add_window_view(|window, cx| {
        CanvasView::new(
            Viewport::default(),
            create_resize([("item".into(), rectangle(30., 30., 100., 100.))]),
            CanvasResizeOptions {
                content: Some(Box::new(move |_, _| content.clone().into_any_element())),
                ..Default::default()
            },
            window,
            cx,
        )
    });
    cx.update(|window, app| {
        let presses = presses.clone();
        app.subscribe(&button, move |_, _: &Pressed, _| {
            presses.set(presses.get() + 1)
        })
        .detach();
        button.read(app).focus_handle(app).focus(window, app);
    });
    let space = Keystroke::parse("space").unwrap();
    cx.simulate_event(KeyDownEvent {
        keystroke: space.clone(),
        is_held: false,
        prefer_character_input: false,
    });
    assert!(!view.read_with(cx, |view, _| view.viewport.is_panning()));
    cx.simulate_event(KeyUpEvent { keystroke: space });
    assert_eq!(presses.get(), 1);
}

#[gpui::test]
fn native_canvas_leaves_space_to_focused_text_field(cx: &mut gpui::TestAppContext) {
    use crate::text::TextInput;
    use gpui::{AppContext, Focusable, IntoElement, KeyDownEvent, KeyUpEvent, Keystroke};

    let field_entity = std::cell::OnceCell::new();
    let (view, cx) = cx.add_window_view(|window, cx| {
        let field = cx.new(|cx| TextInput::new("Name", window, cx));
        field_entity.set(field.clone()).unwrap();
        CanvasView::new(
            Viewport::default(),
            create_resize([("item".into(), rectangle(30., 30., 100., 100.))]),
            CanvasResizeOptions {
                content: Some(Box::new(move |_, _| field.clone().into_any_element())),
                ..Default::default()
            },
            window,
            cx,
        )
    });
    let field = field_entity.into_inner().unwrap();
    cx.update(|window, app| {
        let focus = field.read(app).focus_handle(app);
        focus.focus(window, app);
        assert!(focus.is_focused(window));
    });
    let before = view.read_with(cx, |view, _| view.viewport.get());
    let space = Keystroke::parse("space").unwrap();
    cx.simulate_event(KeyDownEvent {
        keystroke: space.clone(),
        is_held: false,
        prefer_character_input: false,
    });
    view.read_with(cx, |view, _| assert!(!view.viewport.is_panning()));
    cx.simulate_event(KeyUpEvent { keystroke: space });
    assert_eq!(view.read_with(cx, |view, _| view.viewport.get()), before);
}

#[gpui::test]
fn native_viewport_fit_reveal_and_coordinates(cx: &mut gpui::TestAppContext) {
    use gpui::{VisualTestContext, px, size};
    use std::{cell::RefCell, rc::Rc};

    let window = cx.open_window(size(px(400.), px(300.)), |window, cx| {
        CanvasView::new(
            Viewport::default(),
            create_resize([]),
            CanvasResizeOptions::default(),
            window,
            cx,
        )
    });
    let view = window.root(cx).unwrap();
    let cx = &mut VisualTestContext::from_window(*window, cx);
    cx.run_until_parked();
    let events = Rc::new(RefCell::new(Vec::new()));
    cx.update(|_, app| {
        let events = events.clone();
        app.subscribe(&view, move |_, event: &ViewportChange, _| {
            events.borrow_mut().push(event.reason);
        })
        .detach();
    });
    view.update(cx, |view, cx| {
        let bottom = |bottom| {
            Some(ViewportPadding {
                bottom,
                ..Default::default()
            })
        };
        view.update_viewport(
            |port| {
                port.fit(
                    rectangle(0., 0., 200., 100.),
                    bottom(100.),
                    Some(4.),
                    ViewportReason::Imperative,
                )
            },
            cx,
        );
        assert_eq!(view.viewport.get().offset(), Point::default());
        assert_eq!(view.viewport.get().zoom, 2.);
        view.update_viewport(
            |port| {
                port.fit(
                    rectangle(0., 0., 300., 200.),
                    Some(ViewportPadding::uniform(50.)),
                    None,
                    ViewportReason::Imperative,
                )
            },
            cx,
        );
        assert_eq!(view.viewport.get().offset(), Point { x: 50., y: 50. });
        assert_eq!(view.viewport.get().zoom, 1.);
        view.update_viewport(
            |port| port.set_viewport(Viewport::default(), ViewportReason::Imperative),
            cx,
        );
        for _ in 0..2 {
            view.update_viewport(
                |port| {
                    port.reveal(
                        rectangle(0., 260., 40., 30.),
                        bottom(60.),
                        ViewportReason::Imperative,
                    )
                },
                cx,
            );
        }
        assert_eq!(view.viewport.get().offset(), Point { x: 0., y: -50. });
        assert_eq!(view.viewport.get().zoom, 1.);
        view.update_viewport(
            |port| {
                port.set_viewport(
                    Viewport {
                        x: 50.,
                        y: 20.,
                        zoom: 2.,
                    },
                    ViewportReason::Imperative,
                )
            },
            cx,
        );
        let screen = Point { x: 150., y: 120. };
        let canvas = Point { x: 50., y: 50. };
        assert_eq!(view.viewport.to_canvas(screen), canvas);
        assert_eq!(view.viewport.to_screen(canvas), screen);
        assert_eq!(
            view.viewport.visible(),
            rectangle(-25., -10., 200., 150.).into()
        );
    });
    assert_eq!(*events.borrow(), [ViewportReason::Imperative; 5]);
}

#[gpui::test]
fn native_canvas_draw_respects_direction_shift_and_disabled_keys(cx: &mut gpui::TestAppContext) {
    use gpui::{Modifiers, MouseButton, point, px};

    let initial = rectangle(0., 0., 40., 40.);
    let (view, cx) = cx.add_window_view(|window, cx| {
        CanvasView::new(
            Viewport::default(),
            create_resize([("first".into(), initial)]),
            CanvasResizeOptions {
                enabled: Box::new(|key| key != "disabled"),
                ..Default::default()
            },
            window,
            cx,
        )
    });
    for (key, start, end, shift, expected) in [
        ("disabled", (100., 100.), (160., 140.), false, None),
        ("click", (100., 100.), (100., 100.), false, None),
        (
            "drawn",
            (100., 100.),
            (160., 130.),
            false,
            Some(rectangle(100., 100., 60., 30.)),
        ),
        (
            "reverse",
            (300., 100.),
            (270., 60.),
            false,
            Some(rectangle(270., 60., 30., 40.)),
        ),
        (
            "tall",
            (100., 200.),
            (120., 280.),
            true,
            Some(rectangle(100., 200., 80., 80.)),
        ),
        (
            "wide",
            (300., 200.),
            (360., 200.),
            true,
            Some(rectangle(300., 200., 60., 60.)),
        ),
    ] {
        view.update(cx, |view, _| view.set_draw_key(Some(key.into())));
        let start = point(px(start.0), px(start.1));
        let end = point(px(end.0), px(end.1));
        let modifiers = Modifiers {
            shift,
            ..Default::default()
        };
        cx.simulate_mouse_down(start, MouseButton::Left, modifiers);
        cx.simulate_mouse_move(end, MouseButton::Left, modifiers);
        assert_eq!(
            view.read_with(cx, |view, _| view.resize().boxes().get(key).copied()),
            None
        );
        cx.simulate_mouse_up(end, MouseButton::Left, modifiers);
        assert_eq!(
            view.read_with(cx, |view, _| view.resize().boxes().get(key).copied()),
            expected
        );
    }
    assert_eq!(view.read_with(cx, |view, _| view.resize().boxes().len()), 5);
}

#[gpui::test]
#[cfg(debug_assertions)]
fn native_resize_handle_focus_and_keyboard_constraints(cx: &mut gpui::TestAppContext) {
    use gpui::{Modifiers, MouseButton};
    use std::{cell::RefCell, rc::Rc};

    let initial = rectangle(20., 120., 300., 80.);
    let (view, cx) = cx.add_window_view(|window, cx| {
        CanvasView::new(
            Viewport::default(),
            create_resize([
                ("lane".into(), initial),
                ("unbounded".into(), rectangle(500., 120., 80., 80.)),
            ]),
            CanvasResizeOptions {
                limits: Box::new(|key| ResizeLimits {
                    min: Point { x: 100., y: 40. },
                    max: if key == "lane" {
                        Point { x: 600., y: 200. }
                    } else {
                        ResizeLimits::default().max
                    },
                    ..Default::default()
                }),
                ..Default::default()
            },
            window,
            cx,
        )
    });
    let unhandled = Rc::new(RefCell::new(Vec::new()));
    cx.update(|_, app| {
        let unhandled = unhandled.clone();
        app.observe_keystrokes(move |event, _, _| {
            unhandled.borrow_mut().push(event.keystroke.key.clone());
        })
        .detach();
    });
    for (handle, stroke, expected) in [
        ("lane-N", "pageup", rectangle(20., 110., 300., 90.)),
        ("lane-S", "pagedown", rectangle(20., 110., 300., 100.)),
        ("lane-N", "pagedown", rectangle(20., 120., 300., 90.)),
        ("lane-S", "home", rectangle(20., 120., 300., 40.)),
        ("lane-S", "end", rectangle(20., 120., 300., 200.)),
        ("lane-E", "pageup", rectangle(20., 120., 310., 200.)),
        (
            "lane-E",
            "pagedown pagedown",
            rectangle(20., 120., 290., 200.),
        ),
        ("lane-Se", "home", rectangle(20., 120., 290., 200.)),
        ("lane-move", "pageup", rectangle(20., 120., 290., 200.)),
        ("unbounded-S", "end", rectangle(500., 120., 80., 80.)),
    ] {
        let start = cx.debug_bounds(handle).unwrap().center();
        cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_up(start, MouseButton::Left, Modifiers::default());
        cx.simulate_keystrokes(stroke);
        let key = handle.split_once('-').unwrap().0;
        assert_eq!(
            view.read_with(cx, |view, _| view.resize().boxes()[key]),
            expected
        );
    }
    assert_eq!(*unhandled.borrow(), ["home", "pageup", "end"]);
}

#[gpui::test]
#[cfg(debug_assertions)]
fn native_resize_drag_preserves_bounds_and_shift_ratio(cx: &mut gpui::TestAppContext) {
    use gpui::{Modifiers, MouseButton, point, px};

    let initial = rectangle(100., 100., 100., 50.);
    let (view, cx) = cx.add_window_view(|window, cx| {
        CanvasView::new(
            Viewport::default(),
            create_resize([("box".into(), initial)]),
            CanvasResizeOptions {
                limits: Box::new(|_| ResizeLimits {
                    bounds: Some(rectangle(0., 0., 400., 300.)),
                    ..Default::default()
                }),
                ..Default::default()
            },
            window,
            cx,
        )
    });
    for (handle, dx, dy, shift, expected) in [
        ("box-Se", 100., 10., true, rectangle(100., 100., 200., 100.)),
        (
            "box-move",
            1000.,
            -1000.,
            false,
            rectangle(300., 0., 100., 50.),
        ),
        (
            "box-Sw",
            -1000.,
            1000.,
            false,
            rectangle(0., 0., 400., 300.),
        ),
    ] {
        let start = cx.debug_bounds(handle).unwrap().center();
        let end = start + point(px(dx), px(dy));
        let modifiers = Modifiers {
            shift,
            ..Default::default()
        };
        cx.simulate_mouse_down(start, MouseButton::Left, modifiers);
        cx.simulate_mouse_move(end, MouseButton::Left, modifiers);
        cx.simulate_mouse_up(end, MouseButton::Left, modifiers);
        assert_eq!(
            view.read_with(cx, |view, _| view.resize().boxes()["box"]),
            expected
        );
        if shift {
            view.update(cx, |view, cx| view.resize_to("box", initial, cx));
            cx.run_until_parked();
        }
    }
}

#[gpui::test]
#[cfg(debug_assertions)]
fn native_resize_uses_snapped_handle_preview_and_drop(cx: &mut gpui::TestAppContext) {
    use gpui::{Modifiers, MouseButton, point, px};

    let initial = rectangle(20., 20., 40., 40.);
    let (view, cx) = cx.add_window_view(|window, cx| {
        CanvasView::new(
            Viewport::default(),
            create_resize([("first".into(), initial)]),
            CanvasResizeOptions {
                snap: Some(Box::new(|draft, _| {
                    if (draft.r#box.width - 100.).abs() < 8. {
                        draft.r#box.width = 100.;
                    }
                })),
                ..Default::default()
            },
            window,
            cx,
        )
    });
    let start = cx.debug_bounds("first-Se").unwrap().center();
    let end = start + point(px(56.), px(10.));
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
    let expected = rectangle(20., 20., 100., 50.);
    view.read_with(cx, |view, _| {
        assert_eq!(view.resize().boxes()["first"], initial);
        assert_eq!(view.resize().r#box("first"), Some(expected));
        assert_eq!(view.resize().draft().unwrap().handle, ResizeHandle::Se);
    });
    cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    view.read_with(cx, |view, _| {
        assert_eq!(view.resize().boxes()["first"], expected);
        assert!(view.resize().draft().is_none());
    });
}

#[test]
fn pan_and_zoom_keep_canvas_coordinates_under_the_cursor() {
    let mut view = create_viewport(ViewportOptions::default());
    view.pan_by(Point { x: 30.0, y: -10.0 }, ViewportReason::Imperative)
        .unwrap();
    let cursor = Point { x: 50.0, y: 15.0 };
    let canvas = view.to_canvas(cursor);
    assert_eq!(canvas, Point { x: 20.0, y: 25.0 });
    view.zoom_to(8.0, Some(cursor), ViewportReason::Imperative)
        .unwrap();
    assert_eq!(view.get().zoom, 4.0);
    assert_eq!(view.to_canvas(cursor), canvas);
    assert_eq!(view.to_screen(canvas), cursor);
    view.zoom_to(2., Some(cursor), ViewportReason::Imperative)
        .unwrap();
    assert_eq!(view.get().zoom, 2.0);
    assert_eq!(view.to_screen(canvas), cursor);
}

#[gpui::test]
fn viewport_wheel_pans_then_zooms_at_the_pointer(cx: &mut gpui::TestAppContext) {
    use gpui::{PlatformInput, ScrollDelta, ScrollEvent, point, px};
    let (_, cx) = cx.add_window_view(|_, _| gpui::Empty);
    let mut canvas = create_viewport(ViewportOptions {
        surface: Some(std::rc::Rc::new(|| Some(rectangle(0., 0., 400., 300.)))),
        ..Default::default()
    });
    let cursor = Point { x: 75., y: 50. };
    let mut event = ScrollEvent {
        delta: ScrollDelta::Pixels(point(px(-10.), px(-30.))),
        position: point(px(75.), px(50.)),
        ..Default::default()
    };
    let pan = cx.update(|window, _| {
        let change = canvas.wheel(&event, window).unwrap();
        assert!(window.default_prevented());
        change
    });
    assert_eq!(pan.reason, ViewportReason::Wheel);
    assert!(matches!(pan.event, Some(PlatformInput::Scroll(e)) if e.position == event.position));
    assert_eq!(pan.viewport.offset(), Point { x: -10., y: -30. });
    assert_eq!(pan.viewport.zoom, 1.);
    let before = canvas.to_canvas(cursor);
    event.modifiers.control = true;
    event.delta = ScrollDelta::Pixels(point(px(0.), px(20.)));
    let zoom = cx.update(|window, _| canvas.wheel(&event, window).unwrap());
    assert_eq!(zoom.reason, ViewportReason::Wheel);
    assert!((zoom.viewport.zoom - 0.2_f64.exp()).abs() < 1e-10);
    let after = canvas.to_canvas(cursor);
    assert!((before.x - after.x).abs() < 1e-10);
    assert!((before.y - after.y).abs() < 1e-10);
}

#[gpui::test]
fn viewport_zoom_keys_zoom_in_out_and_reset(cx: &mut gpui::TestAppContext) {
    use crate::canvas::{ViewportOptions, create_viewport};
    use std::{cell::RefCell, rc::Rc};
    let changes = Rc::new(RefCell::new(Vec::new()));
    let seen = changes.clone();
    let messages = Rc::new(RefCell::new(Vec::new()));
    let formatted = messages.clone();
    let mut canvas = create_viewport(ViewportOptions {
        set: Some(Rc::new(move |_, change| {
            let Some(gpui::PlatformInput::KeyDown(key)) = &change.event else {
                panic!("missing key event")
            };
            let accept = !key.is_held;
            seen.borrow_mut().push(change);
            accept
        })),
        message: Some(Rc::new(move |zoom| {
            formatted.borrow_mut().push(zoom);
            format!("{zoom}x")
        })),
        ..Default::default()
    });
    let (_, cx) = cx.add_window_view(|_, _| gpui::Empty);
    for (key, held, handled, zoom) in [
        ("alt-=", false, false, 1.),
        ("ctrl-=", false, false, 1.),
        ("super-=", false, false, 1.),
        ("a", false, false, 1.),
        ("=", true, true, 1.),
        ("+", false, true, 1.25),
        ("-", false, true, 1.),
        ("=", false, true, 1.25),
        ("0", false, true, 1.),
        ("0", false, true, 1.),
    ] {
        let event = gpui::KeyDownEvent {
            keystroke: gpui::Keystroke::parse(key).unwrap(),
            is_held: held,
            prefer_character_input: false,
        };
        cx.update(|window, cx| {
            assert_eq!(canvas.keydown(&event, None, window, cx), handled, "{key}");
            if handled {
                assert!(window.default_prevented());
            }
        });
        assert_eq!(canvas.get().zoom, zoom, "{key}");
    }
    assert_eq!(changes.borrow().len(), 5);
    assert!(
        matches!(&changes.borrow()[0].event, Some(gpui::PlatformInput::KeyDown(e)) if e.is_held)
    );
    assert_eq!(*messages.borrow(), [1.25, 1., 1.25, 1.]);
}

#[gpui::test]
fn viewport_zoom_announces_the_owner_value_and_preserves_corrections_on_refusal(
    cx: &mut gpui::TestAppContext,
) {
    use crate::canvas::ViewportKey;
    use std::{cell::Cell, rc::Rc};

    let state = Rc::new(Cell::new(Viewport::default()));
    let read = state.clone();
    let write = state.clone();
    let announced = Rc::new(Cell::new(None));
    let formatted = announced.clone();
    let mut canvas = create_viewport(ViewportOptions {
        key: Some(ViewportKey::new(
            move || read.get(),
            |_| panic!("custom setter owns the write"),
        )),
        set: Some(Rc::new(move |mut next, change| {
            assert_eq!(change.reason, ViewportReason::ZoomKey);
            let first = write.get().zoom == 1.;
            next.zoom = if first { 1.2 } else { 1.4 };
            write.set(next);
            first
        })),
        message: Some(Rc::new(move |zoom| {
            formatted.set(Some(zoom));
            format!("{zoom}x")
        })),
        ..Default::default()
    });
    let (_, cx) = cx.add_window_view(|_, _| gpui::Empty);
    let event = gpui::KeyDownEvent {
        keystroke: gpui::Keystroke::parse("=").unwrap(),
        is_held: false,
        prefer_character_input: false,
    };
    for (expected, message) in [(1.2, Some(1.2)), (1.4, None)] {
        cx.update(|window, cx| assert!(canvas.keydown(&event, None, window, cx)));
        assert_eq!(canvas.get().zoom, expected);
        assert_eq!(announced.take(), message);
    }
}

#[test]
fn resize_draw_caps_shift_square_at_canvas_bounds() {
    let mut resize = create_resize([]);
    let start = Point { x: 100., y: 100. };
    let limits = ResizeLimits {
        bounds: Some(rectangle(0., 0., 150., 400.)),
        ..Default::default()
    };
    assert!(resize.surface_pointerdown("drawn", start, mouse(start)));
    assert!(resize.pointer_move(Point { x: 180., y: 120. }, 1., true, limits, |_| {}));
    assert!(resize.boxes().is_empty());
    let expected = rectangle(100., 100., 50., 50.);
    assert_eq!(resize.r#box("drawn"), Some(expected));
    assert_eq!(resize.commit_on_grid(1.).unwrap().rect, expected);
    assert_eq!(resize.boxes()["drawn"], expected);
    assert!(resize.draft().is_none());
}

#[test]
fn resize_commit_uses_the_snapped_box_and_rounds_all_fields() {
    let initial = rectangle(0., 0., 40., 40.);
    let mut resize = create_resize([("crop".into(), initial)]);
    assert!(resize.pointerdown("crop", ResizeHandle::Se, mouse(Point { x: 40., y: 40. })));
    assert!(resize.pointer_move(
        Point { x: 96., y: 50. },
        1.,
        false,
        ResizeLimits::default(),
        |draft| {
            assert_eq!(draft.r#box, rectangle(0., 0., 96., 50.));
            draft.r#box = rectangle(1.2, 2.7, 99.8, 50.1);
        },
    ));
    assert_eq!(resize.boxes()["crop"], initial);
    assert_eq!(resize.r#box("crop"), Some(rectangle(1.2, 2.7, 99.8, 50.1)));
    let committed = resize.commit_on_grid(1.).unwrap();
    assert_eq!(committed.reason, ResizeReason::Drag);
    assert_eq!(committed.rect, rectangle(1., 3., 100., 50.));
    assert!(resize.draft().is_none());
    assert!(resize.commit_on_grid(1.).is_none());
}

#[test]
fn resize_draw_click_never_creates_a_box() {
    let initial = rectangle(0., 0., 40., 40.);
    let mut resize = create_resize([("first".into(), initial)]);
    let start = Point { x: 100., y: 100. };
    assert!(resize.surface_pointerdown("drawn", start, mouse(start)));
    assert!(resize.draft().is_none());
    assert!(resize.commit_on_grid(1.).is_none());
    assert_eq!(resize.boxes().len(), 1);
    assert_eq!(resize.boxes()["first"], initial);
}

#[test]
fn viewport_rejects_invalid_updates() {
    assert!(Viewport::checked(Point::default(), 1.0, 0.0, 4.0).is_none());
    let mut view = create_viewport(ViewportOptions::default());
    assert!(
        view.pan_by(
            Point {
                x: f64::INFINITY,
                y: 0.
            },
            ViewportReason::Imperative
        )
        .is_none()
    );
    assert!(
        view.zoom_to(f64::NAN, None, ViewportReason::Imperative)
            .is_none()
    );
    assert_eq!(view.get(), Viewport::default());
}
