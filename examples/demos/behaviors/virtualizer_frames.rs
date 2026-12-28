// Adapted from UI SDK's virtualizer-frames example (Apache-2.0).
use crate::shared::styles;
use gpui::{
    App, Context, Entity, FocusHandle, Focusable, MouseButton, MouseDownEvent, Render, Role,
    ScrollHandle, Window, div, prelude::*, px,
};
use gpui_ui_sdk::{
    button::Button,
    lists::{VirtualAlign, Virtualizer, VirtualizerOptions, create_virtualizer},
};
use std::{cell::Cell, rc::Rc};

const SCENE_LENGTH: usize = 300;
const COUNT: usize = SCENES.len() * SCENE_LENGTH;
const WIDTH: f32 = 104.;

fn timecode(frame: usize) -> String {
    let stamp = format!("{:02}:{:02}", frame / 60 % 60, frame % 60);
    if frame >= 3600 {
        format!("{}:{stamp}", frame / 3600)
    } else {
        stamp
    }
}

const SCENES: [(&str, f32, f32, f32); 18] = [
    ("First Light", 30., 215., 0.76),
    ("Harbor at Dawn", 35., 220., 0.80),
    ("Fish Market", 210., 40., 0.86),
    ("Train North", 220., 140., 0.80),
    ("Wheat Fields", 230., 85., 0.88),
    ("Storm", 245., 160., 0.52),
    ("Lighthouse", 280., 230., 0.40),
    ("Morning After", 60., 120., 0.90),
    ("Mountain Road", 200., 150., 0.82),
    ("Village Fair", 25., 60., 0.76),
    ("Night Swim", 255., 210., 0.32),
    ("Letters Home", 45., 30., 0.82),
    ("Desert Crossing", 70., 55., 0.86),
    ("Rooftops", 15., 280., 0.68),
    ("Snowfall", 225., 230., 0.92),
    ("Long Way Home", 310., 160., 0.62),
    ("Sunset Pier", 20., 260., 0.70),
    ("End Credits", 265., 250., 0.26),
];

