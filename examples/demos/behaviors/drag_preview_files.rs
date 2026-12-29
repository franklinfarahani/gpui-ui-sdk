// Adapted from UI SDK's drag-preview-files example (Apache-2.0).
use super::spatial_examples;
use crate::shared::styles;
use gpui::{
    App, Bounds, Context, FocusHandle, KeyDownEvent, Pixels, Render, Role, SharedString,
    Subscription, Window, canvas, div, point, prelude::*, px, size,
};
use gpui_ui_sdk::{
    drag_and_drop::{
        BindDragOptions, DRAG_THRESHOLD, DragBinding, DragEnd, DragPreview, bind_drag_preview,
    },
    focus::{RovingFocus, RovingFocusItem, create_roving_focus},
    kernel::{Parts, commit},
    platform::{AnnounceOptions, announce},
};
use std::{cell::Cell, rc::Rc};

const FOLDERS: [&str; 4] = ["Downloads", "Work", "Travel", "Music"];
const FOLDER: &str = "M2 6Q2 4 4 4H9L12 7H20Q22 7 22 9V18Q22 20 20 20H4Q2 20 2 18Z";
const TEXT: &str = "M5 2H14L19 7V22H5ZM14 2V7H19M9 12H15M9 16H15";
const FILES: [(&str, &str, &str); 7] = [
    (
        "Budget.csv",
        "24 KB",
        "M5 2H14L19 7V22H5ZM14 2V7H19M9 11H15V18H9ZM12 11V18M9 14H15",
    ),
    (
        "Beach.jpg",
        "1.8 MB",
        "M3 3H21V21H3ZM8 7a2 2 0 1 0 0 4a2 2 0 1 0 0-4M21 15L16 10L5 21",
    ),
    ("Agenda.txt", "3 KB", TEXT),
    (
        "Demo.mp3",
        "4.2 MB",
        "M9 18V5L21 2V15M9 18a3 3 0 1 1-6 0a3 3 0 1 1 6 0M21 15a3 3 0 1 1-6 0a3 3 0 1 1 6 0",
    ),
    ("Tickets.pdf", "310 KB", TEXT),
    ("Roadmap.txt", "8 KB", TEXT),
    ("Packing list.txt", "1 KB", TEXT),
];

fn say(message: impl Into<SharedString>, window: &Window, cx: &mut App) {
    announce(
        message.into(),
        AnnounceOptions {
            window: Some(window.window_handle()),
            ..Default::default()
        },
        cx,
    );
}

type Measurement = Rc<Cell<Bounds<Pixels>>>;

fn measure(cell: &Measurement) -> impl IntoElement {
    let cell = cell.clone();
    canvas(move |bounds, _, _| cell.set(bounds), |_, (), _, _| {})
        .absolute()
        .top_0()
        .left_0()
        .size_full()
}

struct Filing {
    contents: [Vec<usize>; 4],
    open: usize,
    folders: [FocusHandle; 4],
    targets: [Measurement; 4],
    labels: [Measurement; 7],
    roving: RovingFocus<usize>,
    bindings: Vec<(Subscription, Subscription)>,
    held: Option<usize>,
    over: Option<usize>,
    binding: DragBinding,
    _activation: Subscription,
    pressed: Option<usize>,
    preview: Option<DragPreview>,
}

impl Filing {
    fn open_folder(&mut self, folder: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.pressed.take().is_some() {
            self.binding.stop();
            self.preview = None;
        }
        self.open = folder;
        self.held = None;
        self.over = None;
        self.bindings.clear();
        self.roving = create_roving_focus(spatial_examples::options("file"));
        let parts = Parts::default();
        for &id in &self.contents[folder] {
            let part = parts.ensure("file", &FILES[id].0.into(), cx);
            commit(&part, Rc::new(id));
            let blur = cx.on_blur(part.focus(), window, move |this, _, cx| {
                if this.held == Some(id) {
                    this.held = None;
                    this.over = None;
                    cx.notify();
                }
            });
            self.bindings
                .push((self.roving.bind(part, window, cx), blur));
        }
        cx.notify();
    }

    fn move_to(&mut self, id: usize, target: usize, window: &mut Window, cx: &mut Context<Self>) {
        if target == self.open {
            return;
        }
        let Some(index) = self.contents[self.open].iter().position(|&key| key == id) else {
            return;
        };
        // A keyboard drop can remove the source before the pointer crosses the threshold.
        if self.pressed == Some(id) {
            self.binding.stop();
            self.pressed = None;
        }
        self.contents[self.open].remove(index);
        self.contents[target].push(id);
        drop(self.bindings.remove(index));
        say(
            format!("{} moved to {}.", FILES[id].0, FOLDERS[target]),
            window,
            cx,
        );
        let rest = &self.contents[self.open];
        if let Some(&next) = rest.get(index).or_else(|| rest.last()) {
            self.roving.focus(Some(FILES[next].0.into()), window, cx);
        } else {
            self.folders[self.open].focus(window, cx);
        }
    }

