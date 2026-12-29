// Adapted from UI SDK's Preview examples (Apache-2.0).
use crate::shared::{log, styles};
use gpui::{
    App, Bounds, Context, FocusHandle, MouseButton, MouseMoveEvent, Pixels, Point, Render,
    RenderImage, Role, Subscription, Toggled, Window, canvas, div, img, linear_color_stop,
    linear_gradient, prelude::*, px, rgb,
};
use gpui_ui_sdk::direct_manipulation::{
    Change, Input, PartBounds, Preview, PreviewOptions, PreviewReason, create_preview,
};
use gpui_ui_sdk::drag_and_drop::DRAG_THRESHOLD;
use gpui_ui_sdk::focus::nearest_in_direction;
use gpui_ui_sdk::number::{NumberRange, NumberSnap, ScrubEase, scrub_to};
use gpui_ui_sdk::platform::{AnnounceOptions, announce, prepare_announcements};
use std::{cell::RefCell, rc::Rc, sync::Arc};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Example {
    Fonts,
    FontScrub,
    Themes,
    Tabs,
    Wallpaper,
    Filters,
}

impl Example {
    fn labels(self) -> &'static [&'static str] {
        match self {
            Self::Fonts => &["Modern", "Classic", "Typewriter", "Handwritten"],
            Self::FontScrub => &["Sans", "Serif", "Mono"],
            Self::Themes => &["Light", "Dark", "Sepia", "Contrast"],
            Self::Tabs => &["Inbox", "Drafts", "Sent", "Spam"],
            Self::Wallpaper => &["Dawn", "Dunes", "Lagoon", "Meadow", "Dusk", "Night"],
            Self::Filters => &["Normal", "Mono", "Warm", "Vivid", "Fade"],
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::Fonts | Self::FontScrub => "Font",
            Self::Themes => "Theme",
            Self::Tabs => "Mailboxes",
            Self::Wallpaper => "Wallpaper",
            Self::Filters => "Filter",
        }
    }

    fn paint(key: &str) -> gpui::Background {
        let (top, bottom) = match key {
            "Dunes" => (0xf8e2bd, 0xc57f4c),
            "Lagoon" => (0x17788a, 0xa8ecd4),
            "Meadow" => (0xb9e3f2, 0x68b061),
            "Dusk" => (0x29285c, 0xee8d6d),
            "Night" => (0x0c122e, 0x40569c),
            _ => (0x5f6fb6, 0xffd3a0),
        };
        linear_gradient(
            175.,
            linear_color_stop(rgb(top), 0.),
            linear_color_stop(rgb(bottom), 1.),
        )
    }

    fn scrub(self) -> bool {
        matches!(self, Self::FontScrub | Self::Filters)
    }
}

struct Options {
    example: Example,
    keys: Vec<&'static str>,
    order: Option<Vec<&'static str>>,
    drag: Option<TabDrag>,
    tab_offset: Option<Pixels>,
    active: &'static str,
    focus: Vec<FocusHandle>,
    group: FocusHandle,
    _blur: Subscription,
    _activation: Subscription,
    announcement: Rc<RefCell<Option<String>>>,
    bounds: Rc<RefCell<Vec<Bounds<Pixels>>>>,
    preview: Preview,
    photos: Vec<Arc<RenderImage>>,
}

struct TabDrag {
    key: &'static str,
    down: Point<Pixels>,
    start: Pixels,
    slots: Vec<f64>,
    widths: Vec<Pixels>,
    from: usize,
}

fn tab_offsets(widths: impl IntoIterator<Item = Pixels>) -> Vec<Pixels> {
    let mut left = px(0.);
    widths
        .into_iter()
        .map(|width| {
            let at = left;
            left += width + px(4.);
            at
        })
        .collect()
}

impl Options {
    fn press_tab(&mut self, key: &'static str, down: Point<Pixels>) {
        let bounds = self.bounds.borrow();
        if bounds.len() != self.keys.len() {
            return;
        }
        let Some(from) = self.keys.iter().position(|&candidate| candidate == key) else {
            return;
        };
        let widths: Vec<_> = bounds.iter().map(|bounds| bounds.size.width).collect();
        let slots = tab_offsets(
            widths
                .iter()
                .enumerate()
                .filter(|(index, _)| *index != from)
                .map(|(_, width)| *width)
                .chain(std::iter::once(widths[from])),
        );
        let start = slots[from];
        self.drag = Some(TabDrag {
            key,
            down,
            start,
            slots: slots
                .into_iter()
                .map(|slot| f32::from(slot).into())
                .collect(),
            widths,
            from,
        });
        self.order = None;
        self.tab_offset = None;
    }

