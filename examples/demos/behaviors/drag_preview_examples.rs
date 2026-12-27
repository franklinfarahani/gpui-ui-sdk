use super::{drag_preview as tags, drag_preview_cart as bakery};
use crate::shared::styles;
use gpui::{
    App, Bounds, Context, Entity, FocusHandle, Pixels, Point, Render, Subscription, Window, canvas,
    div, prelude::*, px,
};
use gpui_ui_sdk::drag_and_drop::{
    BindDragOptions, DRAG_THRESHOLD, DragBinding, DragEnd, DragPreview, bind_drag_preview,
};
use gpui_ui_sdk::platform::{AnnounceOptions, announce};
use std::{cell::RefCell, rc::Rc};

const PHOTO_COLUMNS: u16 = 4;

const PHOTO_COLORS: [(u32, u32); 12] = [
    (0xd9dde0, 0x7c8a72),
    (0xf7c9b6, 0x56708c),
    (0xbfe9e4, 0xd8c39a),
    (0xf9d7a0, 0xb5533c),
    (0xbfe3f2, 0x2f5d50),
    (0xf3cfdc, 0x8566b0),
    (0xc9b6e4, 0x47406b),
    (0xd7ecf7, 0x7fb2c9),
    (0xeadccb, 0x6b5a4a),
    (0xfbe3b8, 0xd08c4f),
    (0xcfe3d4, 0x3d6b4f),
    (0xf6b8a0, 0x7a4a6b),
];

// The camera roll uses the same sky, sun and two hills for tiles, covers
// and the floating copy. Only the source tiles register input and focus.
fn paint_photo(id: usize, bounds: Bounds<Pixels>, window: &mut Window) {
    use gpui::{PathBuilder, fill, point, rgb, size};
    let (sky, land) = PHOTO_COLORS[id];
    let sky = rgb(sky);
    let land = rgb(land);
    let width = bounds.size.width;
    let height = bounds.size.height;
    let at = |x: f32, y: f32| point(bounds.left() + width * x, bounds.top() + height * y);
    window.paint_quad(fill(bounds, sky).corner_radii(px(6.)));
    let sun = Bounds::new(at(0.22, 0.2), size(width * 0.16, height * 0.16));
    window.paint_quad(fill(sun, rgb(0xffffff).opacity(0.86)).corner_radii(width * 0.08));
    for (left, right, crest, paint) in [
        (0.94, 0.61, 0.48, sky.blend(land.opacity(0.6))),
        (0.59, 0.88, 0.42, land),
    ] {
        let mut hill = PathBuilder::fill();
        hill.move_to(at(0., left));
        hill.curve_to(at(1., right), at(0.5, crest));
        hill.line_to(at(1., 0.94));
        hill.curve_to(at(0.94, 1.), at(1., 1.));
        hill.line_to(at(0.06, 1.));
        hill.curve_to(at(0., 0.94), at(0., 1.));
        hill.close();
        if let Ok(path) = hill.build() {
            window.paint_path(path, paint);
        }
    }
}

