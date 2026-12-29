use super::{
    BOX_EDGE_HANDLES, BOX_HANDLE_SIZE, CanvasView, Point, ResizeBox, ResizeHandle, Viewport,
    box_handle_offset,
};
use crate::canvas::{Connect, ConnectRole};
use crate::direct_manipulation::{PartBounds, Pointer, Rect};
use crate::kernel::InputEvent;
use crate::selection::{Lasso, LassoDraft};
use gpui::{
    Bounds, Context, CursorStyle, Div, FocusHandle, InteractiveElement, KeyDownEvent, MouseButton,
    Pixels, Stateful, StatefulInteractiveElement, Styled, Window, accesskit::Role, div, point, px,
    rgb, size,
};
use std::collections::BTreeMap;

#[derive(Debug, Default)]
pub(super) struct CanvasManipulation {
    pub(super) lasso: Option<Lasso>,
    connect: Option<Connect>,
    pub(super) touch_start: Option<gpui::Point<Pixels>>,
    ports: Vec<(String, ResizeBox)>,
    focus: BTreeMap<String, FocusHandle>,
}

impl CanvasManipulation {
    pub(super) fn pointer_active(&self) -> bool {
        self.lasso.as_ref().is_some_and(Lasso::pointer_active)
            || self.connect.as_ref().is_some_and(Connect::pointer_active)
    }

    pub(super) fn connection_active(&self) -> bool {
        self.connect.as_ref().is_some_and(Connect::active)
    }

    pub(super) fn pointer_move(&mut self, event: Pointer) {
        if let Some(lasso) = &mut self.lasso {
            lasso.pointer_move(event);
        }
        if let Some(connect) = &mut self.connect {
            connect.pointer_move(event);
        }
    }

    pub(super) fn pointer_up(&mut self, event: Pointer, input: InputEvent) {
        if let Some(lasso) = &mut self.lasso {
            lasso.pointer_up(event);
        }
        if let Some(connect) = &mut self.connect {
            connect.pointer_up(event, input);
        }
    }

    pub(super) fn cancel(&mut self) {
        self.touch_start = None;
        if let Some(lasso) = &mut self.lasso {
            lasso.cancel();
        }
        if let Some(connect) = &mut self.connect {
            connect.cancel();
        }
    }

    pub(super) fn previews(
        &self,
        viewport: Viewport,
        surface: ResizeBox,
    ) -> (Option<LassoDraft>, Option<(Point, Point)>) {
        let line = self.connect.as_ref().and_then(|connect| {
            let draft = connect.draft()?;
            let center = |key| {
                self.ports
                    .iter()
                    .find(|(id, _)| id == key)
                    .map(|(_, rect)| viewport.to_screen(as_rect(*rect).center()))
            };
            let from = center(draft.from.as_str())?;
            let to = draft.to.as_deref().and_then(center);
            Some((
                from,
                to.unwrap_or_else(|| {
                    // The loose end is already in window pixels.
                    let p = connect.window_point();
                    Point {
                        x: p.x - surface.x,
                        y: p.y - surface.y,
                    }
                }),
            ))
        });
        (self.lasso.as_ref().and_then(Lasso::draft), line)
    }
}

impl CanvasView {
    /// Enables rectangle selection on empty-space primary drags. Pass None to restore
    /// the existing empty-space pan or box drawing behavior.
    pub(super) fn set_lasso(&mut self, lasso: Option<Lasso>, cx: &mut Context<Self>) {
        self.manipulation.lasso = lasso;
        cx.notify();
    }

    /// Returns the rectangle selection model, if enabled.
    #[must_use]
    pub(super) fn lasso(&self) -> Option<&Lasso> {
        self.manipulation.lasso.as_ref()
    }

    /// Configures named connection ports with canvas-space hit bounds.
    pub(super) fn set_connection_ports(
        &mut self,
        mut connect: Option<Connect>,
        ports: impl IntoIterator<Item = (String, ResizeBox)>,
        cx: &mut Context<Self>,
    ) {
        if let Some(model) = &mut connect {
            model.cancel();
        }
        self.manipulation.connect = connect;
        self.manipulation.ports.clear();
        for (key, rect) in ports {
            if rect.valid()
                && rect.width > 0.
                && rect.height > 0.
                && !self.manipulation.ports.iter().any(|(id, _)| id == &key)
            {
                self.manipulation.ports.push((key, rect));
            }
        }
        self.manipulation.focus.retain(|key, _| {
            self.manipulation.connect.is_some()
                && self.manipulation.ports.iter().any(|(id, _)| id == key)
        });
        cx.notify();
    }