    fn keydown(
        &mut self,
        id: usize,
        handle: &FocusHandle,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.preview.is_some() || window.default_prevented() {
            return;
        }
        let key = event.keystroke.key.as_str();
        let press = matches!(key, "enter" | "space");
        let targets: Vec<_> = (0..FOLDERS.len()).filter(|&i| i != self.open).collect();
        if self.held != Some(id) {
            if !press {
                if self
                    .roving
                    .keydown(event, handle, false, window, cx)
                    .is_some()
                {
                    cx.stop_propagation();
                    cx.notify();
                }
                return;
            }
            self.held = Some(id);
            self.over = Some(targets[0]);
            say(
                format!(
                    "{} picked up. {}. Use the arrow keys to choose a folder, then press Enter.",
                    FILES[id].0, FOLDERS[targets[0]]
                ),
                window,
                cx,
            );
        } else if press {
            self.held = None;
            if let Some(target) = self.over.take() {
                self.move_to(id, target, window, cx);
            }
        } else if key == "escape" {
            self.held = None;
            self.over = None;
            say(format!("{} put back.", FILES[id].0), window, cx);
        } else {
            let step = match key {
                "down" | "right" => 1,
                "up" | "left" => targets.len() - 1,
                _ => return,
            };
            let index = targets
                .iter()
                .position(|&i| Some(i) == self.over)
                .unwrap_or_default();
            let target = targets[(index + step) % targets.len()];
            self.over = Some(target);
            say(FOLDERS[target], window, cx);
        }
        window.prevent_default();
        cx.stop_propagation();
        cx.notify();
    }

    fn file(&self, item: RovingFocusItem<usize>, cx: &Context<Self>) -> impl IntoElement {
        let id = *item.props;
        let (name, bytes, icon) = FILES[id];
        let handle = item.el.focus().clone();
        let tab = self.roving.tab_index(&item) == 0;
        let colors = styles::colors();
        let dragging = self.preview.is_some() && self.pressed == Some(id);
        let focus = handle.clone();
        div()
            .id(("file", id))
            .debug_selector(move || format!("preview-source-{id}"))
            .role(Role::ListBoxOption)
            .aria_label(name)
            .aria_selected(self.held == Some(id))
            .track_focus(&handle.clone().tab_stop(tab))
            .tab_stop(tab)
            .focus_visible(styles::search_focus)
            .flex()
            .items_center()
            .justify_between()
            .h(px(36.))
            .px_2()
            .rounded_md()
            .cursor_grab()
            .hover(move |s| s.bg(colors.tint))
            .when(self.held == Some(id), |s| s.bg(colors.surface_2))
            .when(dragging, |s| s.opacity(0.4).cursor_move())
            .child(
                div()
                    .relative()
                    .debug_selector(move || format!("file-label-{id}"))
                    .flex()
                    .gap_2()
                    .items_center()
                    .child(measure(&self.labels[id]))
                    .child(styles::Icon(icon, 16.))
                    .child(name),
            )
            .child(styles::hint().child(bytes))
            .on_key_down(cx.listener(move |this, event, window, cx| {
                this.keydown(id, &handle, event, window, cx)
            }))
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(move |this, event, window, cx| {
                    if !window.default_prevented() && this.binding.press(event) {
                        this.pressed = Some(id);
                        focus.focus(window, cx);
                        cx.notify();
                    }
                }),
            )
    }
}

