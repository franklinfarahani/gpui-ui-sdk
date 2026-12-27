use crate::shared::{log, styles};
use gpui::{
    App, Bounds, Context, FocusHandle, MouseButton, Pixels, Render, RenderImage, Role,
    Subscription, Window, div, img, linear_color_stop, linear_gradient, prelude::*, px, rgb,
};
use gpui_ui_sdk::direct_manipulation::{
    Change, Input, PartBounds, Preview, PreviewOptions, PreviewReason, create_preview,
};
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
            Self::Fonts | Self::FontScrub => "Font choices",
            Self::Themes => "Theme preview",
            Self::Tabs => "Mail",
            Self::Wallpaper => "Wallpaper chooser",
            Self::Filters => "Photo filters",
        }
    }

    fn scrub(self) -> bool {
        matches!(self, Self::FontScrub | Self::Filters | Self::Tabs)
    }
}

struct Options {
    example: Example,
    keys: Vec<&'static str>,
    order: Option<Vec<&'static str>>,
    drag: Option<&'static str>,
    free_offset: Option<Pixels>,
    active: &'static str,
    focus: Vec<FocusHandle>,
    group: FocusHandle,
    _blur: Subscription,
    bounds: Rc<RefCell<Vec<Bounds<Pixels>>>>,
    preview: Preview,
    photos: Vec<Arc<RenderImage>>,
}

impl Options {
    fn reorder(&mut self, grabbed: &'static str, from: usize, to: usize) {
        let order = self.order.get_or_insert_with(|| self.keys.clone());
        if from != to {
            order.remove(from);
            order.insert(to, grabbed);
        }
    }

    fn motion(&mut self, event: &gpui::MouseMoveEvent) {
        if let Some(grabbed) = self.drag {
            if !event.dragging() {
                self.drag = None;
                self.order = None;
                self.free_offset = None;
                return;
            }
            let order = self.order.as_ref().unwrap_or(&self.keys);
            let bounds = self.bounds.borrow();
            let from = order
                .iter()
                .position(|key| *key == grabbed)
                .unwrap_or_default();
            let to = bounds
                .iter()
                .position(|bounds| event.position.x <= bounds.center().x)
                .unwrap_or_else(|| order.len().saturating_sub(1));
            self.free_offset = if event.modifiers.control || event.modifiers.platform {
                bounds
                    .get(from)
                    .map(|bounds| event.position.x - bounds.center().x)
            } else {
                None
            };
            drop(bounds);
            if self.free_offset.is_none() {
                self.reorder(grabbed, from, to);
            }
        } else if self.preview.dragging() {
            if event.dragging() {
                self.preview.pointer_move(event.into());
            } else {
                self.preview.cancel();
            }
        }
    }