    fn motion(&mut self, event: &MouseMoveEvent) {
        let pressed = event.pressed_button == Some(MouseButton::Left);
        if let Some(drag) = &self.drag {
            if !pressed {
                self.finish_tab();
                return;
            }
            let dx = event.position.x - drag.down.x;
            let dy = event.position.y - drag.down.y;
            if self.order.is_none() && dx.abs() < DRAG_THRESHOLD && dy.abs() < DRAG_THRESHOLD {
                return;
            }
            let left = scrub_to(
                f32::from(drag.start + dx).into(),
                NumberRange {
                    min: 0.,
                    max: drag.slots.last().copied().unwrap_or_default(),
                    step: 1.,
                    large_step: None,
                    small_step: None,
                    snap: Some(NumberSnap {
                        points: &drag.slots,
                        threshold: 12.,
                    }),
                },
                !event.modifiers.control && !event.modifiers.platform,
                ScrubEase::Off,
            )
            .value;
            let target = drag
                .slots
                .iter()
                .enumerate()
                .min_by(|(_, a), (_, b)| (*a - left).abs().total_cmp(&(*b - left).abs()))
                .map_or(0, |(index, _)| index);
            let mut order = self.keys.clone();
            order.remove(drag.from);
            order.insert(target, drag.key);
            let mut widths = drag.widths.clone();
            let width = widths.remove(drag.from);
            widths.insert(target, width);
            self.tab_offset = Some(px(left as f32) - tab_offsets(widths)[target]);
            self.order = Some(order);
        } else if self.preview.dragging() {
            if pressed {
                self.preview.pointer_move(event.into());
            } else {
                self.preview.pointer_up(event.into());
            }
        }
    }

    fn finish_tab(&mut self) -> bool {
        self.drag = None;
        self.tab_offset = None;
        if let Some(order) = self.order.take() {
            self.keys = order;
            true
        } else {
            false
        }
    }

    fn release(&mut self, event: &gpui::MouseUpEvent, inside: bool) {
        let clicked = self.drag.as_ref().map(|drag| drag.key);
        if self.finish_tab() {
            return;
        }
        if let Some(tab) = clicked {
            if inside
                && self
                    .keys
                    .iter()
                    .position(|&key| key == tab)
                    .and_then(|index| self.bounds.borrow().get(index).copied())
                    .is_some_and(|bounds| bounds.contains(&event.position))
            {
                self.preview
                    .choose(Some(tab), Some(Input::Pointer(event.into())));
            }
        } else if self.preview.dragging() {
            self.preview.pointer_up(event.into());
        }
    }

    fn key(
        &mut self,
        key: &'static str,
        event: &gpui::KeyDownEvent,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let index = self
            .keys
            .iter()
            .position(|candidate| *candidate == key)
            .unwrap_or_default();
        if event.keystroke.key == "escape" && self.drag.is_some() {
            self.cancel();
            return true;
        }
        if self.preview.key_down(&event.keystroke, key) {
            return true;
        }
        let length = self.keys.len();
        let tabs = self.example == Example::Tabs;
        let modifiers = event.keystroke.modifiers;
        if !tabs && (modifiers.alt || modifiers.control || modifiers.platform) {
            return false;
        }
        let horizontal = !matches!(self.example, Example::Fonts | Example::Themes);
        let vertical = !matches!(self.example, Example::Tabs | Example::FontScrub);
        let offset = match event.keystroke.key.as_str() {
            "left" if horizontal => -1,
            "right" if horizontal => 1,
            "up" if vertical => -1,
            "down" if vertical => 1,
            "home" => -(index as isize),
            "end" => (length - 1 - index) as isize,
            _ => return false,
        };
        let mut next = (index as isize + offset).clamp(0, length as isize - 1) as usize;
        if self.example == Example::Wallpaper {
            let direction = match event.keystroke.key.as_str() {
                "left" => Some([-1., 0.]),
                "right" => Some([1., 0.]),
                "up" => Some([0., -1.]),
                "down" => Some([0., 1.]),
                _ => None,
            };
            if let Some(direction) = direction {
                let bounds = self.bounds.borrow();
                next = bounds
                    .get(index)
                    .and_then(|&from| {
                        nearest_in_direction(
                            from.into(),
                            bounds
                                .iter()
                                .enumerate()
                                .map(|(index, &rect)| (index, rect.into())),
                            direction,
                        )
                    })
                    .unwrap_or(index);
            }
        }
        if tabs && event.keystroke.modifiers.alt {
            self.keys.remove(index);
            self.keys.insert(next, key);
            return true;
        }
        let next_key = self.keys[next];
        self.active = next_key;
        let focus_index = self
            .example
            .labels()
            .iter()
            .position(|key| *key == next_key)
            .unwrap_or_default();
        self.focus[focus_index].focus(window, cx);
        if tabs {
            self.preview
                .choose(Some(next_key), Some(Input::Key(&event.keystroke)));
        } else {
            self.preview.show(
                Some(next_key),
                Change::new(
                    PreviewReason::ListNavigation,
                    Some(Input::Key(&event.keystroke)),
                ),
            );
            if let Some(message) = self.announcement.borrow_mut().take() {
                announce(message, AnnounceOptions::default(), cx);
            }
        }
        true
    }

