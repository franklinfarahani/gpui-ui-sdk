// Adapted from UI SDK's reorder-form example (Apache-2.0).
use crate::shared::{check_controls::switch::track, styles};
use gpui::{App, FontWeight, IntoElement, Pixels, Role, SharedString, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    drag_and_drop::{DragBinding, Reorder, ReorderOptions, create_reorder},
    kernel::{
        Attrs, Focusable, PartContext, Primitive, PrimitiveContext, Scope, SlotDefinition,
        SlotFactory,
    },
    parts::{PartElement, PartSpec, Provide, use_instance},
    platform::{AnnounceOptions, announce},
    switch::Switch,
};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
};

#[derive(Clone, Copy)]
struct Field {
    key: &'static str,
    label: &'static str,
    kind: &'static str,
    icon: &'static str,
    required: bool,
}

const FIELDS: [Field; 5] = [
    Field {
        key: "name",
        label: "Full name",
        kind: "Short text",
        icon: "M4 7V4h16v3M12 4v16m-4 0h8",
        required: true,
    },
    Field {
        key: "email",
        label: "Email",
        kind: "Email address",
        icon: "M16 12a4 4 0 1 1-8 0 4 4 0 1 1 8 0Zm0-4v5a3 3 0 0 0 6 0v-1a10 10 0 1 0-4 8",
        required: true,
    },
    Field {
        key: "phone",
        label: "Phone",
        kind: "Phone number",
        icon: "M3 3h5l2 5-3 2a15 15 0 0 0 7 7l2-3 5 2v5A18 18 0 0 1 3 3Z",
        required: false,
    },
    Field {
        key: "date",
        label: "Preferred date",
        kind: "Date",
        icon: "M3 5h18v16H3ZM3 10h18M8 2v6m8-6v6",
        required: false,
    },
    Field {
        key: "notes",
        label: "Notes",
        kind: "Long text",
        icon: "M3 6h18M3 12h18M3 18h12",
        required: false,
    },
];

fn field(key: &str) -> Field {
    FIELDS
        .into_iter()
        .find(|field| field.key == key)
        .expect("known field")
}

struct Drag {
    binding: DragBinding,
    start: Pixels,
    from: usize,
}

struct FormBuilder {
    reorder: Rc<RefCell<Reorder>>,
    drag: RefCell<Option<Drag>>,
    pending: Rc<Cell<bool>>,
    blur: RefCell<HashMap<&'static str, gpui::Subscription>>,
}

impl Primitive for FormBuilder {
    const NAME: &'static str = "formbuilder";
    type Options = ();
    type State = ();
    type Key = &'static str;
    fn state(_: &()) {}
    fn setup(_: &PrimitiveContext<Self>) -> Self {
        let pending = Rc::new(Cell::new(false));
        let changed = pending.clone();
        let reorder = create_reorder(
            FIELDS.map(|field| field.key.to_owned()).to_vec(),
            ReorderOptions {
                slot: "field",
                label: Some(Box::new(|key| Some(field(key).label.to_owned()))),
                announce: Some(Box::new(move |_| changed.set(true))),
                ..Default::default()
            },
        );
        Self {
            reorder: Rc::new(RefCell::new(reorder)),
            drag: RefCell::default(),
            pending,
            blur: RefCell::default(),
        }
    }
    fn slots() -> SlotFactory<Self> {
        SlotFactory::default()
            .slot(Field::slot())
            .slot(Handle::slot())
    }
}

impl PartSpec for Field {
    type Primitive = FormBuilder;
    type Props = Field;
    type State = ();
    fn key(props: &Field, _: &Scope) -> SharedString {
        props.key.into()
    }
    fn slot() -> SlotDefinition<FormBuilder, Field, ()> {
        SlotDefinition::new("field", |_, _: &PartContext<FormBuilder, Field>| ())
            .role(Role::ListItem)
            .bind(|part| {
                Some(
                    part.instance
                        .api()
                        .reorder
                        .borrow()
                        .bind("field", part.handle.clone()),
                )
            })
    }
}

struct Handle;

impl PartSpec for Handle {
    type Primitive = FormBuilder;
    type Props = Field;
    type State = ();
    fn key(props: &Field, _: &Scope) -> SharedString {
        props.key.into()
    }
    fn bind(
        part: &PartContext<FormBuilder, Field>,
        _: SharedString,
        window: &mut Window,
        cx: &mut App,
    ) {
        let host = part.instance.api();
        let key = part.props.key;
        host.blur.borrow_mut().entry(key).or_insert_with(|| {
            let owner = Rc::downgrade(&host.reorder);
            window.on_focus_out(part.handle.focus(), cx, move |_, window, _| {
                if let Some(owner) = owner.upgrade()
                    && owner.borrow_mut().focus_left_from(key)
                {
                    window.refresh();
                }
            })
        });
    }
    fn slot() -> SlotDefinition<FormBuilder, Field, ()> {
        SlotDefinition::new("handle", |_, _: &PartContext<FormBuilder, Field>| ())
            .role(Role::Button)
            .focusable(|_, _| Focusable::Tab)
            .attrs(|_, _| Attrs {
                description: Some("Press Space to pick up the field, the arrow keys to move it, and Space to drop it.".into()),
                ..Default::default()
            })
            .press(|part, _, window, cx| part.handle.focus().focus(window, cx))
            .on_mouse_down(|part, event, window, cx| {
                let host = part.instance.api();
                let key = part.props.key;
                if let Some(binding) = Reorder::pointerdown(&host.reorder, event, key, false) {
                    let from = host.reorder.borrow_mut().order().iter().position(|item| item == key).expect("mounted field");
                    host.drag.replace(Some(Drag { binding, start: event.position.y, from }));
                    part.handle.focus().focus(window, cx);
                    window.refresh();
                }
            })
            .on_key_down(|part, event, window, cx| {
                let result = part.instance.api().reorder.borrow_mut().keydown(event, part.props.key, false, 1);
                result.apply(window, cx);
                window.refresh();
            })
    }
}

