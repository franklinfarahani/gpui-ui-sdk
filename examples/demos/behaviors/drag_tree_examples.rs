use super::{spatial_examples, tree_reorder_limits as limits, tree_reorder_outline as handbook};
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
                ("Launch", 2),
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
            Self::Limits => "Folders",
            Self::Outline => "Team Handbook outline",
            Self::Folders => "File tree",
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

    fn locked(self, key: &str) -> bool {
        (self == Self::Limits && key == "Inbox") || (self == Self::Layers && key == "Header")
    }
}

struct DragTree {
    kind: Example,
    tree: Rc<RefCell<TreeReorder<String>>>,
    committed: Rc<RefCell<Vec<TreeReorderRow<String>>>>,
    binding: Option<DragBinding>,
    closed: HashSet<String>,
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

    fn visible(&self) -> Vec<(String, usize, bool)> {
        let mut tree = self.tree.borrow_mut();
        let rows = tree.rows();
        let mut hidden = None;
        let mut visible = Vec::new();
        for (index, row) in rows.iter().enumerate() {
            if let Some(depth) = hidden {
                if row.depth > depth {
                    continue;
                }
                hidden = None;
            }
            let branch = rows
                .get(index + 1)
                .is_some_and(|next| next.depth > row.depth);
            visible.push((row.key.clone(), row.depth, branch));
            if self.closed.contains(&row.key) {
                hidden = Some(row.depth);
            }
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
                let movement = TreeReorder::bind(&this.tree, key, part.handle.clone(), window, cx);
                Subscription::new(move || drop((focus, movement)))
            });
        });
    }
    fn slot() -> SlotDefinition<RowPrimitive, RowProps, ()> {
        SlotDefinition::new("row", |_, _: &PartContext<RowPrimitive, RowProps>| ())
            .role(gpui::Role::TreeItem)
            .press(|part, _, window, cx| part.handle.focus().focus(window, cx))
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
                ..Default::default()
            })
            .on_mouse_down(|part, event, window, cx| {
                if event.button != gpui::MouseButton::Left || window.default_prevented() {
                    return;
                }
                let row = &part.props;
                let _ = row.view.update(cx, |this, cx| {
                    this.roving.pointer_down();
                    if row.selected.is_some() {
                        this.selected = Some(row.key.clone());
                    }
                    part.handle.focus().focus(window, cx);
                    if !this.kind.locked(&row.key)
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
                    let result = this.tree.borrow_mut().keydown(event, &row.key, false);
                    result.apply(window, cx);
                    if result == MoveKeyResult::Unhandled {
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
        let narrow = window.viewport_size().width < px(352.);
        let mut numbers = Vec::<usize>::new();
        let mut list = styles::stack()
            .id(id)
            .debug_selector(|| "drag-tree".to_owned())
            .role(gpui::Role::Tree)
            .aria_label(kind.label())
            .gap(px(2.))
            .when(!outline, |s| s.p(px(5.)))
            .when(outline, |s| {
                s.pt(px(6.))
                    .border_t_1()
                    .border_color(colors.line_faint)
                    .aria_description(handbook::KEYS)
            });
        let mut carried = None;
        for (index, (key, depth, branch)) in shown.into_iter().enumerate() {
            let selected = matches!(kind, Example::Folders | Example::Layers)
                .then(|| self.selected.as_ref() == Some(&key));
            let locked = kind.locked(&key);
            let expanded =
                (branch && kind == Example::Folders).then(|| !self.closed.contains(&key));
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
            } else {
                key.clone()
            };
            let count = (kind == Example::Limits).then(|| limits::count(&key));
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
                    expanded,
                    tab,
                    view: owner.clone(),
                })
                .id(SharedString::from(key.clone()))
                .aria_label(label)
                .render(move |props, _, _, _| {
                    let mut row = div()
                        .ml(px(depth as f32 * kind.indent()))
                        .h(px(32.))
                        .flex_none()
                        .flex()
                        .items_center()
                        .gap_2()
                        .px_2()
                        .rounded_md()
                        .when(!locked, |s| s.cursor_grab())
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
                        .when(selected == Some(true), |s| s.bg(colors.surface_2));
                    if let Some(expanded) = expanded {
                        let owner = owner.clone();
                        let toggle = key.clone();
                        row = row.child(
                            div()
                                .id("disclosure")
                                .role(gpui::Role::Button)
                                .aria_label(if expanded { "Collapse" } else { "Expand" })
                                .child(if expanded { "▾" } else { "▸" })
                                .on_mouse_down(gpui::MouseButton::Left, |_, window, cx| {
                                    window.prevent_default();
                                    cx.stop_propagation();
                                })
                                .on_click(move |_, _, cx| {
                                    let _ = owner.update(cx, |this, cx| {
                                        if !this.closed.remove(&toggle) {
                                            this.closed.insert(toggle.clone());
                                        }
                                        cx.stop_propagation();
                                        cx.notify();
                                    });
                                }),
                        );
                    }
                    let row = match kind {
                        Example::Outline => {
                            row.child(handbook::row(&name, &number, narrow, dragging))
                        }
                        Example::Limits => {
                            row.child(limits::row(name, move |indent, window, cx| {
                                let _ = owner
                                    .update(cx, |this, cx| this.shift(&key, indent, window, cx));
                            }))
                        }
                        _ => row.child(if locked {
                            format!("{name} · Locked")
                        } else {
                            name
                        }),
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
            .child(Scope::current().with(instance).wrap(list));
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
        let tree = create_tree_reorder(
            rows,
            TreeReorderOptions {
                key: Some(Box::new(move || read.borrow().clone())),
                set: Some(Box::new(move |rows, _| {
                    write.replace(rows.to_vec());
                    true
                })),
                max_depth: (kind == Example::Limits).then_some(1),
                message: if kind == Example::Limits {
                    Some(Box::new(limits::message))
                } else {
                    None
                },
                disabled: Some(Box::new(move |key: &String| kind.locked(key))),
                indent: Some(Box::new(move || kind.indent())),
                draft: Some(Box::new(move |_| changed.set(true))),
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
            closed: HashSet::new(),
            leases: HashMap::new(),
            roving: create_roving_focus(spatial_examples::options("row")),
            pending,
            selected: None,
        }
    })
}
