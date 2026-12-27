use crate::shared::styles;
use gpui::{App, Context, Entity, Render, SharedString, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    drag_and_drop::{
        DragBinding, MoveKeyResult, TreeReorder, TreeReorderOptions, TreeReorderRow,
        create_tree_reorder,
    },
    kernel::{
        Attrs, Focusable, PartContext, Primitive, PrimitiveContext, Scope, SlotDefinition,
        SlotFactory, Subscription,
    },
    parts::{PartElement, PartSpec},
};
use std::{
    cell::RefCell,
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
            Self::Outline => "Handbook",
            Self::Folders => "File tree",
            Self::Layers => "Layers",
        }
    }

    fn locked(self, key: &str) -> bool {
        (self == Self::Limits && key == "Inbox") || (self == Self::Layers && key == "Header")
    }
}

struct DragTree {
    kind: Example,
    tree: Rc<RefCell<TreeReorder<String>>>,
    binding: Option<DragBinding>,
    closed: HashSet<String>,
    leases: Rc<RefCell<HashMap<String, Subscription>>>,
    selected: Option<String>,
}

impl DragTree {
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
    selected: bool,
    expanded: Option<bool>,
    view: gpui::WeakEntity<DragTree>,
    tree: Rc<RefCell<TreeReorder<String>>>,
    leases: Rc<RefCell<HashMap<String, Subscription>>>,
}

struct TreeRow;

impl PartSpec for TreeRow {
    type Primitive = RowPrimitive;
    type Props = RowProps;
    type State = ();

    fn standalone() -> Option<()> {
        Some(())
    }

    fn key(props: &RowProps, _: &Scope) -> SharedString {
        props.key.clone().into()
    }

    fn bind(
        part: &PartContext<RowPrimitive, RowProps>,
        _: SharedString,
        window: &mut Window,
        cx: &mut App,
    ) {
        let row = &part.props;
        row.leases
            .borrow_mut()
            .entry(row.key.clone())
            .or_insert_with(|| {
                TreeReorder::bind(&row.tree, row.key.clone(), part.handle.clone(), window, cx)
            });
    }

    fn slot() -> SlotDefinition<RowPrimitive, RowProps, ()> {
        SlotDefinition::new("row", |_, _: &PartContext<RowPrimitive, RowProps>| ())
            .role(gpui::Role::TreeItem)
            .press(|part, press, window, cx| {
                // A mouse press already selected the row before starting the drag.
                if press
                    .event
                    .is_some_and(|event| matches!(event, gpui::ClickEvent::Mouse(_)))
                {
                    return;
                }
                let row = &part.props;
                let _ = row.view.update(cx, |this, cx| {
                    this.selected = Some(row.key.clone());
                    part.handle.focus().focus(window, cx);
                    cx.notify();
                });
            })
            .focusable(|_, _| Focusable::Tab)
            .attrs(|_, part| Attrs {
                expanded: part.props.expanded,
                selected: Some(part.props.selected),
                ..Default::default()
            })
            .on_mouse_down(|part, event, window, cx| {
                let row = &part.props;
                let _ = row.view.update(cx, |this, cx| {
                    this.selected = Some(row.key.clone());
                    part.handle.focus().focus(window, cx);
                    if !this.kind.locked(&row.key)
                        && let Some(binding) =
                            TreeReorder::pointerdown(&row.tree, event, &row.key, false)
                    {
                        this.binding = Some(binding);
                    }
                    cx.notify();
                });
            })
            .on_key_down(|part, event, window, cx| {
                let row = &part.props;
                let result = row.tree.borrow_mut().keydown(event, &row.key, false);
                result.apply(window, cx);
                if result != MoveKeyResult::Unhandled {
                    let _ = row.view.update(cx, |_, cx| cx.notify());
                }
            })
    }
}

impl Render for DragTree {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let kind = self.kind;
        let shown = self.visible();
        self.leases
            .borrow_mut()
            .retain(|key, _| shown.iter().any(|row| row.0 == *key));
        let mut view = styles::stack()
            .id("drag-tree")
            .debug_selector(|| "drag-tree".to_owned())
            .role(gpui::Role::Tree)
            .aria_label(kind.label())
            .child(kind.label());
        for (key, depth, branch) in shown {
            let selected = self.selected.as_ref() == Some(&key);
            let locked = kind.locked(&key);
            let expanded = !self.closed.contains(&key);
            let moving = self.tree.borrow().moving(&key);
            let toggle = key.clone();
            let owner = cx.weak_entity();
            let name = key.clone();
            view = view.child(
                PartElement::<TreeRow>::with_props(RowProps {
                    key: key.clone(),
                    selected,
                    expanded: branch.then_some(expanded),
                    view: owner.clone(),
                    tree: self.tree.clone(),
                    leases: self.leases.clone(),
                })
                .id(SharedString::from(key.clone()))
                .aria_label(key)
                .render(move |props, _, _, _| {
                    props.apply(
                        div()
                            .ml(px((depth * 20) as f32))
                            .p_1()
                            .rounded_md()
                            .border_1()
                            .border_color(colors.line)
                            .when(moving || selected, |row| row.bg(colors.surface_2))
                            .child(
                                styles::row()
                                    .when(branch, |row| {
                                        row.child(
                                            div()
                                                .id("disclosure")
                                                .role(gpui::Role::Button)
                                                .aria_label(if expanded {
                                                    "Collapse"
                                                } else {
                                                    "Expand"
                                                })
                                                .child(if expanded { "▾" } else { "▸" })
                                                .on_click(move |_, _, cx| {
                                                    let _ = owner.update(cx, |this, cx| {
                                                        if !this.closed.remove(&toggle) {
                                                            this.closed.insert(toggle.clone());
                                                        }
                                                        cx.stop_propagation();
                                                        cx.notify();
                                                    });
                                                }),
                                        )
                                    })
                                    .child(if locked {
                                        format!("{name} · Locked")
                                    } else {
                                        name
                                    }),
                            ),
                    )
                }),
            );
        }
        if let Some(message) = self.tree.borrow().announcement() {
            view = view.child(
                div()
                    .id("outline-status")
                    .role(gpui::Role::Status)
                    .aria_label(message.to_owned())
                    .child(message.to_owned()),
            );
        }
        if let Some(binding) = &self.binding {
            view = view.child(binding.listener());
            if let Some(preview) = binding.preview() {
                view = view.child(preview.layer(move |bounds, window, _| {
                    window.paint_quad(gpui::fill(bounds, colors.line));
                }));
            }
        }
        view
    }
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
            .collect();
        let tree = create_tree_reorder(
            rows,
            TreeReorderOptions {
                max_depth: (kind == Example::Limits).then_some(2),
                disabled: Some(Box::new(move |key: &String| kind.locked(key))),
                preview: kind == Example::Layers,
                ..Default::default()
            },
        )
        .expect("the example uses consecutive tree depths");
        DragTree {
            kind,
            tree: Rc::new(RefCell::new(tree)),
            binding: None,
            closed: HashSet::new(),
            leases: Rc::new(RefCell::new(HashMap::new())),
            selected: None,
        }
    })
}