fn grip(field: Field, dragging: bool) -> impl IntoElement {
    let colors = styles::colors();
    let label = format!("Reorder {}", field.label);
    PartElement::<Handle>::with_props(field)
        .id("grip")
        .aria_label(label.clone())
        .render(move |props, _, _, _| {
            props
                .apply(
                    div()
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .w(px(28.))
                        .h(px(36.))
                        .rounded_md()
                        .cursor_grab()
                        .text_color(colors.muted)
                        .hover(move |style| style.bg(colors.tint).text_color(colors.ink))
                        .when(dragging, |handle| {
                            handle.text_color(colors.ink).cursor_move()
                        })
                        .child(styles::Icon(
                            "M9 5h.1M15 5h.1M9 12h.1M15 12h.1M9 19h.1M15 19h.1",
                            16.,
                        )),
                )
                .debug_selector(move || label.clone())
                .focus_visible(styles::search_focus)
        })
}

fn required(field: Field) -> impl IntoElement {
    let label = format!("{} is required", field.label);
    div()
        .id("required")
        .flex_none()
        .debug_selector({
            let label = label.clone();
            move || label.clone()
        })
        .child(track(
            Switch::new()
                .id(field.key)
                .default_checked(field.required)
                .aria_label(label),
            30.,
            false,
            None,
        ))
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let (instance, id) = use_instance::<FormBuilder>("booking-request".into(), (), window, cx);
    let host = instance.api();
    let colors = styles::colors();
    let mut reorder = host.reorder.borrow_mut();
    let order = reorder.order().to_vec();
    if host.pending.take()
        && let Some(message) = reorder.announcement()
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
    let wide = window.viewport_size().width >= px(400.);
    let drag = host.drag.borrow();
    let mut list = styles::stack()
        .id("fields")
        .gap_2()
        .role(Role::List)
        .aria_label("Fields");
    for (index, key) in order.iter().enumerate() {
        let field = field(key);
        let moving = reorder.moving(key);
        let dragging = reorder.dragging(key);
        let offset = drag.as_ref().filter(|_| dragging).map(|drag| {
            let stride = px(60.);
            let delta =
                window.mouse_position().y - drag.start - stride * (index as f32 - drag.from as f32);
            delta.clamp(
                -stride * index as f32,
                stride * (order.len() - index - 1) as f32,
            )
        });
        list = list.child(
            PartElement::<Field>::with_props(field)
                .id(field.key)
                .aria_label(field.label)
                .render(move |props, _, _, _| {
                    props
                        .apply(
                            styles::row()
                                .w_full()
                                .h(px(52.))
                                .flex_none()
                                .pl_1()
                                .pr_3()
                                .rounded_md()
                                .border_1()
                                .border_color(if moving { colors.ink } else { colors.line })
                                .bg(if moving {
                                    colors.tint
                                } else {
                                    colors.surface_1
                                })
                                .when_some(offset, |row, offset| {
                                    row.relative().top(offset).shadow_md().bg(colors.surface_2)
                                })
                                .child(grip(field, dragging))
                                .when(wide, |row| row.child(styles::Icon(field.icon, 16.)))
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .flex_1()
                                        .min_w_0()
                                        .child(
                                            div()
                                                .truncate()
                                                .font_weight(FontWeight::MEDIUM)
                                                .child(field.label),
                                        )
                                        .child(
                                            styles::hint().text_xs().truncate().child(field.kind),
                                        ),
                                )
                                .child(styles::hint().text_xs().child("Required"))
                                .child(required(field)),
                        )
                        .debug_selector(move || field.label.to_owned())
                }),
        );
    }
    let mut view = styles::stack()
        .id(id)
        .debug_selector(|| "drag-movement".to_owned())
        .child(
            styles::row()
                .justify_between()
                .child(
                    div()
                        .id("booking-heading")
                        .role(Role::Heading)
                        .aria_label("Booking Request")
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Booking Request"),
                )
                .child(styles::hint().child(format!("{} fields", order.len()))),
        )
        .child(list);
    if let Some(drag) = drag.as_ref() {
        view = drag.binding.keyboard(view.child(drag.binding.listener()));
    }
    Scope::current().with(instance.clone()).wrap(view)
}