fn picture(frame: usize) -> gpui::Div {
    use gpui::{
        Bounds, PathBuilder, Pixels, Rgba, canvas, fill, linear_color_stop, linear_gradient, point,
        size,
    };
    use gpui_ui_sdk::color::{Color, ColorGamut, ColorSpace, convert_color, to_gamut};
    use std::f32::consts::{PI, TAU};

    let (_, sky, ground, light) = SCENES[frame / SCENE_LENGTH];
    let pan = (frame % SCENE_LENGTH) as f32 / SCENE_LENGTH as f32;
    let oklch = |l: f32, c: f32, h: f32| {
        let color = Color {
            space: ColorSpace::Oklch,
            coords: [l, c, h].map(|channel| Some(f64::from(channel))),
            alpha: 1.,
        };
        let [r, g, b] = convert_color(to_gamut(color, ColorGamut::Srgb), ColorSpace::Srgb)
            .coords
            .map(|channel| channel.unwrap_or_default().clamp(0., 1.) as f32);
        Rgba { r, g, b, a: 1. }
    };
    let sky_top = oklch(light - 0.14, 0.08, sky);
    let sky_low = oklch(light, 0.07, sky + 25.);
    let sun = oklch((light + 0.22).min(0.98), 0.1, 85.);
    let hill = oklch(light * 0.62, 0.06, ground);
    let field = oklch(light * 0.74, 0.08, ground);
    div()
        .relative()
        .w_full()
        .aspect_ratio(16. / 9.)
        .overflow_hidden()
        .bg(linear_gradient(
            180.,
            linear_color_stop(sky_top, 0.),
            linear_color_stop(sky_low, 1.),
        ))
        .child(
            canvas(
                |_, _, _| (),
                move |bounds: Bounds<Pixels>, (), window, _| {
                    let width = bounds.size.width;
                    let height = bounds.size.height;
                    let at = |x: f32, y: f32| bounds.origin + point(width * x, height * y);
                    for (color, x, y, rx, ry) in [
                        (
                            sun,
                            0.15 + pan * 0.70,
                            0.58 - (pan * PI).sin() * 0.34,
                            0.058,
                            0.103,
                        ),
                        (hill, 0.86 - pan * 0.18, 0.84, 0.455, 0.257),
                        (hill, 0.30 - pan * 0.24, 0.82, 0.574, 0.337),
                    ] {
                        let mut path = PathBuilder::fill();
                        path.move_to(at(x + rx, y));
                        for step in 1..48 {
                            let angle = step as f32 * TAU / 48.;
                            path.line_to(at(x + rx * angle.cos(), y + ry * angle.sin()));
                        }
                        path.close();
                        if let Ok(path) = path.build() {
                            window.paint_path(path, color);
                        }
                    }
                    window.paint_quad(fill(
                        Bounds::new(at(0., 0.74), size(width, height * 0.26)),
                        field,
                    ));
                },
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full(),
        )
}

struct Filmstrip {
    current: Rc<Cell<usize>>,
    list: Entity<Virtualizer>,
    handle: ScrollHandle,
    focus: FocusHandle,
}

impl Filmstrip {
    fn show(&mut self, frame: usize, align: VirtualAlign, cx: &mut Context<Self>) {
        let frame = frame.min(COUNT - 1);
        let changed = self.current.replace(frame) != frame;
        self.list.update(cx, |list, cx| {
            if changed {
                list.refresh(cx);
            }
            list.scroll_to_index(frame, align, cx);
        });
        cx.notify();
    }

    fn key(&mut self, event: &gpui::KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let stroke = &event.keystroke;
        let mods = stroke.modifiers;
        if mods.alt || mods.control || mods.platform || window.default_prevented() {
            return;
        }
        let current = self.current.get();
        let step = if mods.shift { 10 } else { 1 };
        let page = ((self.handle.bounds().size.width / px(WIDTH)) as usize)
            .saturating_sub(1)
            .max(1);
        let frame = match stroke.key.as_str() {
            "left" => current.saturating_sub(step),
            "right" => current + step,
            "pageup" => current.saturating_sub(page),
            "pagedown" => current + page,
            "home" => 0,
            "end" => COUNT - 1,
            _ => return,
        };
        self.show(frame, VirtualAlign::Auto, cx);
        window.prevent_default();
        cx.stop_propagation();
    }

    fn wheel(&mut self, event: &gpui::ScrollEvent, window: &mut Window, cx: &mut Context<Self>) {
        let delta = event.delta.pixel_delta(window.line_height());
        if delta.y.abs() <= delta.x.abs() {
            return;
        }
        let mut offset = self.handle.offset();
        let next = (offset.x + delta.y).clamp(-self.handle.max_offset().x, px(0.));
        if next != offset.x {
            offset.x = next;
            self.handle.set_offset(offset);
            window.prevent_default();
            cx.stop_propagation();
            cx.notify();
        }
    }

    fn scene_button(&self, by: isize, cx: &Context<Self>) -> Button {
        let scene = self.current.get() / SCENE_LENGTH;
        let destination = scene.checked_add_signed(by).filter(|&s| s < SCENES.len());
        let (label, arrow) = if by < 0 {
            ("Previous scene", "‹")
        } else {
            ("Next scene", "›")
        };
        Button::new()
            .aria_label(label)
            .disabled(destination.is_none())
            .focusable_when_disabled(true)
            .size_8()
            .flex()
            .items_center()
            .justify_center()
            .rounded_md()
            .text_xl()
            .when(destination.is_none(), |b| b.opacity(0.4))
            .child(arrow)
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(index) = destination {
                    this.show(index * SCENE_LENGTH, VirtualAlign::Center, cx);
                }
            }))
    }
}