    fn cancel(&mut self) {
        self.drag = None;
        self.order = None;
        self.tab_offset = None;
        self.preview.cancel();
        self.preview
            .clear(Change::new(PreviewReason::FocusOut, None));
    }

    fn sample(&self, active: &str) -> gpui::Stateful<gpui::Div> {
        let colors = styles::colors();
        let panel = div()
            .id(match self.example {
                Example::Tabs => "mailbox-panel",
                Example::Wallpaper => "wallpaper-screen",
                _ => "preview-sample",
            })
            .p_4()
            .rounded_md()
            .bg(colors.surface_2)
            .min_h(px(110.));
        match self.example {
            Example::Fonts | Example::FontScrub => {
                let family = match active {
                    "Classic" | "Serif" => crate::shared::SERIF_FONT,
                    "Typewriter" | "Mono" => crate::shared::MONO_FONT,
                    "Handwritten" => crate::shared::SCRIPT_FONT,
                    _ => crate::shared::SANS_FONT,
                };
                let panel = panel.font_family(family);
                if self.example == Example::Fonts {
                    panel
                        .child(div().font_weight(gpui::FontWeight::SEMIBOLD).child("Trip Notes"))
                        .child(div().mt_2().child(
                            "The ferry leaves at nine. The bakery by the dock opens at seven, so there is time for coffee first.",
                        ))
                        .child(div().mt_2().child("Bring a jacket for the ride back."))
                } else {
                    panel.child("The quick brown fox")
                }
            }
            Example::Themes => {
                let (background, ink) = match active {
                    "Dark" => (0x171717, 0xf5f5f5),
                    "Sepia" => (0xf4ecd8, 0x5b4636),
                    _ => (0xffffff, 0x171717),
                };
                panel
                    .bg(rgb(background))
                    .text_color(rgb(ink))
                    .child("The quick brown fox jumps over the lazy dog.")
            }
            Example::Tabs => panel
                .role(Role::TabPanel)
                .aria_label(active.to_string())
                .child(
                    div()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .child(active.to_string()),
                )
                .child(match active {
                    "Drafts" => "2 drafts",
                    "Sent" => "48 conversations",
                    "Spam" => "No spam",
                    _ => "12 conversations, 3 unread",
                }),
            Example::Wallpaper => panel
                .role(Role::Image)
                .aria_label(format!("A desktop with the {active} wallpaper"))
                .bg(Example::paint(active))
                .h(px(150.)),
            Example::Filters => {
                let index = self
                    .example
                    .labels()
                    .iter()
                    .position(|key| *key == active)
                    .unwrap_or_default();
                panel.children(self.photos.get(index).map(|photo| {
                    div()
                        .id("filter-photo")
                        .role(Role::Image)
                        .aria_label("A sailboat on a lake below green hills")
                        .child(
                            img(photo.clone())
                                .w_full()
                                .h(px(146.))
                                .object_fit(gpui::ObjectFit::Contain),
                        )
                }))
            }
        }
    }
}