    fn release(&mut self, event: &gpui::MouseUpEvent, inside: bool) {
        if let Some(grabbed) = self.drag.take() {
            if inside && self.free_offset.take().is_some() {
                let order = self.order.as_ref().unwrap_or(&self.keys);
                let from = order
                    .iter()
                    .position(|&key| key == grabbed)
                    .unwrap_or_default();
                let to = self
                    .bounds
                    .borrow()
                    .iter()
                    .position(|bounds| event.position.x <= bounds.center().x)
                    .unwrap_or_else(|| order.len().saturating_sub(1));
                self.reorder(grabbed, from, to);
            }
            if let Some(order) = self.order.take()
                && inside
            {
                self.keys = order;
            }
            self.free_offset = None;
            if inside {
                self.preview.choose(Some(grabbed), None);
            }
        } else if inside {
            self.preview.pointer_up(event.into());
        } else {
            self.preview.cancel();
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
        let vertical_step = if self.example == Example::Wallpaper {
            3
        } else {
            1
        };
        let offset = match event.keystroke.key.as_str() {
            "left" => -1,
            "right" => 1,
            "up" => -vertical_step,
            "down" => vertical_step,
            "escape" if self.drag.take().is_some() => {
                self.order = None;
                self.free_offset = None;
                return true;
            }
            _ => return self.preview.key_down(&event.keystroke, key),
        };
        let length = self.keys.len();
        let mut next = (index as isize + offset).rem_euclid(length as isize) as usize;
        if self.example == Example::Tabs && event.keystroke.modifiers.alt {
            next = (index as isize + offset).clamp(0, length as isize - 1) as usize;
            self.keys.remove(index);
            self.keys.insert(next, key);
            return true;
        }
        if self.keys[next] == "Contrast" {
            next = (next as isize + offset).rem_euclid(length as isize) as usize;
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
        self.preview.show(
            Some(next_key),
            Change::new(
                PreviewReason::ListNavigation,
                Some(Input::Key(&event.keystroke)),
            ),
        );
        true
    }

    fn sample(&self, active: &str) -> gpui::Div {
        let colors = styles::colors();
        let panel = div()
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
                panel
                    .font_family(family)
                    .child("A note for a rainy day")
                    .child(
                        div()
                            .mt_2()
                            .child("Leave a little room for the unexpected."),
                    )
            }
            Example::Themes => {
                let (background, ink) = match active {
                    "Dark" => (0x18222e, 0xe5eaf0),
                    "Sepia" => (0xf4e6ce, 0x503b29),
                    _ => (0xf7f8fa, 0x1c2633),
                };
                panel
                    .bg(rgb(background))
                    .text_color(rgb(ink))
                    .child("A place for your notes")
                    .child(div().mt_2().child("A little more room to think."))
            }
            Example::Tabs => panel.child(match active {
                "Drafts" => "2 drafts",
                "Sent" => "48 conversations",
                "Spam" => "No spam",
                _ => "12 conversations, 3 unread",
            }),
            Example::Wallpaper => {
                let (top, bottom) = match active {
                    "Dunes" => (0xcd845b, 0x583428),
                    "Lagoon" => (0x8de4e7, 0x135871),
                    "Meadow" => (0xc9dc90, 0x417144),
                    "Dusk" => (0xe48a9b, 0x433764),
                    "Night" => (0x2d4278, 0x10152e),
                    _ => (0xfac6a2, 0x893f68),
                };
                panel
                    .bg(linear_gradient(
                        135.,
                        linear_color_stop(rgb(top), 0.),
                        linear_color_stop(rgb(bottom), 1.),
                    ))
                    .h(px(150.))
                    .text_color(rgb(0xffffff))
                    .child("Desktop")
            }
            Example::Filters => {
                let index = self
                    .example
                    .labels()
                    .iter()
                    .position(|key| *key == active)
                    .unwrap_or_default();
                panel.children(self.photos.get(index).map(|photo| {
                    img(photo.clone())
                        .w_full()
                        .h(px(146.))
                        .object_fit(gpui::ObjectFit::Contain)
                }))
            }
        }
    }
}