impl Render for Filmstrip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let frame = self.current.get();
        let scene = frame / SCENE_LENGTH;
        let title = SCENES[scene].0;
        let stamp = timecode(frame);
        styles::stack()
            .items_center()
            .gap_2()
            .child(
                div().w_full().max_w(px(320.)).child(
                    picture(frame)
                        .id("viewer")
                        .role(Role::Image)
                        .aria_label(format!("Frame at {stamp}, {title}"))
                        .child(
                            div()
                                .absolute()
                                .right_2()
                                .bottom_2()
                                .px(px(6.))
                                .py(px(2.))
                                .bg(gpui::rgba(0x00000099))
                                .text_color(gpui::white())
                                .text_xs()
                                .child(stamp),
                        ),
                ),
            )
            .child(
                styles::row()
                    .w_full()
                    .max_w(px(320.))
                    .justify_between()
                    .child(self.scene_button(-1, cx))
                    .child(
                        styles::stack()
                            .w_auto()
                            .items_center()
                            .gap_0()
                            .text_sm()
                            .child(title)
                            .child(styles::hint().text_xs().child(format!(
                                "Scene {} of {}",
                                scene + 1,
                                SCENES.len()
                            ))),
                    )
                    .child(self.scene_button(1, cx)),
            )
            .child(
                div()
                    .id("virtual-workbench")
                    .debug_selector(|| "virtual-workbench".into())
                    .role(Role::ListBox)
                    .aria_label("Frames")
                    .aria_orientation(gpui::accesskit::Orientation::Horizontal)
                    .track_focus(&self.focus)
                    .tab_stop(true)
                    .w_full()
                    .h(px(88.))
                    .bg(colors.tint)
                    .focus_visible(styles::search_focus)
                    .capture_any_mouse_down(cx.listener(
                        |this, event: &MouseDownEvent, window, cx| {
                            if event.button == MouseButton::Left {
                                this.focus.focus(window, cx);
                                window.prevent_default();
                            }
                        },
                    ))
                    .on_key_down(cx.listener(Self::key))
                    .on_scroll(cx.listener(Self::wheel))
                    .child(self.list.clone()),
            )
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, cx| {
        let current = Rc::new(Cell::new(0));
        let keep = current.clone();
        let selected = current.clone();
        let view: gpui::WeakEntity<Filmstrip> = cx.weak_entity();
        let list = create_virtualizer(
            VirtualizerOptions {
                count: Box::new(|| COUNT),
                estimate: Box::new(|_| f64::from(WIDTH)),
                horizontal: true,
                keep: Some(Box::new(move || vec![keep.get()])),
                ..Default::default()
            },
            move |item, _, _| {
                let frame = item.index;
                let active = selected.get() == frame;
                let colors = styles::colors();
                let owner = view.clone();
                let stamp = timecode(frame);
                styles::stack()
                    .id(("frame", frame))
                    .debug_selector(move || format!("frame-{frame}"))
                    .role(Role::ListBoxOption)
                    .aria_label(stamp.clone())
                    .aria_selected(active)
                    .aria_position_in_set(frame + 1)
                    .aria_size_of_set(COUNT)
                    .when(active, |row| row.aria_active_descendant())
                    .w(px(WIDTH))
                    .h(px(88.))
                    .px_1()
                    .py_2()
                    .gap_1()
                    .items_center()
                    .text_size(px(11.))
                    .line_height(px(14.))
                    .text_color(if active { colors.ink } else { colors.muted })
                    .child(
                        picture(frame)
                            .border_color(if active {
                                colors.ink
                            } else {
                                colors.line_faint
                            })
                            .when_else(active, |p| p.border_2(), |p| p.border_1()),
                    )
                    .child(stamp)
                    .on_click(move |_, _, cx| {
                        let _ =
                            owner.update(cx, |this, cx| this.show(frame, VirtualAlign::Auto, cx));
                    })
                    .into_any_element()
            },
            cx,
        );
        // The named listbox owns the only tab stop in the strip.
        let _ = list.read(cx).focus_handle(cx).tab_stop(false);
        let handle = ScrollHandle::new();
        list.update(cx, |list, cx| list.connect(handle.clone(), cx));
        Filmstrip {
            list,
            current,
            handle,
            focus: cx.focus_handle().tab_stop(true),
        }
    })
}