impl Render for Options {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let chosen = self.preview.value().unwrap_or_default();
        let previewed = self.preview.current();
        let shown = previewed.as_deref().unwrap_or(&chosen);
        let tabs = self.example == Example::Tabs;
        let sample_first = !matches!(self.example, Example::Tabs | Example::Fonts);
        let status = format!("Preview: {shown} · Chosen: {chosen}");
        let colors = styles::colors();
        let order = self.order.as_ref().unwrap_or(&self.keys);
        let bounds = self.bounds.clone();
        let move_surface = cx.weak_entity();
        let release_inside = cx.weak_entity();
        let release_outside = cx.weak_entity();
        let scrub = self.example.scrub();
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(prepare_announcements(window, cx))
            .when(sample_first, |root| root.child(self.sample(shown)))
            .child(
                div()
                    .on_children_prepainted(move |children, _, _| {
                        bounds.replace(children.to_vec());
                    })
                    .id("preview-options")
                    .track_focus(&self.group)
                    .flex()
                    .gap(if tabs { px(4.) } else { px(8.) })
                    .when(!tabs, |group| group.flex_wrap())
                    .when(self.example == Example::Wallpaper, |group| {
                        group.max_w(px(256.))
                    })
                    .when(
                        matches!(self.example, Example::Fonts | Example::Themes),
                        |group| group.flex_col(),
                    )
                    .role(match self.example {
                        Example::Tabs => Role::TabList,
                        Example::Fonts => Role::ListBox,
                        _ => Role::RadioGroup,
                    })
                    .aria_label(self.example.title())
                    .on_mouse_up(MouseButton::Left, move |event, _, cx| {
                        let _ = release_inside.update(cx, |view, cx| {
                            view.release(event, true);
                            cx.notify();
                        });
                    })
                    .on_mouse_up_out(MouseButton::Left, move |event, _, cx| {
                        let _ = release_outside.update(cx, |view, cx| {
                            view.release(event, false);
                            cx.notify();
                        });
                    })
                    .children(order.iter().map(|&key| {
                        let index = self
                            .example
                            .labels()
                            .iter()
                            .position(|item| *item == key)
                            .unwrap_or_default();
                        let focus = self.focus[index].clone().tab_stop(self.active == key);
                        let hover = cx.weak_entity();
                        let down = cx.weak_entity();
                        let click = cx.weak_entity();
                        let keyboard = cx.weak_entity();
                        let disabled = key == "Contrast";
                        let selected = chosen == key;
                        let previewing = previewed.as_deref() == Some(key);
                        let example = self.example;
                        let kind = ["Sans serif", "Serif", "Monospace", "Script"];
                        let label = if disabled { "Contrast Soon" } else { key };
                        div()
                            .id(key)
                            .debug_selector(move || key.into())
                            .role(match example {
                                Example::Tabs => Role::Tab,
                                Example::Fonts => Role::ListBoxOption,
                                _ => Role::RadioButton,
                            })
                            .aria_label(label)
                            .when(
                                matches!(example, Example::Tabs | Example::Fonts),
                                |option| option.aria_selected(selected),
                            )
                            .when(
                                !matches!(example, Example::Tabs | Example::Fonts),
                                |option| option.aria_toggled(Toggled::from(selected)),
                            )
                            .when(disabled, |option| {
                                option.a11y_synthetic_children(|tree| {
                                    tree.parent_node().set_disabled()
                                })
                            })
                            .when_some(
                                self.tab_offset.filter(|_| {
                                    self.drag.as_ref().is_some_and(|drag| drag.key == key)
                                }),
                                |option, offset| option.relative().left(offset),
                            )
                            .track_focus(&focus)
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .border_1()
                            .border_color(colors.line)
                            .when(selected, |option| {
                                option.bg(colors.surface_2).border_color(colors.ink)
                            })
                            .when(previewing, |option| option.border_color(colors.ink))
                            .focus_visible(move |style| style.border_color(colors.ink).border_2())
                            .when(example == Example::Wallpaper, |option| {
                                option
                                    .w(px(80.))
                                    .h(px(35.))
                                    .bg(Example::paint(key))
                                    .text_color(rgb(if matches!(key, "Night" | "Dusk") {
                                        0xffffff
                                    } else {
                                        0x111111
                                    }))
                            })
                            .child(
                                div()
                                    .flex()
                                    .gap_2()
                                    .items_center()
                                    .child(label)
                                    .when(example == Example::Fonts, |row| {
                                        row.child(div().text_color(colors.muted).child(kind[index]))
                                    })
                                    .when(selected && example == Example::Fonts, |row| {
                                        row.child("✓")
                                    }),
                            )
                            .on_hover(move |inside, _, cx| {
                                if !scrub && !tabs {
                                    let _ = hover.update(cx, |view, cx| {
                                        let details = Change::new(PreviewReason::ItemHover, None);
                                        let changed = if *inside {
                                            view.preview.show(Some(key), details)
                                        } else if view.preview.current().as_deref() == Some(key) {
                                            view.preview.clear(details)
                                        } else {
                                            false
                                        };
                                        if changed {
                                            cx.notify();
                                        }
                                    });
                                }
                            })
                            .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                                focus.focus(window, cx);
                                let _ = down.update(cx, |view, cx| {
                                    view.active = key;
                                    if view.example == Example::Tabs {
                                        view.press_tab(key, event.position);
                                    } else if scrub {
                                        let parts = view
                                            .keys
                                            .iter()
                                            .zip(view.bounds.borrow().iter())
                                            .map(|(&key, bounds)| PartBounds {
                                                key: key.into(),
                                                rect: (*bounds).into(),
                                            })
                                            .collect::<Vec<_>>();
                                        view.preview.pointer_down(event.into(), key, &parts);
                                    }
                                    cx.notify();
                                });
                            })
                            .on_click(move |event, _, cx| {
                                if disabled
                                    || ((scrub || tabs)
                                        && matches!(event, gpui::ClickEvent::Mouse(_)))
                                {
                                    return;
                                }
                                let _ = click.update(cx, |view, cx| {
                                    let input = match event {
                                        gpui::ClickEvent::Mouse(event) => {
                                            Some(Input::Pointer((&event.up).into()))
                                        }
                                        _ => None,
                                    };
                                    if view.preview.choose(Some(key), input) {
                                        cx.notify();
                                    }
                                });
                            })
                            .on_key_down(move |event, window, cx| {
                                let _ = keyboard.update(cx, |view, cx| {
                                    if view.key(key, event, window, cx) {
                                        window.prevent_default();
                                        cx.stop_propagation();
                                        cx.notify();
                                    }
                                });
                            })
                    })),
            )
            .when(scrub || tabs, |root| {
                root.child(
                    canvas(
                        |_, _, _| (),
                        move |_, (), window, _| {
                            let owner = move_surface.clone();
                            window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                                if phase.capture() {
                                    let _ = owner.update(cx, |view, cx| {
                                        if view.drag.is_some() || view.preview.dragging() {
                                            view.motion(event);
                                            cx.notify();
                                        }
                                    });
                                }
                            });
                        },
                    )
                    .absolute()
                    .size(px(0.)),
                )
            })
            .when(!sample_first, |root| root.child(self.sample(shown)))
            .child(
                div()
                    .id("preview-status")
                    .role(Role::Status)
                    .aria_label(status)
                    .absolute()
                    .size_0(),
            )
    }
}