pub(super) fn preview_label(
    text: String,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let colors = styles::colors();
    let run = gpui::TextRun {
        len: text.len(),
        // Deferred layers paint outside the Stage font scope.
        font: gpui::font(crate::shared::SANS_FONT),
        color: colors.ink.into(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let line = window
        .text_system()
        .shape_line(text.into(), px(14.), &[run], None);
    window.paint_quad(gpui::fill(bounds, colors.surface_2).corner_radii(px(6.)));
    let _ = line.paint(
        bounds.origin + gpui::point(px(5.), px(0.)),
        bounds.size.height,
        gpui::TextAlign::Left,
        None,
        window,
        cx,
    );
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Example {
    Tags,
    Files,
    Cart,
    Album,
}

impl Example {
    fn labels(self) -> (&'static [&'static str], &'static [&'static str]) {
        match self {
            Self::Tags => (&tags::TAGS, &["Note"]),
            Self::Files => (
                &[
                    "Budget.csv",
                    "Beach.jpg",
                    "Agenda.txt",
                    "Demo.mp3",
                    "Tickets.pdf",
                    "Roadmap.txt",
                    "Packing list.txt",
                ],
                &["Downloads", "Work", "Travel", "Music"],
            ),
            Self::Cart => (&bakery::NAMES, &["Cart"]),
            Self::Album => (
                &[
                    "Morning fog",
                    "Harbor lights",
                    "Tide pools",
                    "Canyon trail",
                    "Lake cabin",
                    "Wildflowers",
                    "Night market",
                    "Snowy ridge",
                    "Old bridge",
                    "Desert dunes",
                    "Pine forest",
                    "City rooftops",
                ],
                &["Favorites", "Road trip", "Family"],
            ),
        }
    }
}

#[derive(Default)]
struct Geometry {
    sources: Vec<Bounds<Pixels>>,
    targets: Vec<Bounds<Pixels>>,
}

struct PhotoPickup {
    keys: Vec<usize>,
    bounds: Bounds<Pixels>,
}

pub(super) struct PreviewDemo {
    pub(super) cart: bakery::Cart,
    kind: Example,
    binding: DragBinding,
    _activation: Subscription,
    geometry: Rc<RefCell<Geometry>>,
    pub(super) source: Option<usize>,
    pub(super) over: Option<usize>,
    selected: Vec<usize>,
    photo_pickup: Option<PhotoPickup>,
    current: usize,
    folder: usize,
    pub(super) preview: Option<DragPreview>,
    pub(super) values: Vec<Vec<usize>>,
    pub(super) focus: Vec<FocusHandle>,
    folders: Vec<FocusHandle>,
}

impl PreviewDemo {
    fn toggle_photo(&mut self, id: usize) {
        if let Some(index) = self.selected.iter().position(|item| *item == id) {
            self.selected.remove(index);
        } else {
            self.selected.push(id);
        }
    }

    fn add_to_album(
        &mut self,
        target: usize,
        photos: &[usize],
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let message = if photos.is_empty() {
            "Select photos first.".to_owned()
        } else {
            let album = &mut self.values[target];
            let previous = album.len();
            for key in photos {
                if !album.contains(key) {
                    album.push(*key);
                }
            }
            self.selected.retain(|key| !photos.contains(key));
            let added = album.len() - previous;
            if added == 0 {
                format!("Already in {}.", self.kind.labels().1[target])
            } else {
                format!(
                    "{} added to {}.",
                    photo_count(added),
                    self.kind.labels().1[target]
                )
            }
        };
        announce(
            message,
            AnnounceOptions {
                window: Some(window.window_handle()),
                ..Default::default()
            },
            cx,
        );
    }

    fn destination(&self, point: Point<Pixels>) -> Option<usize> {
        self.geometry
            .borrow()
            .targets
            .iter()
            .position(|bounds| bounds.contains(&point))
    }

    fn move_file(&mut self, source: usize, target: usize) {
        for folder in &mut self.values {
            folder.retain(|id| *id != source);
        }
        self.values[target].push(source);
    }

    pub(super) fn add_tag(&mut self, tag: usize) {
        if !self.values[0].contains(&tag) {
            self.values[0].push(tag);
        }
    }

    pub(super) fn source_cell(&self, id: usize, cx: &Context<Self>) -> gpui::Stateful<gpui::Div> {
        let geometry = self.geometry.clone();
        div()
            .id(("preview-source", id))
            .track_focus(&self.focus[id].clone().tab_stop(self.kind == Example::Tags))
            .debug_selector(move || format!("preview-source-{id}"))
            .relative()
            .child(
                canvas(
                    move |bounds, _, _| geometry.borrow_mut().sources[id] = bounds,
                    |_, (), _, _| {},
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            )
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(move |host, event, window, cx| {
                    if !window.default_prevented() && host.binding.press(event) {
                        host.current = id;
                        host.source = Some(id);
                        host.focus[id].focus(window, cx);
                        cx.notify();
                    }
                }),
            )
    }

    pub(super) fn target_cell(&self, index: usize) -> gpui::Stateful<gpui::Div> {
        let geometry = self.geometry.clone();
        div()
            .id(("preview-target", index))
            .debug_selector(move || format!("preview-target-{index}"))
            .relative()
            .child(
                canvas(
                    move |bounds, _, _| geometry.borrow_mut().targets[index] = bounds,
                    |_, (), _, _| {},
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            )
    }
}

fn photo_count(count: usize) -> String {
    format!("{count} {}", if count == 1 { "photo" } else { "photos" })
}

impl PreviewDemo {
    fn library(&self, window: &Window, cx: &Context<Self>) -> gpui::Div {
        let kind = self.kind;
        let (sources, targets) = kind.labels();
        let colors = styles::colors();
        let measure = self.geometry.clone();
        let album_narrow = kind == Example::Album && window.viewport_size().width < px(440.);
        let mut origin = styles::stack().id("preview-library");
        if kind == Example::Album {
            origin = origin
                .role(gpui::Role::ListBox)
                .aria_label("Library")
                .a11y_synthetic_children(|tree| tree.parent_node().set_multiselectable())
                .grid()
                .grid_cols(PHOTO_COLUMNS)
                .grid_rows_min_content(3)
                .gap_2()
                .min_w_0()
                .when(album_narrow, |grid| {
                    grid.w(px(256.)).max_w_full().flex_none()
                })
                .when(!album_narrow, |grid| grid.flex_1());
        } else {
            origin = origin.child(targets[self.folder]);
        }
        let folder_items = (kind == Example::Files).then(|| &self.values[self.folder]);
        let source_count = folder_items.map_or(sources.len(), Vec::len);
        for position in 0..source_count {
            let id = folder_items.map_or(position, |items| items[position]);
            let binding = self.binding.clone();
            let measure = measure.clone();
            let focus = self.focus[id].clone();
            let tab = kind != Example::Album || self.current == position;
            origin = origin.child(
                div()
                    .id(("preview-source", id))
                    .debug_selector(move || format!("preview-source-{id}"))
                    .role(if kind == Example::Album {
                        gpui::Role::ListBoxOption
                    } else {
                        gpui::Role::Button
                    })
                    .aria_label(sources[id])
                    .aria_selected(self.selected.contains(&id))
                    .when(kind == Example::Album, |element| {
                        element
                            .min_w_0()
                            .aspect_ratio(1.)
                            .overflow_hidden()
                            .when(self.selected.contains(&id), |tile| {
                                tile.bg(colors.surface_2)
                            })
                    })
                    .track_focus(&focus.clone().tab_stop(tab))
                    .tab_stop(tab)
                    .focus_visible(styles::search_focus)
                    .relative()
                    .border_1()
                    .border_color(colors.line)
                    .rounded_md()
                    .p_1()
                    .when(
                        if kind == Example::Album {
                            self.preview.is_some()
                                && self
                                    .photo_pickup
                                    .as_ref()
                                    .is_some_and(|pickup| pickup.keys.contains(&id))
                        } else {
                            self.source == Some(id)
                        },
                        |element| element.opacity(0.48),
                    )
                    .when(kind != Example::Album, |item| item.child(sources[id]))
                    .child(
                        canvas(
                            move |bounds, _, _| measure.borrow_mut().sources[position] = bounds,
                            move |bounds, (), window, _| {
                                if kind == Example::Album {
                                    paint_photo(id, bounds, window);
                                }
                            },
                        )
                        .absolute()
                        .left_0()
                        .top_0()
                        .size_full(),
                    )
                    .when(
                        kind == Example::Album && self.selected.contains(&id),
                        |tile| {
                            tile.border_color(colors.ink).child(
                                div()
                                    .absolute()
                                    .top_1()
                                    .right_1()
                                    .size(px(20.))
                                    .rounded_full()
                                    .bg(colors.ink)
                                    .text_color(colors.paper)
                                    .flex()
                                    .justify_center()
                                    .items_center()
                                    .child(styles::check_icon()),
                            )
                        },
                    )
                    .on_mouse_down(
                        gpui::MouseButton::Left,
                        cx.listener(move |this, event, window, cx| {
                            if !window.default_prevented() && binding.press(event) {
                                this.current = position;
                                this.source = Some(id);
                                if kind == Example::Album {
                                    this.photo_pickup = Some(PhotoPickup {
                                        keys: if this.selected.contains(&id) {
                                            this.selected.clone()
                                        } else {
                                            vec![id]
                                        },
                                        bounds: this.geometry.borrow().sources[position],
                                    });
                                }
                                focus.focus(window, cx);
                                cx.notify();
                            }
                        }),
                    )
                    .on_key_down(cx.listener(
                        move |this, event: &gpui::KeyDownEvent, window, cx| {
                            match event.keystroke.key.as_str() {
                                "space" | "enter" if kind == Example::Album => {
                                    this.toggle_photo(id);
                                }
                                "up" | "down" | "left" | "right" | "home" | "end"
                                    if kind == Example::Album =>
                                {
                                    let modifiers = event.keystroke.modifiers;
                                    if modifiers.alt || modifiers.control || modifiers.platform {
                                        return;
                                    }
                                    let key = event.keystroke.key.as_str();
                                    let next = match key {
                                        "home" => 0,
                                        "end" => sources.len() - 1,
                                        _ => {
                                            let direction = match key {
                                                "up" => [0., -1.],
                                                "down" => [0., 1.],
                                                "left" => [-1., 0.],
                                                _ => [1., 0.],
                                            };
                                            let geometry = this.geometry.borrow();
                                            let candidates = geometry
                                                .sources
                                                .iter()
                                                .enumerate()
                                                .map(|(i, bounds)| (i, (*bounds).into()));
                                            let Some(next) =
                                                gpui_ui_sdk::focus::nearest_in_direction(
                                                    geometry.sources[position].into(),
                                                    candidates,
                                                    direction,
                                                )
                                            else {
                                                return;
                                            };
                                            next
                                        }
                                    };
                                    this.current = next;
                                    this.focus[next].focus(window, cx);
                                }
                                "escape" if kind == Example::Album => this.selected.clear(),
                                "escape" if this.source.is_some() => {
                                    this.source = None;
                                    this.over = None;
                                }
                                "space" | "enter" if this.source == Some(id) => {
                                    this.move_file(id, this.over.unwrap_or(0));
                                    this.source = None;
                                    this.over = None;
                                }
                                "space" | "enter" => {
                                    this.source = Some(id);
                                    this.over = Some(0);
                                }
                                "up" | "down" | "left" | "right" if this.source == Some(id) => {
                                    let limit = targets.len();
                                    let target = this.over.unwrap_or(0);
                                    let delta =
                                        if matches!(event.keystroke.key.as_str(), "up" | "left") {
                                            -1
                                        } else {
                                            1
                                        };
                                    this.over = Some(
                                        target
                                            .saturating_add_signed(delta)
                                            .min(limit.saturating_sub(1)),
                                    );
                                }
                                _ => return,
                            }
                            window.prevent_default();
                            cx.stop_propagation();
                            cx.notify();
                        },
                    ))
                    .when(kind == Example::Album, |element| {
                        element.on_click(cx.listener(move |this, click, _, cx| {
                            // Keydown already toggled the photo before GPUI's keyup click.
                            if matches!(click, gpui::ClickEvent::Mouse(_)) && this.preview.is_none()
                            {
                                this.toggle_photo(id);
                                cx.notify();
                            }
                        }))
                    }),
            );
        }
        let destinations =
            styles::stack().children(targets.iter().enumerate().map(|(index, &label)| {
                let activate = cx.weak_entity();
                let folder = &self.folders[index];
                let items = &self.values[index];
                let detail = if kind == Example::Album {
                    photo_count(items.len())
                } else {
                    format!("{} files", items.len())
                };
                self.target_cell(index)
                    .role(gpui::Role::Button)
                    .aria_label(if kind == Example::Album {
                        if self.selected.is_empty() {
                            format!("{label}, {detail}")
                        } else {
                            format!("Add {} to {label}", photo_count(self.selected.len()))
                        }
                    } else {
                        label.to_owned()
                    })
                    .track_focus(folder)
                    .tab_stop(true)
                    .focus_visible(styles::search_focus)
                    .min_w(px(120.))
                    .rounded_md()
                    .border_1()
                    .border_color(colors.line)
                    .when(self.over == Some(index), |element| {
                        element.bg(colors.surface_2)
                    })
                    .p_2()
                    .when(album_narrow, |album| album.p_1())
                    .when(kind == Example::Album, |album| {
                        let cover = items.last().copied();
                        album.flex().items_center().gap_2().child(
                            canvas(
                                |_, _, _| (),
                                move |bounds, (), window, _| {
                                    if let Some(id) = cover {
                                        paint_photo(id, bounds, window);
                                    } else {
                                        window.paint_quad(
                                            gpui::fill(bounds, colors.tint).corner_radii(px(6.)),
                                        );
                                    }
                                },
                            )
                            .size(px(36.))
                            .flex_none(),
                        )
                    })
                    .child(div().child(label).child(div().text_xs().child(detail)))
                    .on_click(move |_, window, cx| {
                        let _ = activate.update(cx, |this, cx| {
                            if kind == Example::Files {
                                this.folder = index;
                                cx.notify();
                            } else if kind == Example::Album {
                                this.add_to_album(index, &this.selected.clone(), window, cx);
                                cx.notify();
                            }
                        });
                    })
            }));
        let destinations =
            destinations
                .id("preview-drop-targets")
                .when(kind == Example::Album, |element| {
                    element
                        .role(gpui::Role::Group)
                        .aria_label("Albums")
                        .gap_2()
                        .when(!album_narrow, |albums| albums.w(px(176.)).flex_none())
                });
        styles::row()
            .items_start()
            .when(kind == Example::Album, |row| row.w_full())
            .when(album_narrow, |row| row.flex_col().items_center())
            .child(origin)
            .child(destinations)
    }
}

impl Render for PreviewDemo {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let kind = self.kind;
        let content = match kind {
            Example::Cart => bakery::layout(self, window, cx),
            Example::Tags => tags::layout(self, cx),
            Example::Files | Example::Album => self.library(window, cx),
        };
        let mut demo = div()
            .w_full()
            .debug_selector(|| "drag-movement".to_owned())
            .relative()
            .child(content)
            .child(self.binding.listener());
        if let Some(preview) = self.preview
            && let Some(source) = self.source
        {
            let over = self.over.is_some();
            demo = demo.child(preview.layer(move |bounds, window, cx| match kind {
                Example::Tags => tags::paint(source, over, bounds, window, cx),
                Example::Cart => bakery::paint(source, over, bounds, window, cx),
                Example::Files => {
                    preview_label(kind.labels().0[source].to_owned(), bounds, window, cx)
                }
                Example::Album => {
                    if preview.count > 1 {
                        for step in [10., 5.] {
                            let origin = bounds.origin + gpui::point(px(step), px(step));
                            window.paint_quad(
                                gpui::fill(
                                    Bounds::new(origin, bounds.size),
                                    gpui::rgb(PHOTO_COLORS[source].1),
                                )
                                .corner_radii(px(6.)),
                            );
                        }
                    }
                    paint_photo(source, bounds, window);
                    if preview.count > 1 {
                        let badge = Bounds::new(
                            bounds.origin - gpui::point(px(6.), px(6.)),
                            gpui::size(px(26.), px(22.)),
                        );
                        preview_label(preview.count.to_string(), badge, window, cx);
                    }
                }
            }));
        }
        self.binding.keyboard(demo)
    }
}

pub(crate) fn open(kind: Example, window: &mut Window, cx: &mut App) -> Entity<impl Render> {
    window.use_state(cx, |window, cx| {
        let (sources, targets) = kind.labels();
        let (binding, activation) = DragBinding::for_view(
            BindDragOptions {
                threshold: DRAG_THRESHOLD,
                cancel_on_escape: true,
                ..Default::default()
            },
            window,
            cx,
            |this: &mut PreviewDemo, _, _, _| this.source.is_some(),
            |this, sample, _, cx| {
                if this.preview.is_none() {
                    let (bounds, count) = this.photo_pickup.as_ref().map_or_else(
                        || (this.geometry.borrow().sources[this.current], 1),
                        |pickup| (pickup.bounds, pickup.keys.len()),
                    );
                    let mut preview = bind_drag_preview(bounds, sample.origin);
                    preview.count = count;
                    this.preview = Some(preview);
                }
                let point = sample.event.position;
                if let Some(preview) = &mut this.preview {
                    preview.r#move(point);
                }
                this.over = this.destination(point);
                cx.notify();
            },
            |this, end, window, cx| {
                let is_drag = this.preview.take().is_some();
                let photos = this.photo_pickup.take();
                if let Some(source) = this.source.take()
                    && is_drag
                    && let DragEnd::Released(_) = end
                    && let Some(target) = this.over
                {
                    if let Some(photos) = photos {
                        this.add_to_album(target, &photos.keys, window, cx);
                    } else {
                        match this.kind {
                            Example::Cart => this.cart.add(source, window, cx),
                            Example::Tags => this.add_tag(source),
                            Example::Files => this.move_file(source, target),
                            Example::Album => unreachable!("album drag has a captured selection"),
                        }
                    }
                }
                this.over = None;
                cx.notify();
            },
        );
        PreviewDemo {
            cart: bakery::Cart::default(),
            kind,
            binding,
            _activation: activation,
            geometry: Rc::new(RefCell::new(Geometry {
                sources: vec![Bounds::default(); sources.len()],
                targets: vec![Bounds::default(); targets.len()],
            })),
            source: None,
            over: None,
            selected: Vec::new(),
            photo_pickup: None,
            current: 0,
            folder: 0,
            preview: None,
            values: match kind {
                Example::Files => vec![vec![0, 1, 2, 3, 4], vec![5], vec![6], vec![]],
                Example::Album => vec![vec![1], vec![], vec![]],
                _ => vec![Vec::new(); targets.len()],
            },
            focus: sources
                .iter()
                .map(|_| cx.focus_handle().tab_stop(true))
                .collect(),
            folders: targets
                .iter()
                .map(|_| cx.focus_handle().tab_stop(true))
                .collect(),
        }
    })
}
