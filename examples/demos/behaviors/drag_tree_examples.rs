use super::{
    spatial_examples, tree_reorder_folders as folders, tree_reorder_layers as layers,
    tree_reorder_limits as limits, tree_reorder_outline as handbook,
};
use crate::shared::styles;
use gpui::{App, Context, Entity, Render, SharedString, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    drag_and_drop::{
        DragBinding, MoveKeyResult, TreeReorder, TreeReorderOptions, TreeReorderRow,
        create_tree_reorder, subtree_end,
    },
    focus::{RovingFocus, create_roving_focus},
    kernel::{
        Attrs, Focusable, PartContext, Primitive, PrimitiveContext, Scope, SlotDefinition,
        SlotFactory, Subscription,
    },
    parts::{PartElement, PartSpec, Provide, use_instance},
    platform::{AnnounceOptions, announce},
};
use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet},
    rc::Rc,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Example {
    Pages,
    Limits,
    Outline,
    Folders,
    Layers,
}

impl Example {
    fn rows(self) -> &'static [(&'static str, usize)] {
        match self {
            Self::Pages => &[
                ("Guides", 0),
                ("Install", 1),
                ("Forms", 1),
                ("Reference", 0),
                ("Hooks", 1),
                ("Changelog", 0),
            ],
            Self::Limits => &[
                ("Inbox", 0),
                ("Work", 0),
                ("Reports", 1),
                ("Drafts", 1),
                ("Personal", 0),
                ("Travel", 1),
            ],
            Self::Outline => &[
                ("Welcome", 0),
                ("How We Work", 0),
                ("Working Hours", 1),
                ("Meetings", 1),
                ("Weekly Planning", 2),
                ("Time Off", 0),
                ("Holidays", 1),
                ("Equipment", 0),
            ],
            Self::Folders => &[
                ("Projects", 0),
                ("Website", 1),
                ("Drafts", 2),
                ("Launch", 1),
                ("Recipes", 0),
                ("Soups", 1),
                ("Baking", 1),
                ("Travel", 0),
                ("Archive", 0),
            ],
            Self::Layers => &[
                ("Header", 0),
                ("Logo", 1),
                ("Menu", 1),
                ("Hero", 0),
                ("Heading", 1),
                ("Sign Up", 1),
                ("Gallery", 0),
                ("Footer", 0),
            ],
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Pages => "Pages",
            Self::Limits | Self::Folders => "Folders",
            Self::Outline => "Team Handbook outline",
            Self::Layers => "Layers",
        }
    }

    fn indent(self) -> f32 {
        match self {
            Self::Pages => 20.,
            Self::Outline => 24.,
            _ => 16.,
        }
    }
}

struct DragTree {
    kind: Example,
    tree: Rc<RefCell<TreeReorder<String>>>,
    committed: Rc<RefCell<Vec<TreeReorderRow<String>>>>,
    binding: Option<DragBinding>,
    locked: Rc<RefCell<HashSet<String>>>,
    expanded: Rc<RefCell<HashSet<String>>>,
    pickup: Rc<RefCell<Option<String>>>,
    leases: HashMap<String, Subscription>,
    roving: RovingFocus<RowProps>,
    pending: Rc<Cell<bool>>,
    selected: Option<String>,
}

impl DragTree {
    fn shift(&mut self, key: &String, indent: bool, window: &Window, cx: &mut Context<Self>) {
        let (before, depth) = {
            let rows = self.committed.borrow();
            let Some(index) = rows.iter().position(|row| &row.key == key) else {
                return;
            };
            let after = rows
                .get(subtree_end(&rows, index))
                .map(|row| row.key.clone());
            let depth = rows[index].depth;
            (
                after,
                if indent {
                    depth + 1
                } else {
                    depth.saturating_sub(1)
                },
            )
        };
        if self
            .tree
            .borrow_mut()
            .r#move(key, before.as_ref(), depth, window, cx)
        {
            cx.notify();
        }
    }

    fn layer_action(&self, action: layers::Action, window: &Window, cx: &mut Context<Self>) {
        let Some(key) = &self.selected else { return };
        if action == layers::Action::Lock {
            let mut locked = self.locked.borrow_mut();
            if !locked.remove(key) {
                locked.insert(key.clone());
            }
        } else {
            if self.locked.borrow().contains(key) {
                return;
            }
            let Some((before, depth)) = layers::destination(&self.committed.borrow(), key, action)
            else {
                return;
            };
            self.tree
                .borrow_mut()
                .r#move(key, before.as_ref(), depth, window, cx);
        }
        cx.notify();
    }