fn filtered_photos() -> Vec<Arc<RenderImage>> {
    // Rasterize the pinned SVG scene once, then derive the five filter variants.
    let polygon = |x: f32, y: f32, points: &[(f32, f32)]| {
        points
            .iter()
            .copied()
            .zip(points.iter().copied().cycle().skip(1))
            .filter(|((ax, ay), (bx, by))| {
                (*ay > y) != (*by > y) && x < ax + (y - ay) * (bx - ax) / (by - ay)
            })
            .count()
            % 2
            == 1
    };
    let photo = image::RgbaImage::from_fn(480, 200, |x, y| {
        let x = x as f32 + 0.5;
        let y = y as f32 + 0.5;
        let ellipse = |cx: f32, cy: f32, rx: f32, ry: f32| {
            ((x - cx) / rx).powi(2) + ((y - cy) / ry).powi(2) < 1.
        };
        let color: u32 = if y >= 188. - 4. * (x / 120.).sin() {
            0xeecb7c
        } else if polygon(
            x,
            y,
            &[(226., 170.), (256., 170.), (250., 178.), (232., 178.)],
        ) {
            0xc8553d
        } else if polygon(x, y, &[(242., 168.), (242., 142.), (256., 166.)]) {
            0xffffff
        } else if polygon(x, y, &[(239., 168.), (239., 150.), (229., 166.)]) {
            0xf1f1f1
        } else if y >= 153. {
            0x3e9ac4
        } else if y >= 150. {
            0x6bbbdc
        } else if polygon(
            x,
            y,
            &[
                (0., 140.),
                (110., 114.),
                (210., 136.),
                (300., 116.),
                (480., 146.),
                (480., 200.),
                (0., 200.),
            ],
        ) {
            0x4c8f6c
        } else if polygon(
            x,
            y,
            &[
                (0., 122.),
                (90., 74.),
                (150., 114.),
                (220., 62.),
                (300., 112.),
                (360., 78.),
                (480., 130.),
                (480., 200.),
                (0., 200.),
            ],
        ) {
            0x86b89a
        } else if ellipse(300., 62., 20., 20.) {
            0xffd45e
        } else if ellipse(184., 56., 26., 9.) || ellipse(200., 48., 16., 9.) {
            0xffffff
        } else {
            0xa9daf2
        };
        image::Rgba([(color >> 16) as u8, (color >> 8) as u8, color as u8, 255])
    });
    (0..5)
        .map(|filter| {
            let mut photo = photo.clone();
            for pixel in photo.pixels_mut() {
                let rgb = pixel.0.map(f32::from);
                let warm = if filter == 2 {
                    let [r, g, b, _] = rgb;
                    [
                        (r + 0.393 * r + 0.769 * g + 0.189 * b) / 2.,
                        (g + 0.349 * r + 0.686 * g + 0.168 * b) / 2.,
                        (b + 0.272 * r + 0.534 * g + 0.131 * b) / 2.,
                    ]
                } else {
                    [rgb[0], rgb[1], rgb[2]]
                };
                let light = warm[0] * 0.213 + warm[1] * 0.715 + warm[2] * 0.072;
                for (channel, original) in pixel.0[..3].iter_mut().zip(warm) {
                    *channel = match filter {
                        1 => (light - 127.5) * 1.1 + 127.5,
                        2 => light + (original - light) * 1.4,
                        3 => {
                            ((light + (original - light) * 1.8).clamp(0., 255.) - 127.5) * 1.1
                                + 127.5
                        }
                        4 => (((light + (original - light) * 0.7) - 127.5) * 0.8 + 127.5) * 1.1,
                        _ => original,
                    }
                    .clamp(0., 255.) as u8;
                }
                pixel.0.swap(0, 2);
            }
            Arc::new(RenderImage::new([image::Frame::new(photo)]))
        })
        .collect()
}