impl Render for Filing {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let narrow = window.viewport_size().width < px(440.);
        let folders = div()
            .id("folders")
            .role(Role::Navigation)
            .aria_label("Folders")
            .gap(px(2.))
            .p_2()
            .border_color(colors.line)
            .when(narrow, |s| s.grid().grid_cols(2).w_full().border_b_1())
            .when(!narrow, |s| {
                s.flex().flex_col().w(px(168.)).flex_none().border_r_1()
            })
            .children(FOLDERS.iter().enumerate().map(|(i, &name)| {
                let count = self.contents[i].len().to_string();
                div()
                    .id(("folder", i))
                    .debug_selector(move || format!("preview-target-{i}"))
                    .role(Role::Button)
                    .aria_label(name)
                    .aria_value(count.clone())
                    .track_focus(&self.folders[i])
                    .tab_stop(true)
                    .focus_visible(styles::search_focus)
                    .relative()
                    .flex()
                    .gap_2()
                    .h(px(36.))
                    .items_center()
                    .px_2()
                    .rounded_md()
                    .hover(move |s| s.bg(colors.tint))
                    .when(self.open == i, |s| {
                        s.bg(colors.surface_2)
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .a11y_synthetic_children(|tree| {
                                tree.parent_node()
                                    .set_aria_current(gpui::accesskit::AriaCurrent::True)
                            })
                    })
                    .when(self.over == Some(i), |s| {
                        s.bg(colors.ink).text_color(colors.paper)
                    })
                    .child(measure(&self.targets[i]))
                    .child(styles::Icon(FOLDER, 16.))
                    .child(div().flex_1().child(name))
                    .child(div().text_xs().child(count))
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.open_folder(i, window, cx)),
                    )
            }));
        let name = FOLDERS[self.open];
        let pane = styles::stack()
            .id("filing-pane")
            .role(Role::Region)
            .aria_label(name)
            .p_3()
            .min_w_0()
            .flex_1()
            .gap_2()
            .child(
                div()
                    .px_2()
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .child(name),
            )
            .child(
                div()
                    .id("files")
                    .role(Role::ListBox)
                    .aria_label(format!("Files in {name}"))
                    .children(
                        self.roving
                            .items()
                            .into_iter()
                            .map(|item| self.file(item, cx)),
                    ),
            )
            .when(self.contents[self.open].is_empty(), |s| {
                s.child(
                    styles::hint()
                        .m_auto()
                        .child("Drag a file onto this folder to fill it."),
                )
            });
        let mut root = div()
            .debug_selector(|| "drag-movement".to_owned())
            .flex()
            .w_full()
            .min_h(px(320.))
            .rounded_lg()
            .border_1()
            .border_color(colors.line)
            .when(narrow, |s| s.flex_col())
            .child(folders)
            .child(pane)
            .child(self.binding.listener());
        if let (Some(preview), Some(id)) = (self.preview, self.pressed) {
            root = root.child(
                preview.layer(move |bounds, window, cx| paint_label(id, bounds, window, cx)),
            );
        }
        self.binding.keyboard(root)
    }
}

fn paint_label(id: usize, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
    let (name, _, icon) = FILES[id];
    let c = styles::colors();
    let bg = Bounds::new(
        bounds.origin - point(px(10.), px(6.)),
        bounds.size + size(px(20.), px(12.)),
    );
    window.paint_quad(gpui::fill(bg.dilate(px(1.)), c.line).corner_radii(px(7.)));
    window.paint_quad(gpui::fill(bg, c.surface_1).corner_radii(px(6.)));
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="{icon}"/></svg>"#
    );
    let _ = window.paint_svg(
        Bounds::new(
            bounds.origin + point(px(0.), px(2.)),
            size(px(16.), px(16.)),
        ),
        SharedString::default(),
        Some(svg.as_bytes()),
        gpui::TransformationMatrix::unit(),
        c.ink.into(),
        cx,
    );
    let run = gpui::TextRun {
        len: name.len(),
        font: gpui::font(crate::shared::SANS_FONT),
        color: c.ink.into(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let line = window
        .text_system()
        .shape_line(name.into(), px(14.), &[run], None);
    let _ = line.paint(
        bounds.origin + point(px(24.), px(0.)),
        bounds.size.height,
        gpui::TextAlign::Left,
        None,
        window,
        cx,
    );
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| {
        let (binding, activation) = DragBinding::for_view(
            BindDragOptions {
                threshold: DRAG_THRESHOLD,
                cancel_on_escape: true,
                ..Default::default()
            },
            window,
            cx,
            |this: &mut Filing, _, _, _| this.pressed.is_some(),
            |this, sample, _, cx| {
                let Some(id) = this.pressed else { return };
                let point = gpui::point(sample.x, sample.y);
                let preview = this.preview.get_or_insert_with(|| {
                    this.held = None;
                    let bounds = this.labels[id].get();
                    bind_drag_preview(bounds, bounds.origin - gpui::point(px(12.), px(8.)))
                });
                preview.r#move(point);
                this.over = this
                    .targets
                    .iter()
                    .enumerate()
                    .find(|(i, b)| *i != this.open && b.get().contains(&point))
                    .map(|(i, _)| i);
                cx.notify();
            },
            |this, end, window, cx| {
                let pressed = this.pressed.take();
                if this.preview.take().is_some() {
                    let target = this.over.take();
                    if let (Some(id), Some(target), DragEnd::Released(..)) = (pressed, target, end) {
                        this.move_to(id, target, window, cx);
                    }
                    cx.notify();
                }
            },
        );
        let mut filing = Filing {
            contents: [vec![0, 1, 2, 3, 4], vec![5], vec![6], vec![]],
            open: 0,
            folders: std::array::from_fn(|_| cx.focus_handle().tab_stop(true)),
            targets: Default::default(),
            labels: Default::default(),
            roving: create_roving_focus(spatial_examples::options("file")),
            bindings: vec![],
            held: None,
            over: None,
            binding,
            _activation: activation,
            pressed: None,
            preview: None,
        };
        filing.open_folder(0, window, cx);
        filing
    })
}