    fn folder_path(&self, key: &str) -> String {
        let rows = self.committed.borrow();
        let mut path = Vec::new();
        for row in rows.iter() {
            path.truncate(row.depth);
            if row.key == key {
                break;
            }
            path.push(row.key.as_str());
        }
        if path.is_empty() {
            "All folders".to_owned()
        } else {
            path.join(" / ")
        }
    }

    fn toggle(&self, key: &str) {
        let mut expanded = self.expanded.borrow_mut();
        if !expanded.remove(key) {
            expanded.insert(key.to_owned());
        }
    }

    fn folder_key(&mut self, row: &RowProps, key: &str, window: &mut Window, cx: &mut App) -> bool {
        if self.kind != Example::Folders || self.pickup.borrow().is_some() {
            return false;
        }
        match (key, row.expanded) {
            ("enter", _) => self.selected = Some(row.key.clone()),
            ("right", Some(false)) | ("left", Some(true)) => self.toggle(&row.key),
            ("right", Some(true)) | ("left", _) => {
                let rows = self.committed.borrow();
                let Some(at) = rows.iter().position(|r| r.key == row.key) else {
                    return false;
                };
                let target = if key == "right" {
                    rows.get(at + 1)
                } else {
                    rows[..at].iter().rev().find(|r| r.depth < rows[at].depth)
                };
                let Some(target) = target else { return false };
                self.roving
                    .focus(Some(target.key.clone().into()), window, cx);
            }
            _ => return false,
        }
        true
    }

    fn visible(&self) -> Vec<(String, usize, bool)> {
        let mut tree = self.tree.borrow_mut();
        let rows = tree.rows();
        let expanded = self.expanded.borrow();
        let pickup = self.pickup.borrow();
        let mut hidden = None;
        let mut visible = Vec::new();
        for (index, row) in rows.iter().enumerate() {
            let branch = rows
                .get(index + 1)
                .is_some_and(|next| next.depth > row.depth);
            if hidden.is_some_and(|depth| row.depth > depth) {
                if pickup.as_ref() != Some(&row.key) {
                    continue;
                }
            } else {
                hidden = (self.kind == Example::Folders && branch && !expanded.contains(&row.key))
                    .then_some(row.depth);
            }
            visible.push((row.key.clone(), row.depth, branch));
        }
        visible
    }
}

struct RowPrimitive;

impl Primitive for RowPrimitive {
    const NAME: &'static str = "drag-tree-row";
    type Options = ();
    type State = ();
    type Key = &'static str;

    fn state(_: &()) {}
    fn setup(_: &PrimitiveContext<Self>) -> Self {
        Self
    }

    fn slots() -> SlotFactory<Self> {
        SlotFactory::default().slot(TreeRow::slot())
    }
}

struct RowProps {
    key: String,
    tab: bool,
    selected: Option<bool>,
    current: bool,
    expanded: Option<bool>,
    view: gpui::WeakEntity<DragTree>,
}

struct TreeRow;
impl PartSpec for TreeRow {
    type Primitive = RowPrimitive;
    type Props = RowProps;
    type State = ();
    fn key(props: &RowProps, _: &Scope) -> SharedString {
        props.key.clone().into()
    }