pub(super) fn preview(window: &mut Window, cx: &mut App, example: Example) -> impl IntoElement {
    window.use_keyed_state(example.title(), cx, |window, cx| {
        let group = cx.focus_handle();
        let blur = cx.on_focus_out(&group, window, |view: &mut Options, _, _, cx| {
            view.cancel();
            cx.notify();
        });
        let activation = cx.observe_window_activation(window, |view: &mut Options, window, cx| {
            if !window.is_window_active() {
                view.cancel();
                cx.notify();
            }
        });
        let initial = if example == Example::Wallpaper {
            "Dunes"
        } else {
            example.labels()[0]
        };
        let chosen = Rc::new(RefCell::new(Some(initial.to_string())));
        let read = chosen.clone();
        let announcement = Rc::new(RefCell::new(None));
        let announce_into = announcement.clone();
        Options {
            group,
            _blur: blur,
            _activation: activation,
            announcement,
            keys: example.labels().to_vec(),
            active: initial,
            order: None,
            drag: None,
            tab_offset: None,
            focus: example.labels().iter().map(|_| cx.focus_handle()).collect(),
            bounds: Rc::new(RefCell::new(Vec::new())),
            preview: create_preview(PreviewOptions {
                value: Some(Box::new(move || read.borrow().clone())),
                choose: Some(Box::new(move |key, _| {
                    let mut chosen = chosen.borrow_mut();
                    if chosen.as_deref() == Some(key) {
                        return false;
                    }
                    *chosen = Some(key.to_string());
                    if example == Example::FontScrub {
                        log(format!("Chose {key}"));
                    }
                    true
                })),
                label: Some(Box::new(move |key| match example {
                    Example::Themes => format!("the {key} theme"),
                    Example::Filters => format!("the {key} filter"),
                    _ => key.to_string(),
                })),
                message: match example {
                    Example::Themes => Some(Box::new(|label| {
                        format!("Trying {label}. Enter keeps it, Escape puts it back.")
                    })),
                    Example::Wallpaper => Some(Box::new(|label| {
                        format!("Trying {label} on the desktop. Enter keeps it.")
                    })),
                    _ => None,
                },
                announce: Some(Box::new(move |text, _| {
                    announce_into.replace(Some(text));
                })),
                disabled: Some(Box::new(|key| key == "Contrast")),
                ..Default::default()
            }),
            photos: if example == Example::Filters {
                filtered_photos()
            } else {
                Vec::new()
            },
            example,
        }
    })
}