impl Render for Options {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let current = self
            .preview
            .current()
            .or(self.preview.value())
            .unwrap_or_default();
        let status = format!(
            "Preview: {current} · Chosen: {}",
            self.preview.value().unwrap_or_default()
        );
        let colors = styles::colors();
        let order = self.order.as_ref().unwrap_or(&self.keys);
        let bounds = self.bounds.clone();
        let surface = cx.weak_entity();
        let move_surface = cx.weak_entity();
        let release_inside = cx.weak_entity();
        let release_outside = cx.weak_entity();
        let scrub = self.example.scrub();
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(self.example.title())
            .child(
                div()
                    .on_children_prepainted(move |children, _, _| {
                        bounds.replace(children.to_vec());
                    })
                    .id("preview-options")
                    .track_focus(&self.group)
                    .flex()
                    .gap_2()
                    .flex_wrap()
                    .role(Role::Group)
                    .aria_label(self.example.title())
                    .on_hover(move |inside, _, cx| {
                        if !inside {
                            let _ = surface.update(cx, |view, cx| {
                                if !view.preview.dragging()
                                    && view
                                        .preview
                                        .clear(Change::new(PreviewReason::FocusOut, None))
                                {
                                    cx.notify();
                                }
                            });
                        }
                    })
                    .on_mouse_move(move |event, _, cx| {
                        let _ = move_surface.update(cx, |view, cx| {
                            if view.drag.is_some() || view.preview.dragging() {
                                view.motion(event);
                                cx.notify();
                            }
                        });
                    })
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
                        div()
                            .id(key)
                            .debug_selector(move || key.into())
                            .role(Role::Button)
                            .aria_label(key)
                            .when_some(
                                self.free_offset.filter(|_| self.drag == Some(key)),
                                |option, offset| option.relative().left(offset),
                            )
                            .when(!disabled, |option| option.track_focus(&focus))
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .border_1()
                            .border_color(colors.line)
                            .when(current == key, |option| option.bg(colors.surface_2))
                            .child(key)
                            .on_hover(move |inside, _, cx| {
                                if *inside && !scrub && !disabled {
                                    let _ = hover.update(cx, |view, cx| {
                                        if view.preview.show(
                                            Some(key),
                                            Change::new(PreviewReason::ItemHover, None),
                                        ) {
                                            cx.notify();
                                        }
                                    });
                                }
                            })
                            .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                                if disabled {
                                    return;
                                }
                                focus.focus(window, cx);
                                let _ = down.update(cx, |view, cx| {
                                    view.active = key;
                                    if view.example == Example::Tabs {
                                        view.drag = Some(key);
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
                                    || (scrub && matches!(event, gpui::ClickEvent::Mouse(_)))
                                {
                                    return;
                                }
                                let _ = click.update(cx, |view, cx| {
                                    if view.preview.choose(Some(key), None) {
                                        log(format!("Chose {key}"));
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
            .child(self.sample(current))
            .child(
                div()
                    .id("preview-status")
                    .role(Role::Status)
                    .aria_label(status.clone())
                    .child(status),
            )
    }
}

fn filtered_photos() -> Vec<Arc<RenderImage>> {
    let photo = image::load_from_memory(include_bytes!("../image_cropper/photo.png"))
        .expect("bundled photo")
        .thumbnail(480, 280)
        .into_rgba8();
    (0..5)
        .map(|filter| {
            let mut photo = photo.clone();
            for pixel in photo.pixels_mut() {
                let rgb = pixel.0.map(f32::from);
                let light = rgb[0] * 0.2126 + rgb[1] * 0.7152 + rgb[2] * 0.0722;
                for (channel, &original) in pixel.0[..3].iter_mut().zip(rgb[..3].iter()) {
                    *channel = match filter {
                        1 => (light - 128.) * 1.1 + 128.,
                        3 => (light + (original - light) * 1.8 - 128.) * 1.1 + 128.,
                        4 => ((light + (original - light) * 0.7 - 128.) * 0.8 + 128.) * 1.1,
                        _ => original,
                    }
                    .clamp(0., 255.) as u8;
                }
                if filter == 2 {
                    pixel.0[0] = pixel.0[0].saturating_add(24);
                    pixel.0[1] = pixel.0[1].saturating_add(9);
                    pixel.0[2] = pixel.0[2].saturating_sub(18);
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
            if view
                .preview
                .clear(Change::new(PreviewReason::FocusOut, None))
            {
                cx.notify();
            }
        });
        Options {
            group,
            _blur: blur,
            keys: example.labels().to_vec(),
            active: example.labels()[0],
            order: None,
            drag: None,
            free_offset: None,
            focus: example.labels().iter().map(|_| cx.focus_handle()).collect(),
            bounds: Rc::new(RefCell::new(Vec::new())),
            preview: create_preview(PreviewOptions {
                value: Some(example.labels()[0].into()),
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
}