    fn bind(
        part: &PartContext<RowPrimitive, RowProps>,
        _: SharedString,
        window: &mut Window,
        cx: &mut App,
    ) {
        let key = part.props.key.clone();
        let _ = part.props.view.update(cx, |this, cx| {
            this.leases.entry(key.clone()).or_insert_with(|| {
                let focus = this.roving.bind(part.handle.clone(), window, cx);
                let select = part.props.selected.map(|_| {
                    let owner = part.props.view.clone();
                    let layer = key.clone();
                    window.on_focus_in(part.handle.focus(), cx, move |_, cx| {
                        let _ = owner.update(cx, |this, cx| {
                            this.selected = Some(layer.clone());
                            cx.notify();
                        });
                    })
                });
                let movement = TreeReorder::bind(&this.tree, key, part.handle.clone(), window, cx);
                Subscription::new(move || drop((focus, movement, select)))
            });
        });
    }
    fn slot() -> SlotDefinition<RowPrimitive, RowProps, ()> {
        SlotDefinition::new("row", |_, _: &PartContext<RowPrimitive, RowProps>| ())
            .role(gpui::Role::TreeItem)
            .press(|part, press, window, cx| {
                if matches!(press.event, Some(gpui::ClickEvent::Keyboard(_))) {
                    return;
                }
                part.handle.focus().focus(window, cx);
                let _ = part.props.view.update(cx, |this, cx| {
                    if this.kind == Example::Folders {
                        this.selected = Some(part.props.key.clone());
                        cx.notify();
                    }
                });
            })
            .focusable(|_, part| {
                if part.props.tab {
                    Focusable::Tab
                } else {
                    Focusable::Programmatic
                }
            })
            .attrs(|_, part| Attrs {
                expanded: part.props.expanded,
                selected: part.props.selected,
                current: part
                    .props
                    .current
                    .then_some(gpui::accesskit::AriaCurrent::True),
                ..Default::default()
            })
            .on_mouse_down(|part, event, window, cx| {
                if event.button != gpui::MouseButton::Left || window.default_prevented() {
                    return;
                }
                let row = &part.props;
                let _ = row.view.update(cx, |this, cx| {
                    this.roving.pointer_down();
                    part.handle.focus().focus(window, cx);
                    if !this.locked.borrow().contains(&row.key)
                        && let Some(binding) =
                            TreeReorder::pointerdown(&this.tree, event, &row.key, false)
                    {
                        this.binding = Some(binding);
                    }
                    cx.notify();
                });
            })
            .on_key_down(|part, event, window, cx| {
                let row = &part.props;
                let _ = row.view.update(cx, |this, cx| {
                    let result = if this.folder_key(row, &event.keystroke.key, window, cx) {
                        MoveKeyResult::Handled
                    } else {
                        this.tree.borrow_mut().keydown(event, &row.key, false)
                    };
                    result.apply(window, cx);
                    if result == MoveKeyResult::Unhandled {
                        if this.kind == Example::Layers
                            && matches!(event.keystroke.key.as_str(), "enter" | "space")
                        {
                            window.prevent_default();
                            return;
                        }
                        if this
                            .roving
                            .keydown(event, part.handle.focus(), false, window, cx)
                            .is_none()
                        {
                            return;
                        }
                        cx.stop_propagation();
                    }
                    cx.notify();
                });
            })
    }
}