#[cfg(test)]
mod tests {
    use crate::tests::{click, focused, mount, nodes, press};
    use gpui::{MouseButton, TestAppContext};

    #[gpui::test]
    fn option_hover_stays_separate_from_the_committed_choice(cx: &mut TestAppContext) {
        let view = crate::tests::mount("behaviors/preview-fonts", cx);
        let at = view.debug_bounds("Classic").unwrap().center();
        view.simulate_mouse_move(at, None, Default::default());
        view.run_until_parked();
        assert!(
            crate::tests::nodes("Status", view)
                .iter()
                .any(|node| node["label"] == "Preview: Classic · Chosen: Modern")
        );
        crate::tests::click("Classic", view);
        assert!(
            crate::tests::nodes("Status", view)
                .iter()
                .any(|node| node["label"] == "Preview: Classic · Chosen: Classic")
        );
    }

    #[gpui::test]
    fn font_scrub_uses_measured_options_and_commits_on_release(cx: &mut TestAppContext) {
        let view = crate::tests::mount("behaviors/preview", cx);
        let start = view.debug_bounds("Sans").unwrap().center();
        let target = view.debug_bounds("Mono").unwrap().center();
        view.simulate_mouse_down(start, MouseButton::Left, Default::default());
        view.simulate_mouse_move(target, Some(MouseButton::Left), Default::default());
        view.run_until_parked();
        assert!(
            crate::tests::nodes("Status", view)
                .iter()
                .any(|node| node["label"] == "Preview: Mono · Chosen: Sans")
        );
        view.simulate_mouse_up(target, MouseButton::Left, Default::default());
        view.run_until_parked();
        assert!(
            crate::tests::nodes("Status", view)
                .iter()
                .any(|node| node["label"] == "Preview: Mono · Chosen: Mono")
        );
    }
    #[gpui::test]
    fn theme_preview_keeps_the_radio_choice_until_confirmation(cx: &mut TestAppContext) {
        let view = mount("behaviors/preview-themes", cx);
        click("Sepia", view);
        press("up", view);
        assert_eq!(focused(view)["label"], "Dark");
        assert!(
            nodes("Status", view)
                .iter()
                .any(|node| node["label"] == "Preview: Dark · Chosen: Sepia")
        );
        press("escape", view);
        assert!(
            nodes("Status", view)
                .iter()
                .any(|node| node["label"] == "Preview: Sepia · Chosen: Sepia")
        );
        press("enter", view);
        assert!(
            nodes("Status", view)
                .iter()
                .any(|node| node["label"] == "Preview: Dark · Chosen: Dark")
        );
    }

    #[gpui::test]
    fn mailbox_tabs_cancel_a_drag_and_reorder_the_focused_tab(cx: &mut TestAppContext) {
        let view = mount("behaviors/preview-tabs", cx);
        let start = view.debug_bounds("Inbox").unwrap().center();
        let target = view.debug_bounds("Sent").unwrap().center();
        view.simulate_mouse_down(start, MouseButton::Left, Default::default());
        view.simulate_mouse_move(target, Some(MouseButton::Left), Default::default());
        view.run_until_parked();
        press("escape", view);
        view.simulate_mouse_up(target, MouseButton::Left, Default::default());
        view.run_until_parked();
        assert!(
            view.debug_bounds("Inbox").unwrap().center().x
                < view.debug_bounds("Sent").unwrap().center().x
        );
        click("Spam", view);
        press("alt-home", view);
        assert!(
            view.debug_bounds("Spam").unwrap().center().x
                < view.debug_bounds("Inbox").unwrap().center().x
        );
        assert_eq!(focused(view)["label"], "Spam");
        press("alt-right right", view);
        assert_eq!(focused(view)["label"], "Drafts");
        assert!(
            nodes("Status", view)
                .iter()
                .any(|node| node["label"] == "Preview: Drafts · Chosen: Drafts")
        );
    }
}