    /// Returns the connection model for the surface, if enabled.
    #[must_use]
    pub(super) fn connection(&self) -> Option<&Connect> {
        self.manipulation.connect.as_ref()
    }

    fn window_bounds(&self, rect: ResizeBox) -> Rect {
        let viewport = self.viewport.get();
        let surface = self.surface.get();
        let start = viewport.to_screen(rect.origin());
        let end = viewport.to_screen(rect.end());
        Rect {
            left: start.x + surface.x,
            top: start.y + surface.y,
            right: end.x + surface.x,
            bottom: end.y + surface.y,
        }
    }

    fn measured_ports(&self) -> Vec<PartBounds> {
        self.manipulation
            .ports
            .iter()
            .map(|(key, rect)| PartBounds {
                key: key.clone(),
                rect: self.window_bounds(*rect),
            })
            .collect()
    }

    fn touch_box_at(&self, screen: Point) -> Option<(String, ResizeHandle)> {
        self.resize.boxes().iter().rev().find_map(|(key, rect)| {
            let bounds = self.window_bounds(*rect);
            if (self.options.enabled)(key) {
                let width = bounds.right - bounds.left;
                let height = bounds.bottom - bounds.top;
                for handle in BOX_EDGE_HANDLES.into_iter().rev() {
                    let offset = box_handle_offset(handle, width, height);
                    // The absolute handles are positioned inside the box's one-pixel border.
                    let left = bounds.left + 1. + offset.x;
                    let top = bounds.top + 1. + offset.y;
                    if (left..left + BOX_HANDLE_SIZE).contains(&screen.x)
                        && (top..top + BOX_HANDLE_SIZE).contains(&screen.y)
                    {
                        return Some((key.clone(), handle));
                    }
                }
            }
            ((bounds.left..bounds.right).contains(&screen.x)
                && (bounds.top..bounds.bottom).contains(&screen.y))
            .then_some((key.clone(), ResizeHandle::r#move))
        })
    }

    pub(super) fn touch_manipulation(
        &mut self,
        event: &gpui::TouchDragEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use gpui::TouchPhase;
        let sample = |p| Pointer {
            id: 1,
            kind: crate::direct_manipulation::PointerKind::Touch,
            ..Pointer::mouse(Self::screen(p), Default::default())
        };
        if event.phase == TouchPhase::Started {
            if window.default_prevented()
                || self.manipulation.touch_start.is_some()
                || self.pan_button.is_some()
                || self.resize.press.is_some()
                || self.manipulation.pointer_active()
                || self.manipulation.connection_active()
                || self.viewport.space_held
            {
                return;
            }
            let press = sample(event.start_position);
            let ports = self.measured_ports();
            if let Some(port) = ports.iter().rev().find(|p| {
                let r = p.rect;
                (r.left..=r.right).contains(&press.position.x)
                    && (r.top..=r.bottom).contains(&press.position.y)
            }) {
                if !self
                    .manipulation
                    .connect
                    .as_mut()
                    .is_some_and(|c| c.pointer_down(press, &port.key, &ports))
                {
                    return;
                }
                if let Some(focus) = self.manipulation.focus.get(&port.key) {
                    focus.focus(window, cx)
                }
            } else if let Some((key, handle)) = self.touch_box_at(press.position) {
                if !(self.options.enabled)(&key) || !self.resize.pointerdown(&key, handle, press) {
                    return;
                }
                if let Some(focus) = self.handles.get(&(key, handle)) {
                    focus.focus(window, cx);
                }
            } else if self.manipulation.lasso.is_some() {
                if !self.begin_lasso(press) {
                    return;
                }
                self.focus.focus(window, cx);
            } else if let Some(key) = &self.draw_key {
                if !(self.options.enabled)(key)
                    || !self.resize.surface_pointerdown(
                        key,
                        self.viewport.to_canvas(press.position),
                        press,
                    )
                {
                    return;
                }
                self.focus.focus(window, cx);
            } else {
                return;
            }
            self.manipulation.touch_start = Some(event.start_position);
            window.prevent_default();
        } else if self.manipulation.touch_start == Some(event.start_position) {
            match event.phase {
                TouchPhase::Moved => {
                    if self.resize.press.is_some() {
                        self.step_resize(Self::screen(event.position), window.modifiers(), cx);
                    } else {
                        self.manipulation.pointer_move(sample(event.position));
                    }
                }
                TouchPhase::Ended => {
                    self.manipulation.touch_start = None;
                    if let Some(press) = self.resize.press.as_ref() {
                        let delta = event.position - event.start_position;
                        let tap = self.options.content.is_some()
                            && press.handle == Some(ResizeHandle::r#move)
                            && self.resize.draft().is_none()
                            && delta.x.abs().max(delta.y.abs()) < px(3.);
                        if tap {
                            self.forward_content_tap(
                                press.key.clone(),
                                event.start_position,
                                window,
                                cx,
                            );
                        }
                        self.finish_resize(cx);
                    } else {
                        self.manipulation.pointer_up(
                            sample(event.position),
                            InputEvent::TouchDrag(event.clone()),
                        );
                    }
                }
                TouchPhase::Cancelled => {
                    if self.resize.press.is_some() {
                        self.cancel(cx);
                    } else {
                        self.manipulation.cancel();
                    }
                }
                TouchPhase::Started => unreachable!(),
            }
        } else {
            return;
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn forward_content_tap(
        &self,
        key: String,
        position: gpui::Point<Pixels>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        // GPUI skips tap synthesis once a view has claimed the touch for dragging.
        let view = cx.weak_entity();
        window.defer(cx, move |window, cx| {
            let Some(view) = view.upgrade() else { return };
            let canvas = view.read(cx);
            if canvas.touch_box_at(Self::screen(position))
                != Some((key.clone(), ResizeHandle::r#move))
                || canvas.resize.press.is_some()
                || canvas.manipulation.touch_start.is_some()
            {
                return;
            }
            let down = gpui::MouseDownEvent {
                button: MouseButton::Left,
                position,
                click_count: 1,
                ..Default::default()
            };
            let up = gpui::MouseUpEvent {
                button: MouseButton::Left,
                position,
                click_count: 1,
                ..Default::default()
            };
            window.dispatch_event(gpui::PlatformInput::MouseDown(down), cx);
            window.dispatch_event(gpui::PlatformInput::MouseUp(up), cx);
        });
    }

    pub(super) fn begin_lasso(&mut self, event: Pointer) -> bool {
        if self.manipulation.lasso.is_none() || self.manipulation.connection_active() {
            return false;
        }
        let items: Vec<_> = self
            .resize
            .boxes()
            .iter()
            .map(|(key, rect)| PartBounds {
                key: key.clone(),
                rect: self.window_bounds(*rect),
            })
            .collect();
        let overlaps = |item: &PartBounds| {
            let p = event.position;
            p.x >= item.rect.left
                && p.x <= item.rect.right
                && p.y >= item.rect.top
                && p.y <= item.rect.bottom
        };
        if items.iter().any(overlaps) {
            return false;
        }
        self.manipulation
            .lasso
            .as_mut()
            .is_some_and(|lasso| lasso.pointer_down(event, as_rect(self.surface.get()), &items))
    }

    pub(super) fn connection_key(&mut self, event: &KeyDownEvent) -> bool {
        let ports = self.measured_ports();
        self.manipulation.connect.as_mut().is_some_and(|connect| {
            if connect.pointer_active() && !matches!(event.keystroke.key.as_str(), "escape" | "tab")
            {
                return false;
            }
            connect.key_down(event, &ports)
        })
    }

    pub(super) fn port_elements(
        &mut self,
        transform: Viewport,
        cx: &mut Context<Self>,
    ) -> Vec<Stateful<Div>> {
        let Some(connect) = &self.manipulation.connect else {
            return Vec::new();
        };
        self.manipulation
            .ports
            .iter()
            .map(|(key, rect)| {
                let focus = self
                    .manipulation
                    .focus
                    .entry(key.clone())
                    .or_insert_with(|| cx.focus_handle().tab_stop(true))
                    .clone();
                let mouse_focus = focus.clone();
                let mouse_key = key.clone();
                let keyboard_key = key.clone();
                let id: gpui::SharedString = format!("canvas-port-{key}").into();
                let origin = transform.to_screen(rect.origin());
                div()
                    .debug_selector(|| id.to_string())
                    .id(id)
                    .track_focus(&focus)
                    .tab_stop(true)
                    .role(Role::Button)
                    .aria_label((self.options.label)(key))
                    .cursor(CursorStyle::Crosshair)
                    .absolute()
                    .left(px(origin.x as f32))
                    .top(px(origin.y as f32))
                    .w(px((rect.width * transform.zoom) as f32))
                    .h(px((rect.height * transform.zoom) as f32))
                    .rounded_full()
                    .border_1()
                    .border_color(rgb(0x103f83))
                    .bg(rgb(match connect.role(key) {
                        Some(ConnectRole::Source | ConnectRole::Target) => 0x145fc0,
                        Some(ConnectRole::Candidate) => 0xbcd8ff,
                        None => 0xffffff,
                    }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                            if this.viewport.space_held
                                || this.pan_button.is_some()
                                || this.resize.press.is_some()
                                || this
                                    .manipulation
                                    .lasso
                                    .as_ref()
                                    .is_some_and(Lasso::pointer_active)
                            {
                                return;
                            }
                            let ports = this.measured_ports();
                            if this.manipulation.connect.as_mut().is_some_and(|connect| {
                                connect.pointer_down(event.into(), &mouse_key, &ports)
                            }) {
                                mouse_focus.focus(window, cx);
                                cx.stop_propagation();
                                cx.notify();
                            }
                        }),
                    )
                    .on_key_down(cx.listener(move |this, event: &gpui::KeyDownEvent, _, cx| {
                        let stroke = &event.keystroke;
                        let modifiers = stroke.modifiers;
                        if this.manipulation.connection_active()
                            || this.manipulation.pointer_active()
                            || this.pan_button.is_some()
                            || this.resize.press.is_some()
                            || modifiers.alt
                            || modifiers.control
                            || modifiers.function
                            || modifiers.platform
                            || !matches!(stroke.key.as_str(), "enter" | "space")
                        {
                            return;
                        }
                        let ports = this.measured_ports();
                        if let Some(connect) = &mut this.manipulation.connect
                            && connect.start(&keyboard_key, &ports)
                        {
                            cx.notify();
                        }
                        cx.stop_propagation();
                    }))
            })
            .collect()
    }
}

fn as_rect(rect: ResizeBox) -> Rect {
    Rect {
        left: rect.x,
        top: rect.y,
        right: rect.x + rect.width,
        bottom: rect.y + rect.height,
    }
}

pub(super) fn paint_previews(
    bounds: Bounds<Pixels>,
    window: &mut Window,
    lasso: Option<Rect>,
    connection: Option<(Point, Point)>,
) {
    let pixels = |p: Point| point(px(p.x as f32), px(p.y as f32));
    if let Some(rect) = lasso {
        let rect = Bounds::new(
            bounds.origin + point(px(rect.left as f32), px(rect.top as f32)),
            size(px(rect.width() as f32), px(rect.height() as f32)),
        );
        window.paint_quad(gpui::fill(rect, rgb(0x145fc0).opacity(0.2)));
        window.paint_quad(gpui::outline(
            rect,
            rgb(0x145fc0),
            gpui::BorderStyle::default(),
        ));
    }
    if let Some((from, to)) = connection {
        let mut path = gpui::PathBuilder::stroke(px(2.));
        path.move_to(bounds.origin + pixels(from));
        path.line_to(bounds.origin + pixels(to));
        if let Ok(path) = path.build() {
            window.paint_path(path, rgb(0x145fc0));
        }
    }
}

#[cfg(all(test, debug_assertions, any(not(sdk_focus), sdk_focus = "layout")))]
mod tests {
    use super::*;
    use crate::{
        canvas::{ConnectOptions, ConnectReason, create_connect},
        direct_manipulation::create_resize,
        layout::tests::CanvasResizeOptions,
        selection::{LassoOptions, LassoReason, create_lasso},
    };
    use gpui::{Modifiers, TestAppContext};
    use std::{cell::RefCell, rc::Rc};

    fn touch(id: u64, phase: gpui::TouchPhase, position: gpui::Point<Pixels>) -> gpui::TouchEvent {
        gpui::TouchEvent {
            id: gpui::TouchId(id),
            phase,
            position,
            ..Default::default()
        }
    }

    fn rect(x: f64, y: f64, width: f64, height: f64) -> ResizeBox {
        ResizeBox {
            x,
            y,
            width,
            height,
        }
    }

    fn viewport() -> Viewport {
        Viewport::checked(Point { x: 30., y: 20. }, 2., 0.1, 4.).unwrap()
    }

    #[gpui::test]
    #[cfg(debug_assertions)]
    fn canvas_tap_leaves_text_focus_inside_the_box(cx: &mut TestAppContext) {
        use gpui::{AppContext, Focusable, IntoElement, TouchPhase::*};
        let mut input = None;
        let (_view, cx) = cx.add_window_view(|window, cx| {
            let editor = cx.new(|cx| crate::text::TextInput::new("Name", window, cx));
            input = Some(editor.clone());
            CanvasView::new(
                viewport(),
                create_resize([("box".into(), rect(35., 40., 140., 40.))]),
                CanvasResizeOptions {
                    content: Some(Box::new(move |_, _| editor.clone().into_any_element())),
                    ..Default::default()
                },
                window,
                cx,
            )
        });
        let input = input.unwrap();
        let pos = cx.debug_bounds("box-move").unwrap().origin + point(px(35.), px(16.));
        cx.simulate_event(touch(1, Started, pos));
        cx.simulate_event(touch(1, Ended, pos));
        cx.update(|window, app| assert!(input.read(app).focus_handle(app).is_focused(window)));
        cx.simulate_keystrokes("a");
        input.read_with(cx, |input, _| assert_eq!(input.value(), "a"));
    }

    #[gpui::test]
    fn canvas_content_tap_activates_once_but_drag_and_cancel_do_not(cx: &mut TestAppContext) {
        use gpui::{IntoElement, TouchPhase::*};
        let count = Rc::new(std::cell::Cell::new(0));
        let clicks = count.clone();
        let (_view, cx) = cx.add_window_view(|window, cx| {
            CanvasView::new(
                viewport(),
                create_resize([("box".into(), rect(35., 40., 60., 50.))]),
                CanvasResizeOptions {
                    content: Some(Box::new(move |_, _| {
                        let clicks = clicks.clone();
                        div()
                            .id("inner")
                            .size_full()
                            .on_click(move |_, _, _| clicks.set(clicks.get() + 1))
                            .into_any_element()
                    })),
                    ..Default::default()
                },
                window,
                cx,
            )
        });
        let body = cx.debug_bounds("box-move").unwrap().center();
        cx.simulate_event(touch(1, Started, body));
        cx.simulate_event(touch(1, Ended, body));
        assert_eq!(count.get(), 1);
        cx.simulate_event(touch(2, Started, body));
        cx.simulate_event(touch(2, Cancelled, body));
        cx.simulate_event(touch(3, Started, body));
        cx.simulate_event(touch(3, Moved, body + point(px(10.), px(0.))));
        cx.simulate_event(touch(3, Ended, body));
        assert_eq!(count.get(), 1);
    }

    #[gpui::test]
    fn native_touch_box_edit_keeps_the_first_finger_and_uses_zoom(cx: &mut TestAppContext) {
        use crate::{
            direct_manipulation::{ResizeChange, create_resize},
            layout::tests::{CanvasResizeOptions, ResizePreviewChanged},
        };
        use gpui::TouchPhase::*;

        let initial = rect(35., 40., 60., 50.);
        let (view, cx) = cx.add_window_view(|window, cx| {
            CanvasView::new(
                viewport(),
                create_resize([("box".into(), initial)]),
                CanvasResizeOptions::default(),
                window,
                cx,
            )
        });
        let events = Rc::new(RefCell::new(Vec::new()));
        cx.update(|_, app| {
            let preview = events.clone();
            app.subscribe(&view, move |_, event: &ResizePreviewChanged, _| {
                preview.borrow_mut().push(if event.0.is_some() {
                    "preview"
                } else {
                    "clear"
                });
            })
            .detach();
            let changes = events.clone();
            app.subscribe(&view, move |_, _: &ResizeChange, _| {
                changes.borrow_mut().push("commit");
            })
            .detach();
        });
        let edge = cx.debug_bounds("box-E").expect("east handle").center();
        let resized = edge + point(px(40.), px(10.));
        cx.simulate_event(touch(1, Started, edge));
        cx.simulate_event(touch(1, Moved, resized));
        cx.simulate_event(touch(2, Started, edge));
        cx.simulate_event(touch(2, Moved, resized + point(px(60.), px(50.))));
        cx.simulate_event(touch(2, Cancelled, resized));
        cx.simulate_event(touch(3, Started, edge));
        view.read_with(cx, |view, _| {
            assert_eq!(view.resize().boxes()["box"], initial);
            assert_eq!(view.resize().r#box("box"), Some(rect(35., 40., 80., 50.)));
        });
        cx.simulate_event(touch(1, Ended, resized));
        cx.simulate_event(touch(3, Moved, resized + point(px(100.), px(0.))));
        cx.simulate_event(touch(3, Ended, resized));
        assert_eq!(*events.borrow(), ["preview", "preview", "clear", "commit"]);

        let body = cx.debug_bounds("box-move").expect("box body").center();
        let moved = body + point(px(-30.), px(24.));
        let resized_box = rect(35., 40., 80., 50.);
        let moved_box = rect(20., 52., 80., 50.);
        cx.simulate_event(touch(4, Started, body));
        cx.simulate_event(touch(4, Moved, moved));
        view.read_with(cx, |view, _| {
            assert_eq!(view.resize().boxes()["box"], resized_box);
            assert_eq!(view.resize().r#box("box"), Some(moved_box));
        });
        cx.simulate_event(touch(4, Cancelled, moved));
        cx.simulate_event(touch(4, Ended, moved));
        assert_eq!(
            *events.borrow(),
            [
                "preview", "preview", "clear", "commit", "preview", "preview", "clear",
            ]
        );
        view.read_with(cx, |view, _| {
            assert_eq!(view.resize().r#box("box"), Some(resized_box));
            assert!(view.resize().draft().is_none());
            assert_eq!(view.viewport.get(), viewport());
        });
        cx.simulate_event(touch(5, Started, body));
        cx.simulate_event(touch(5, Moved, moved));
        cx.simulate_keystrokes("escape");
        cx.simulate_event(touch(5, Ended, moved));
        assert_eq!(
            view.read_with(cx, |view, _| view.resize().boxes()["box"]),
            resized_box
        );

        cx.simulate_event(touch(6, Started, body));
        cx.simulate_event(touch(6, Moved, moved));
        cx.simulate_event(touch(6, Ended, moved));
        assert_eq!(
            view.read_with(cx, |view, _| view.resize().boxes()["box"]),
            moved_box
        );
        assert_eq!(
            events
                .borrow()
                .iter()
                .filter(|event| **event == "commit")
                .count(),
            2
        );
    }

    #[gpui::test]
    fn native_touch_draw_uses_window_origin_and_zoom(cx: &mut TestAppContext) {
        use crate::{direct_manipulation::create_resize, layout::tests::CanvasResizeOptions};
        use gpui::TouchPhase::*;
        use gpui::{AppContext, Entity, ParentElement, Styled};

        struct Inset(Entity<CanvasView>);
        impl gpui::Render for Inset {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl gpui::IntoElement {
                div()
                    .size_full()
                    .pl(px(50.))
                    .pt(px(35.))
                    .child(self.0.clone())
            }
        }

        let (root, cx) = cx.add_window_view(|window, cx| {
            Inset(cx.new(|cx| {
                CanvasView::new(
                    viewport(),
                    create_resize([]),
                    CanvasResizeOptions {
                        enabled: Box::new(|key| key != "disabled"),
                        ..Default::default()
                    },
                    window,
                    cx,
                )
            }))
        });
        let view = root.read_with(cx, |root, _| root.0.clone());
        let start = point(px(210.), px(175.));
        let end = point(px(150.), px(135.));
        let expected = rect(35., 40., 30., 20.);
        for (id, key, end, phase, expected) in [
            (1, "tap", start, Ended, None),
            (2, "cancelled", end, Cancelled, None),
            (3, "drawn", end, Ended, Some(expected)),
            (4, "disabled", end + point(px(70.), px(0.)), Ended, None),
        ] {
            view.update(cx, |view, _| view.set_draw_key(Some(key.into())));
            let start = if key == "disabled" {
                start + point(px(70.), px(0.))
            } else {
                start
            };
            cx.simulate_event(touch(id, Started, start));
            cx.simulate_event(touch(id, Moved, end));
            view.read_with(cx, |view, _| {
                assert!(!view.resize().boxes().contains_key(key));
                if key == "drawn" {
                    assert_eq!(view.resize().r#box(key), expected);
                }
            });
            cx.simulate_event(touch(id, phase, end));
            view.read_with(cx, |view, _| {
                assert_eq!(view.resize().boxes().get(key).copied(), expected);
                assert!(view.resize().draft().is_none());
                if key != "disabled" {
                    assert_eq!(view.viewport.get(), viewport());
                }
            });
        }
    }

    #[gpui::test]
    fn canvas_reads_one_controlled_lasso_snapshot_for_all_items(cx: &mut TestAppContext) {
        let reads = Rc::new(std::cell::Cell::new(0));
        let count = reads.clone();
        let (_, cx) = cx.add_window_view(|window, cx| {
            let mut view = CanvasView::new(
                viewport(),
                create_resize([
                    ("a".into(), rect(40., 40., 30., 30.)),
                    ("b".into(), rect(80., 40., 30., 30.)),
                ]),
                CanvasResizeOptions::default(),
                window,
                cx,
            );
            let draft = crate::selection::LassoDraftKey {
                get: Rc::new(move || {
                    count.set(count.get() + 1);
                    Some(LassoDraft {
                        left: 0.,
                        top: 0.,
                        right: 75.,
                        bottom: 75.,
                        keys: vec!["a".into()],
                    })
                }),
                set: Rc::new(|_| {}),
            };
            view.set_lasso(
                Some(create_lasso(
                    vec![],
                    LassoOptions {
                        draft: Some(draft),
                        ..Default::default()
                    },
                )),
                cx,
            );
            view
        });
        cx.update(|window, cx| {
            reads.set(0);
            window.refresh();
            window.draw(cx).clear(cx);
            assert_eq!(reads.get(), 1);
        });
    }

    #[gpui::test]
    fn native_lasso_previews_then_commits_on_release_and_cancels_with_escape(
        cx: &mut TestAppContext,
    ) {
        let recorded = Rc::new(RefCell::new(Vec::new()));
        let values = recorded.clone();
        let (view, cx) = cx.add_window_view(|window, cx| {
            let mut view = CanvasView::new(
                viewport(),
                create_resize([
                    ("hit".into(), rect(40., 40., 30., 30.)),
                    ("locked".into(), rect(80., 40., 30., 30.)),
                ]),
                CanvasResizeOptions::default(),
                window,
                cx,
            );
            view.set_lasso(
                Some(create_lasso(
                    vec!["previous".into()],
                    LassoOptions {
                        selectable: Some(Box::new(|key| key != "locked")),
                        set: Some(Box::new(move |keys, change| {
                            values.borrow_mut().push((keys, change.reason));
                            true
                        })),
                        ..Default::default()
                    },
                )),
                cx,
            );
            view
        });
        let origin = view.read_with(cx, |view, _| view.surface.get().origin());
        let at = |x, y| point(px(origin.x as f32 + x), px(origin.y as f32 + y));
        let start = at(75., 65.);
        let end = at(260., 180.);
        let left = MouseButton::Left;
        let shift = Modifiers {
            shift: true,
            ..Default::default()
        };
        cx.simulate_mouse_down(start, left, shift);
        cx.simulate_mouse_move(at(76., 66.), left, shift);
        assert!(view.read_with(cx, |view, _| view.lasso().unwrap().draft().is_none()));
        cx.simulate_mouse_move(end, left, shift);
        view.read_with(cx, |view, _| {
            let lasso = view.lasso().unwrap();
            assert_eq!(lasso.style(), Some(as_rect(rect(75., 65., 185., 115.))));
            assert_eq!(lasso.draft().unwrap().keys, ["previous", "hit"]);
            assert_eq!(lasso.selection(), ["previous"]);
        });
        assert!(recorded.borrow().is_empty());
        cx.simulate_mouse_up(end, left, shift);
        assert_eq!(
            *recorded.borrow(),
            [(
                vec!["previous".to_string(), "hit".to_string()],
                LassoReason::Lasso
            )]
        );
        view.read_with(cx, |view, _| {
            let lasso = view.lasso().unwrap();
            assert_eq!(lasso.selection(), ["previous", "hit"]);
            assert!(lasso.style().is_none());
        });

        cx.simulate_mouse_down(start, left, Modifiers::default());
        cx.simulate_mouse_move(end, left, Modifiers::default());
        cx.simulate_keystrokes("escape");
        cx.simulate_mouse_up(end, left, Modifiers::default());
        assert_eq!(recorded.borrow().len(), 1);
        view.read_with(cx, |view, _| {
            let lasso = view.lasso().unwrap();
            assert!(lasso.draft().is_none());
            assert_eq!(lasso.selection(), ["previous", "hit"]);
        });
        use gpui::TouchPhase::*;
        cx.simulate_event(touch(1, Started, start));
        cx.simulate_event(touch(1, Moved, end));
        cx.simulate_event(touch(2, Started, end));
        cx.simulate_event(touch(2, Ended, start));
        assert!(view.read_with(cx, |v, _| v.lasso().unwrap().draft().is_some()));
        cx.simulate_event(touch(1, Cancelled, end));
        assert_eq!(recorded.borrow().len(), 1);
        cx.simulate_event(touch(3, Started, start));
        cx.simulate_event(touch(3, Moved, end));
        cx.simulate_event(touch(3, Ended, end));
        assert_eq!(recorded.borrow().len(), 2);
    }

    #[gpui::test]
    fn native_ports_use_keyboard_navigation_and_pixel_radius_pointer_snapping(
        cx: &mut TestAppContext,
    ) {
        let recorded = Rc::new(RefCell::new(Vec::new()));
        let values = recorded.clone();
        let (view, cx) = cx.add_window_view(|window, cx| {
            let mut view = CanvasView::new(
                viewport(),
                create_resize([]),
                CanvasResizeOptions::default(),
                window,
                cx,
            );
            view.set_connection_ports(
                Some(create_connect(ConnectOptions {
                    can_connect: Some(Box::new(|_, to| to.ends_with(".in"))),
                    connect: Some(Box::new(move |from, to, change| {
                        use crate::kernel::InputEvent;
                        match (change.reason, change.event) {
                            (ConnectReason::ConnectKey, Some(InputEvent::Key(key))) => {
                                assert_eq!(key.keystroke.key, "enter")
                            }
                            (ConnectReason::Drag, Some(InputEvent::MouseUp(up))) => {
                                assert_eq!(up.button, MouseButton::Left)
                            }
                            (ConnectReason::Drag, Some(InputEvent::TouchDrag(end))) => {
                                assert_eq!(end.phase, gpui::TouchPhase::Ended)
                            }
                            other => panic!("unexpected connection input {other:?}"),
                        }
                        values
                            .borrow_mut()
                            .push((from.to_owned(), to.to_owned(), change.reason));
                        true
                    })),
                    ..Default::default()
                })),
                [
                    ("out".into(), rect(40., 30., 10., 10.)),
                    ("east.in".into(), rect(140., 30., 10., 10.)),
                    ("south.in".into(), rect(40., 100., 10., 10.)),
                ],
                cx,
            );
            view
        });
        let from = cx.debug_bounds("canvas-port-out").unwrap().center();
        let east = cx.debug_bounds("canvas-port-east.in").unwrap().center();
        let south = cx.debug_bounds("canvas-port-south.in").unwrap().center();
        let left = MouseButton::Left;
        let modifiers = Modifiers::default();
        cx.simulate_mouse_down(from, left, modifiers);
        cx.simulate_mouse_up(from, left, modifiers);

        cx.simulate_keystrokes("enter");
        view.read_with(cx, |view, _| {
            let connect = view.connection().unwrap();
            let draft = connect.draft().unwrap();
            assert!(draft.keyboard);
            assert_eq!(draft.from, "out");
            assert_eq!(draft.to, None);
            assert_eq!(connect.role("out"), Some(ConnectRole::Source));
            assert_eq!(connect.role("east.in"), Some(ConnectRole::Candidate));
        });
        cx.simulate_keystrokes("down left");
        view.read_with(cx, |view, _| {
            let draft = view.connection().unwrap().draft().unwrap();
            assert_eq!(draft.to.as_deref(), Some("south.in"));
            assert_eq!(draft.point(), CanvasView::screen(south));
        });
        cx.simulate_keystrokes("escape");
        assert!(recorded.borrow().is_empty());
        assert!(view.read_with(cx, |view, _| view.connection().unwrap().draft().is_none()));

        cx.simulate_keystrokes("space down right enter");
        let keyboard = (
            "out".to_owned(),
            "east.in".to_owned(),
            ConnectReason::ConnectKey,
        );
        assert_eq!(
            recorded.borrow().as_slice(),
            std::slice::from_ref(&keyboard)
        );
        assert!(view.read_with(cx, |view, _| view.connection().unwrap().draft().is_none()));

        cx.simulate_mouse_down(from, left, modifiers);
        let outside = east - point(px(29.), px(0.));
        cx.simulate_mouse_move(outside, left, modifiers);
        view.read_with(cx, |view, _| {
            let draft = view.connection().unwrap().draft().unwrap();
            assert_eq!(draft.to, None);
            assert_eq!(draft.point(), CanvasView::screen(outside));
        });
        let near = east - point(px(28.), px(0.));
        cx.simulate_mouse_move(near, left, modifiers);
        view.read_with(cx, |view, _| {
            let connect = view.connection().unwrap();
            assert_eq!(connect.role("east.in"), Some(ConnectRole::Target));
            assert_eq!(connect.draft().unwrap().point(), CanvasView::screen(east));
        });
        assert_eq!(recorded.borrow().len(), 1);
        cx.simulate_mouse_up(near, left, modifiers);
        assert_eq!(
            *recorded.borrow(),
            [
                keyboard,
                ("out".to_owned(), "east.in".to_owned(), ConnectReason::Drag),
            ]
        );
        assert!(view.read_with(cx, |view, _| view.connection().unwrap().draft().is_none()));
        use gpui::TouchPhase::*;
        cx.simulate_event(touch(4, Started, from));
        cx.simulate_event(touch(4, Moved, east));
        cx.simulate_event(touch(4, Ended, east));
        assert_eq!(recorded.borrow().len(), 3);
    }
}