impl Render for DragTree {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (instance, id) = use_instance::<RowPrimitive>("drag-tree".into(), (), window, cx);
        let colors = styles::colors();
        let kind = self.kind;
        let shown = self.visible();
        self.leases
            .retain(|key, _| shown.iter().any(|row| row.0 == *key));
        let stop = self.roving.stop_for(|_| true);
        if self.pending.take()
            && let Some(message) = self.tree.borrow().announcement()
        {
            announce(
                message.to_owned(),
                AnnounceOptions {
                    window: Some(window.window_handle()),
                    ..Default::default()
                },
                cx,
            );
        }
        let outline = kind == Example::Outline;
        let file_tree = kind == Example::Folders;
        let layers = kind == Example::Layers;
        let stacked = window.viewport_size().width < px(416.);
        let narrow = window.viewport_size().width < px(352.);
        let mut numbers = Vec::<usize>::new();
        let mut list = styles::stack()
            .id(id)
            .debug_selector(|| "drag-tree".to_owned())
            .role(gpui::Role::Tree)
            .aria_label(kind.label())
            .gap(px(2.))
            .when(!outline && !file_tree && !layers, |s| s.p(px(5.)))
            .when(layers, |s| {
                s.p(px(6.))
                    .aria_description(layers::KEYS)
                    .flex_none()
                    .when(!stacked, |s| s.flex_grow_1().flex_basis(px(192.)))
            })
            .when(file_tree, |s| {
                s.p(px(6.))
                    .flex_none()
                    .bg(colors.tint)
                    .aria_description(folders::KEYS)
                    .when(!stacked, |s| s.w(px(240.)).min_h(px(320.)))
            })
            .when(outline, |s| {
                s.pt(px(6.))
                    .border_t_1()
                    .border_color(colors.line_faint)
                    .aria_description(handbook::KEYS)
            });
        let mut carried = None;
        for (index, (key, depth, branch)) in shown.into_iter().enumerate() {
            let active = self.selected.as_ref() == Some(&key);
            let selected = (kind == Example::Layers).then_some(active);
            let current = file_tree && active;
            let locked = self.locked.borrow().contains(&key);
            let expanded =
                (branch && kind == Example::Folders).then(|| self.expanded.borrow().contains(&key));
            let moving = self.tree.borrow().moving(&key);
            let dragging = self.tree.borrow().dragging(&key);
            let number = if outline {
                numbers.resize(depth + 1, 0);
                numbers[depth] += 1;
                numbers
                    .iter()
                    .map(usize::to_string)
                    .collect::<Vec<_>>()
                    .join(".")
            } else {
                String::new()
            };
            let label = if outline {
                handbook::label(&key, &number, narrow)
            } else if layers && locked {
                format!("{key} Locked")
            } else {
                key.clone()
            };
            let count = match kind {
                Example::Limits => Some(limits::count(&key)),
                Example::Folders => Some(folders::files(&key).len()),
                _ => None,
            };
            if carried.is_none() && dragging {
                carried = Some(key.clone());
            }
            let owner = cx.weak_entity();
            let name = key.clone();
            let selector = key.clone();
            let tab = stop.as_ref().map_or(index == 0, |s| s.as_ref() == key);
            list = list.child(
                PartElement::<TreeRow>::with_props(RowProps {
                    key: key.clone(),
                    selected,
                    current,
                    expanded,
                    tab,
                    view: owner.clone(),
                })
                .id(SharedString::from(key.clone()))
                .aria_label(label)
                .render(move |props, _, _, _| {
                    let row = div()
                        .ml(px(depth as f32 * kind.indent()))
                        .h(px(if file_tree || layers { 30. } else { 32. }))
                        .flex_none()
                        .flex()
                        .items_center()
                        .gap_2()
                        .px_2()
                        .rounded_md()
                        .when(!locked && !file_tree, |s| s.cursor_grab())
                        .when(current, |s| {
                            s.bg(colors.surface_2).font_weight(gpui::FontWeight::MEDIUM)
                        })
                        .when(outline && depth == 0, |s| {
                            s.font_weight(gpui::FontWeight::SEMIBOLD)
                        })
                        .when(outline && dragging, |s| {
                            s.border_1()
                                .border_color(colors.line_faint)
                                .text_color(colors.muted)
                        })
                        .when(moving && !(outline && dragging), |s| {
                            s.bg(colors.tint)
                                .border_1()
                                .border_color(colors.ink)
                                .text_color(colors.muted)
                        })
                        .when(selected == Some(true) && !moving, |s| {
                            s.bg(colors.surface_2).font_weight(gpui::FontWeight::MEDIUM)
                        });
                    let row = match kind {
                        Example::Folders => row.child(folders::row(name, expanded, move |cx| {
                            let _ = owner.update(cx, |this, cx| {
                                this.toggle(&key);
                                cx.notify();
                            });
                        })),
                        Example::Outline => {
                            row.child(handbook::row(&name, &number, narrow, dragging))
                        }
                        Example::Limits => {
                            row.child(limits::row(name, move |indent, window, cx| {
                                let _ = owner
                                    .update(cx, |this, cx| this.shift(&key, indent, window, cx));
                            }))
                        }
                        Example::Layers => row.child(layers::row(name, locked)),
                        Example::Pages => row.child(name),
                    };
                    props
                        .apply(row)
                        .when_some(count, |s, n| s.aria_value(n.to_string()))
                        .aria_level(depth + 1)
                        .debug_selector(move || selector.clone())
                        .hover(move |s| s.bg(colors.tint))
                        .focus_visible(styles::search_focus)
                }),
            );
        }
        let mut host = div()
            .w_full()
            .rounded_lg()
            .bg(colors.surface_1)
            .shadow(vec![
                gpui::BoxShadow::new(px(0.), px(0.), colors.line.into()).spread_radius(px(1.)),
            ])
            .when(outline, |s| s.p(px(6.)).child(handbook::header()))
            .when(file_tree || layers, |s| {
                s.flex().when(stacked, |s| s.flex_col())
            });
        if layers && let Some(selected) = &self.selected {
            host = host.child(layers::canvas(
                self.tree.borrow_mut().rows(),
                selected,
                stacked,
            ));
        }
        host = host.child(Scope::current().with(instance).wrap(list));
        if file_tree && let Some(current) = &self.selected {
            host = host.child(folders::pane(current, self.folder_path(current), stacked));
        }
        if layers && let Some(selected) = &self.selected {
            let owner = cx.weak_entity();
            let controls = layers::controls(
                &self.committed.borrow(),
                selected,
                self.locked.borrow().contains(selected),
                move |action, window, cx| {
                    let _ = owner.update(cx, |this, cx| this.layer_action(action, window, cx));
                },
            );
            host = styles::stack().child(controls).child(host);
        }
        if let Some(binding) = &self.binding {
            host = binding.keyboard(host.child(binding.listener()));
            if let (Some(preview), Some(name)) = (binding.preview(), carried) {
                host = host.child(preview.layer(move |bounds, window, cx| {
                    if outline {
                        handbook::paint(&name, narrow, bounds, window, cx);
                        if preview.count > 1 {
                            paint_count(preview.count, bounds, window, cx);
                        }
                    } else {
                        super::drag_preview_examples::preview_label(name, bounds, window, cx);
                    }
                }));
            }
        }
        host
    }
}

fn paint_count(
    count: usize,
    bounds: gpui::Bounds<gpui::Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let colors = styles::colors();
    let origin = gpui::point(bounds.right() - px(12.), bounds.top() - px(8.));
    let badge = gpui::Bounds::new(origin, gpui::size(px(20.), px(20.)));
    window.paint_quad(gpui::fill(badge, colors.ink).corner_radii(px(10.)));
    let text = count.to_string();
    let mut font = gpui::font(crate::shared::SANS_FONT);
    font.weight = gpui::FontWeight::SEMIBOLD;
    let run = gpui::TextRun {
        len: text.len(),
        font,
        color: colors.paper.into(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let line = window
        .text_system()
        .shape_line(text.into(), px(11.), &[run], None);
    let _ = line.paint(
        origin,
        badge.size.height,
        gpui::TextAlign::Center,
        Some(badge.size.width),
        window,
        cx,
    );
}

pub(crate) fn open(kind: Example, window: &mut Window, cx: &mut App) -> Entity<impl Render> {
    window.use_state(cx, |_, _| {
        let rows = kind
            .rows()
            .iter()
            .map(|&(key, depth)| TreeReorderRow {
                key: key.to_owned(),
                depth,
            })
            .collect::<Vec<_>>();
        let committed = Rc::new(RefCell::new(rows.clone()));
        let read = committed.clone();
        let write = committed.clone();
        let pending = Rc::new(Cell::new(false));
        let changed = pending.clone();
        let locked = Rc::new(RefCell::new(match kind {
            Example::Limits => HashSet::from(["Inbox".to_owned()]),
            Example::Layers => HashSet::from(["Header".to_owned()]),
            _ => HashSet::new(),
        }));
        let disabled = locked.clone();
        let expanded = Rc::new(RefCell::new(HashSet::from([
            "Projects".to_owned(),
            "Website".to_owned(),
        ])));
        let opened = expanded.clone();
        let pickup = Rc::new(RefCell::new(None));
        let moving = pickup.clone();
        let tree = create_tree_reorder(
            rows,
            TreeReorderOptions {
                key: Some(Box::new(move || read.borrow().clone())),
                set: Some(Box::new(move |rows, details| {
                    if kind == Example::Folders
                        && let Some(parent) = &details.parent
                    {
                        opened.borrow_mut().insert(parent.clone());
                    }
                    write.replace(rows.to_vec());
                    true
                })),
                max_depth: if kind == Example::Limits {
                    Some(Box::new(|| 1))
                } else {
                    None
                },
                message: match kind {
                    Example::Limits => Some(Box::new(limits::message)),
                    Example::Layers => Some(Box::new(layers::message)),
                    _ => None,
                },
                disabled: Some(Box::new(move |key: &String| {
                    disabled.borrow().contains(key)
                })),
                indent: Some(Box::new(move || kind.indent())),
                draft: Some(Box::new(move |draft| {
                    moving.replace(draft.map(|d| d.key.clone()));
                    changed.set(true);
                })),
                preview: matches!(kind, Example::Pages | Example::Outline),
                ..Default::default()
            },
        )
        .expect("the example uses consecutive tree depths");
        DragTree {
            kind,
            tree: Rc::new(RefCell::new(tree)),
            committed,
            binding: None,
            locked,
            expanded,
            pickup,
            leases: HashMap::new(),
            roving: create_roving_focus(spatial_examples::options("row")),
            pending,
            selected: match kind {
                Example::Folders => Some("Website".to_owned()),
                Example::Layers => Some("Sign Up".to_owned()),
                _ => None,
            },
        }
    })
}
