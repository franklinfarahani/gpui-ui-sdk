use crate::shared::styles;
use gpui::{
    App, Context, Entity, FocusHandle, PathBuilder, Render, Window, canvas, div, point, prelude::*,
    px, relative,
};
use gpui_ui_sdk::{
    button::Button,
    canvas::{
        Connect, ConnectMessage, ConnectOptions, ConnectRole, connect_message, create_connect,
    },
    direct_manipulation::{AnnouncementPriority, PartBounds, Point, Pointer, Rect, ResizeBox},
    focus::{SpatialRect, nearest_in_direction},
    kernel::InputEvent,
    platform::{AnnounceOptions, AnnouncePriority, announce, prepare_announcements},
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Example {
    Flow,
    Automation,
    Patch,
    Schema,
    Match,
}

#[derive(Clone, Copy)]
struct Port {
    key: &'static str,
    label: &'static str,
    x: f32,
    y: f32,
    output: bool,
}

fn port(key: &'static str, label: &'static str, x: f32, y: f32, output: bool) -> Port {
    Port {
        key,
        label,
        x,
        y,
        output,
    }
}

impl Example {
    fn label(self) -> &'static str {
        match self {
            Self::Flow => "Flow",
            Self::Automation => "Automation",
            Self::Patch => "Patch bay",
            Self::Schema => "Schema designer",
            Self::Match => "Matching quiz",
        }
    }

    fn ports(self) -> Vec<Port> {
        match self {
            Self::Flow => vec![
                port("prompt", "Prompt", 8. / 288., 70., true),
                port("answer", "Answer", 176. / 288., 16., false),
                port("summary", "Summary", 176. / 288., 124., false),
            ],
            Self::Automation => vec![
                port("order-out", "New order", 0.32, 20., true),
                port("receipt-in", "Send receipt", 0.04, 108., false),
                port("stock-in", "Update stock", 0.57, 108., false),
                port("receipt-out", "Send receipt", 0.04, 142., true),
                port("stock-out", "Update stock", 0.57, 142., true),
                port("review-in", "Ask for review", 0.04, 210., false),
                port("team-in", "Notify team", 0.57, 210., false),
                port("review-out", "Ask for review", 0.04, 244., true),
                port("team-out", "Notify team", 0.57, 244., true),
            ],
            Self::Patch => vec![
                port("mic", "Mic", 0., 4., true),
                port("guitar", "Guitar", 0., 52., true),
                port("synth", "Synth", 0., 100., true),
                port("1", "Channel 1", 184. / 288., 4., false),
                port("2", "Channel 2", 184. / 288., 52., false),
                port("3", "Channel 3", 184. / 288., 100., false),
            ],
            Self::Schema => vec![
                port("orders.id", "id in orders", 0.02, 84., false),
                port(
                    "orders.customer_id",
                    "customer_id in orders",
                    0.02,
                    112.,
                    true,
                ),
                port(
                    "orders.product_id",
                    "product_id in orders",
                    0.02,
                    140.,
                    true,
                ),
                port("orders.quantity", "quantity in orders", 0.02, 168., true),
                port("orders.placed_at", "placed_at in orders", 0.02, 196., true),
                port("customers.id", "id in customers", 0.60, 38., false),
                port("customers.name", "name in customers", 0.60, 66., true),
                port("customers.email", "email in customers", 0.60, 94., true),
                port("products.id", "id in products", 0.60, 182., false),
                port("products.title", "title in products", 0.60, 210., true),
                port("products.price", "price in products", 0.60, 238., true),
            ],
            Self::Match => vec![
                port("brisk", "Brisk", 0.02, 12., true),
                port("candid", "Candid", 0.02, 68., true),
                port("frugal", "Frugal", 0.02, 124., true),
                port("serene", "Serene", 0.02, 180., true),
                port("meaning-frugal", "Careful with money", 0.51, 12., false),
                port("meaning-serene", "Calm and peaceful", 0.51, 68., false),
                port("meaning-candid", "Honest and direct", 0.51, 124., false),
                port(
                    "meaning-brisk",
                    "Quick and full of energy",
                    0.51,
                    180.,
                    false,
                ),
            ],
        }
    }

    fn normalize(self, from: &str, to: &str) -> (String, String) {
        if (self == Self::Match && from.starts_with("meaning-"))
            || (self == Self::Schema && from.ends_with(".id"))
        {
            (to.to_owned(), from.to_owned())
        } else {
            (from.to_owned(), to.to_owned())
        }
    }

    fn can_connect(self, from: &str, to: &str, ports: &[Port], links: &[(String, String)]) -> bool {
        let direction = |key| {
            ports
                .iter()
                .find(|port| port.key == key)
                .map(|port| port.output)
        };
        let (Some(output), Some(target_output)) = (direction(from), direction(to)) else {
            return false;
        };
        let pair = self.normalize(from, to);
        match self {
            Self::Match => output != target_output && !links.contains(&pair),
            Self::Schema => {
                let (column, primary) = (&pair.0, &pair.1);
                matches!(column.as_str(), "orders.customer_id" | "orders.product_id")
                    && matches!(primary.as_str(), "customers.id" | "products.id")
                    && !links.contains(&pair)
            }
            Self::Automation => {
                let mut ancestor = from;
                while let Some((parent, _)) = links
                    .iter()
                    .find(|(_, child)| child.strip_suffix("-in") == ancestor.strip_suffix("-out"))
                {
                    if parent.strip_suffix("-out") == to.strip_suffix("-in") {
                        return false;
                    }
                    ancestor = parent;
                }
                output
                    && !target_output
                    && from.strip_suffix("-out") != to.strip_suffix("-in")
                    && !links.contains(&pair)
            }
            Self::Flow => output && !target_output && !links.contains(&pair),
            Self::Patch => output && !target_output,
        }
    }

    fn starts_from(self, port: Port) -> bool {
        port.output || matches!(self, Self::Match | Self::Schema)
    }

    fn port_on_right(self, port: Port) -> bool {
        match self {
            Self::Automation => false,
            Self::Schema => port.x < 0.5,
            _ => port.output,
        }
    }

    fn roving(self) -> bool {
        matches!(self, Self::Automation | Self::Schema | Self::Match)
    }

    fn height(self) -> f32 {
        match self {
            Self::Automation => 320.,
            Self::Schema => 288.,
            Self::Match => 230.,
            Self::Flow => 180.,
            Self::Patch => 144.,
        }
    }
}

type Links = Vec<(String, String)>;

struct Network {
    kind: Example,
    ports: Vec<Port>,
    links: Rc<RefCell<Links>>,
    bounds: Rc<RefCell<Vec<PartBounds>>>,
    board: Rc<Cell<ResizeBox>>,
    announcements: Rc<RefCell<Vec<(String, AnnouncePriority)>>>,
    connect: Connect,
    dragging: bool,
    focus: Vec<FocusHandle>,
    checked: Rc<RefCell<bool>>,
    tab_stop: usize,
    _subscriptions: Vec<gpui::Subscription>,
}

impl Network {
    fn remove(&mut self, key: &str) {
        let mut links = self.links.borrow_mut();
        let count = links.len();
        links.retain(|(from, to)| match self.kind {
            Example::Automation => to != key,
            Example::Schema => from != key,
            Example::Match => from != key && to != key,
            _ => true,
        });
        if links.len() != count {
            *self.checked.borrow_mut() = false;
            if let Some(port) = self.ports.iter().find(|port| port.key == key) {
                let text = match self.kind {
                    Example::Automation => format!("{} is unplugged.", port.label),
                    Example::Schema => {
                        format!("{} no longer references another table.", port.label)
                    }
                    _ => return,
                };
                self.announcements
                    .borrow_mut()
                    .push((text, AnnouncePriority::Polite));
            }
        }
    }

    fn cancel(&mut self) {
        self.dragging = false;
        self.connect.cancel();
    }

    fn command(&mut self, from: &str, to: &str) {
        let bounds = self.bounds.borrow();
        if self.connect.start(from, &bounds) {
            self.connect.target(Some(to), &bounds);
            self.connect.commit(None);
        }
    }

    fn key(
        &mut self,
        index: usize,
        port: Port,
        event: &gpui::KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let stroke = &event.keystroke;
        if self.dragging && stroke.key == "escape" {
            self.cancel();
            return true;
        }
        let ports = self.bounds.borrow();
        if self.connect.active() {
            let handled = self.connect.key_down(event, &ports);
            if matches!(stroke.key.as_str(), "escape" | "tab") {
                self.dragging = false;
            }
            if stroke.key == "tab" {
                return false;
            }
            if handled {
                return true;
            }
        }
        if matches!(stroke.key.as_str(), "delete" | "backspace")
            && matches!(
                self.kind,
                Example::Automation | Example::Schema | Example::Match
            )
        {
            drop(ports);
            let input;
            let key = if self.kind == Example::Automation {
                input = format!("{}-in", port.key.split('-').next().unwrap_or(port.key));
                &input
            } else {
                port.key
            };
            self.remove(key);
            return true;
        }
        if self.kind.roving()
            && !stroke.modifiers.control
            && !stroke.modifiers.platform
            && !stroke.modifiers.alt
            && !stroke.modifiers.shift
        {
            let direction = match stroke.key.as_str() {
                "left" => Some([-1., 0.]),
                "right" => Some([1., 0.]),
                "up" => Some([0., -1.]),
                "down" => Some([0., 1.]),
                _ => None,
            };
            if let Some(direction) = direction {
                let items = self
                    .ports
                    .iter()
                    .enumerate()
                    .filter(|(_, port)| {
                        self.kind != Example::Automation || !port.output || port.key == "order-out"
                    })
                    .map(|(index, _)| index);
                let rect = |index: usize| {
                    let Rect {
                        left,
                        top,
                        right,
                        bottom,
                    } = ports[index].rect;
                    SpatialRect {
                        left,
                        top,
                        right,
                        bottom,
                    }
                };
                if let Some(next) = nearest_in_direction(
                    rect(index),
                    items
                        .filter(|&next| next != index)
                        .map(|next| (next, rect(next))),
                    direction,
                ) {
                    self.focus[next].focus(window, cx);
                }
                return true;
            }
        }
        let begin = match self.kind {
            Example::Flow => {
                stroke.key.eq_ignore_ascii_case("c")
                    && !stroke.modifiers.control
                    && !stroke.modifiers.platform
            }
            Example::Patch => stroke.key == "enter",
            _ => matches!(stroke.key.as_str(), "enter" | "space"),
        };
        let source;
        let key = if self.kind == Example::Automation {
            source = format!("{}-out", port.key.split('-').next().unwrap_or(port.key));
            &source
        } else if self.kind.starts_from(port) {
            port.key
        } else {
            return false;
        };
        if !begin {
            return false;
        }
        if !self.connect.start(key, &ports) && self.kind == Example::Schema {
            self.announcements.borrow_mut().push((
                format!("No column can relate to {}.", port.label),
                AnnouncePriority::Polite,
            ));
        }
        true
    }
}

fn label(ports: &[Port], key: &str) -> String {
    ports
        .iter()
        .find(|port| port.key == key)
        .map_or_else(|| key.to_owned(), |port| port.label.to_owned())
}

fn anchor(
    kind: Example,
    port: Port,
    index: usize,
    bounds: Rc<RefCell<Vec<PartBounds>>>,
    role: Option<ConnectRole>,
    focus: FocusHandle,
    cx: &mut Context<Network>,
) -> impl IntoElement {
    let colors = styles::colors();
    let marked = matches!(role, Some(ConnectRole::Source | ConnectRole::Target));
    let mut endpoint = div()
        .absolute()
        .size(px(14.))
        .rounded_full()
        .border_1()
        .border_color(if role.is_some() {
            colors.ink
        } else {
            colors.line
        })
        .bg(if marked { colors.ink } else { colors.paper })
        .debug_selector(move || format!("connect-port-{}", port.key))
        .child(
            canvas(
                move |area, _, _| {
                    bounds.borrow_mut()[index].rect = Rect {
                        left: f64::from(area.left()),
                        top: f64::from(area.top()),
                        right: f64::from(area.right()),
                        bottom: f64::from(area.bottom()),
                    };
                },
                |_, (), _, _| {},
            )
            .absolute()
            .inset_0(),
        );
    endpoint = if kind == Example::Match {
        endpoint
            .inset_0()
            .size_full()
            .border_0()
            .bg(gpui::transparent_black())
    } else if kind == Example::Automation {
        endpoint.left(relative(0.5)).ml(px(-7.))
    } else if kind.port_on_right(port) {
        endpoint.right(px(-7.)).top(relative(0.5)).mt(px(-7.))
    } else {
        endpoint.left(px(-7.)).top(relative(0.5)).mt(px(-7.))
    };
    if kind == Example::Automation {
        endpoint = if port.output {
            endpoint.bottom(px(-7.))
        } else {
            endpoint.top(px(-7.))
        };
    }
    endpoint.id(("anchor", index)).on_mouse_down(
        gpui::MouseButton::Left,
        cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
            focus.focus(window, cx);
            let mut pointer = Pointer::from(event);
            pointer.prevented = window.default_prevented();
            if kind.starts_from(port)
                && this
                    .connect
                    .pointer_down(pointer, port.key, &this.bounds.borrow())
            {
                this.dragging = true;
                window.prevent_default();
            }
            cx.notify();
            cx.stop_propagation();
        }),
    )
}

fn coordinates(point: Point) -> gpui::Point<gpui::Pixels> {
    gpui::point(px(point.x as f32), px(point.y as f32))
}

impl Render for Network {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let bounds = self.bounds.clone();
        let links = self.links.borrow().clone();
        let draft = self.connect.draft().map(|draft| draft.into_owned());
        let links_for_paint = links.clone();
        let kind = self.kind;
        let board = self.board.clone();
        let owner = cx.weak_entity();
        let mut frame = div()
            .id("connect-frame")
            .debug_selector(|| "connect-frame".to_owned())
            .role(gpui::Role::Group)
            .aria_label(self.kind.label())
            .relative()
            .w_full()
            .h(px(self.kind.height()))
            .rounded_md()
            .border_1()
            .border_color(colors.line)
            .child(
                canvas(
                    move |bounds, _, _| {
                        board.set(ResizeBox {
                            x: f64::from(bounds.origin.x),
                            y: f64::from(bounds.origin.y),
                            width: f64::from(bounds.size.width),
                            height: f64::from(bounds.size.height),
                        });
                    },
                    move |board, (), window, _| {
                        let moving = owner.clone();
                        let releasing = owner.clone();
                        window.on_mouse_event(move |event: &gpui::MouseMoveEvent, phase, _, cx| {
                            if phase.capture() {
                                let _ = moving.update(cx, |this, cx| {
                                    if this.dragging {
                                        let pointer = Pointer::from(event);
                                        if event.pressed_button == Some(gpui::MouseButton::Left) {
                                            this.connect.pointer_move(pointer);
                                        } else if event.pressed_button.is_none() {
                                            this.dragging = false;
                                            this.connect.pointer_up(
                                                pointer,
                                                InputEvent::MouseMove(event.clone()),
                                            );
                                        }
                                        cx.notify();
                                    }
                                });
                            }
                        });
                        window.on_mouse_event(move |event: &gpui::MouseUpEvent, phase, _, cx| {
                            if phase.capture() && event.button == gpui::MouseButton::Left {
                                let _ = releasing.update(cx, |this, cx| {
                                    if std::mem::take(&mut this.dragging) {
                                        this.connect.pointer_up(
                                            Pointer::from(event),
                                            InputEvent::MouseUp(event.clone()),
                                        );
                                        cx.notify();
                                    }
                                });
                            }
                        });
                        let bounds = bounds.borrow();
                        let center = |key: &str| {
                            bounds
                                .iter()
                                .find(|port| port.key == key)
                                .map(|port| port.rect.center())
                        };
                        let mut line = |source: Point, target: Point, color| {
                            let mut line = PathBuilder::stroke(px(2.));
                            let a = coordinates(source);
                            let b = coordinates(target);
                            line.move_to(a);
                            let vertical = kind == Example::Automation;
                            let (control_a, control_b) = if vertical {
                                let bend = px(((target.y - source.y).abs() / 2.).max(24.) as f32);
                                (point(a.x, a.y + bend), point(b.x, b.y - bend))
                            } else {
                                let bend = px(((target.x - source.x).hypot(target.y - source.y)
                                    / 2.)
                                    .max(30.) as f32);
                                let bend = if target.x >= source.x { bend } else { -bend };
                                (point(a.x + bend, a.y), point(b.x - bend, b.y))
                            };
                            line.cubic_bezier_to(b, control_a, control_b);
                            if let Ok(path) = line.build() {
                                window.with_content_mask(
                                    Some(gpui::ContentMask { bounds: board }),
                                    |window| window.paint_path(path, color),
                                );
                            }
                        };
                        for (from, to) in links_for_paint {
                            if let (Some(from), Some(to)) = (center(&from), center(&to)) {
                                line(from, to, colors.muted);
                            }
                        }
                        if let Some(draft) = draft
                            && let Some(from) = center(&draft.from)
                        {
                            line(
                                from,
                                Point {
                                    x: draft.x,
                                    y: draft.y,
                                },
                                colors.ink,
                            );
                        }
                    },
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            );
        for (index, port) in self.ports.iter().copied().enumerate() {
            if kind == Example::Automation && port.output && port.key != "order-out" {
                continue;
            }
            let handle = self.focus[index]
                .clone()
                .tab_stop(!kind.roving() || index == self.tab_stop);
            let bounds = self.bounds.clone();
            let other = (kind == Example::Automation && !port.output)
                .then(|| {
                    let key = port.key.replace("-in", "-out");
                    self.ports
                        .iter()
                        .copied()
                        .enumerate()
                        .find(|(_, port)| port.key == key)
                })
                .flatten();
            let role = self.connect.role(port.key);
            let other_role = other.and_then(|(_, other)| self.connect.role(other.key));
            let marked = [role, other_role]
                .into_iter()
                .flatten()
                .any(|role| matches!(role, ConnectRole::Source | ConnectRole::Target));
            let active = [role, other_role].contains(&Some(ConnectRole::Candidate));
            let partners = links
                .iter()
                .filter_map(|(from, to)| {
                    if from == port.key {
                        Some(label(&self.ports, to))
                    } else if to == port.key {
                        Some(label(&self.ports, from))
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>()
                .join(", ");
            let description = match (kind, partners.is_empty()) {
                (Example::Automation, _) => {
                    let state = if port.key == "order-out" {
                        "Starts the automation.".to_owned()
                    } else if partners.is_empty() {
                        "Not connected.".to_owned()
                    } else {
                        format!("Runs after {partners}.")
                    };
                    let outgoing_key = other.map_or(port.key, |(_, other)| other.key);
                    let outgoing = links
                        .iter()
                        .filter(|(from, _)| from == outgoing_key)
                        .map(|(_, to)| label(&self.ports, to))
                        .collect::<Vec<_>>();
                    let next = if outgoing.is_empty() {
                        String::new()
                    } else {
                        format!(" Next: {}.", outgoing.join(", "))
                    };
                    format!("{state}{next} Enter connects it to a next step.")
                }
                (Example::Match, true) => "Not matched.".to_owned(),
                (Example::Match, false) => format!("Matched with {partners}."),
                (Example::Patch, false) if port.output => format!("Into {partners}."),
                (_, false) => format!("Connected to {partners}."),
                _ => String::new(),
            };
            let focused = handle.is_focused(window);
            let width = match (kind, port.output) {
                (Example::Flow, _) => 112. / 288.,
                (Example::Match, true) => 0.34,
                (Example::Match, false) => 0.47,
                (Example::Schema, _) if port.x < 0.5 => 0.42,
                (Example::Schema, _) => 0.38,
                _ => 0.36,
            };
            let text = if kind == Example::Schema {
                let (_, column) = port.key.split_once('.').unwrap_or(("", port.key));
                let data_type = match column {
                    "quantity" => "int",
                    "placed_at" => "date",
                    "name" | "title" | "email" => "text",
                    "price" => "decimal",
                    _ => "uuid",
                };
                format!("{column}   {data_type}")
            } else {
                port.label.to_owned()
            };
            frame = frame.child(
                div()
                    .id(port.key)
                    .debug_selector(move || format!("connect-{}", port.key))
                    .role(gpui::Role::Button)
                    .aria_label(port.label)
                    .aria_description(description)
                    .track_focus(&handle)
                    .absolute()
                    .left(relative(port.x))
                    .top(px(port.y))
                    .w(relative(width))
                    .h(px(match self.kind {
                        Example::Automation => 60.,
                        Example::Flow => 40.,
                        Example::Match => 44.,
                        Example::Schema => 28.,
                        _ => 34.,
                    }))
                    .rounded_md()
                    .border_1()
                    .border_color(if focused || marked {
                        colors.ink
                    } else if active {
                        colors.muted
                    } else {
                        colors.line
                    })
                    .bg(if marked { colors.line } else { colors.paper })
                    .flex()
                    .items_center()
                    .px_2()
                    .text_xs()
                    .when(kind == Example::Schema, |tag| {
                        tag.text_size(px(10.)).whitespace_nowrap()
                    })
                    .child(text)
                    .child(anchor(
                        kind,
                        port,
                        index,
                        bounds.clone(),
                        role,
                        handle.clone(),
                        cx,
                    ))
                    .children(other.map(|(index, port)| {
                        anchor(kind, port, index, bounds, other_role, handle.clone(), cx)
                    }))
                    .on_mouse_down(
                        gpui::MouseButton::Left,
                        cx.listener(move |_, _: &gpui::MouseDownEvent, window, cx| {
                            handle.focus(window, cx);
                            cx.notify();
                        }),
                    )
                    .on_key_down(cx.listener(move |this, event, window, cx| {
                        if this.key(index, port, event, window, cx) {
                            window.prevent_default();
                            cx.stop_propagation();
                            cx.notify();
                        } else if event.keystroke.key == "tab" {
                            cx.notify();
                        }
                    })),
            );
        }
        if kind == Example::Schema {
            for (label, x, y, width) in [
                ("orders", 0.02, 56., 0.42),
                ("customers", 0.60, 10., 0.38),
                ("products", 0.60, 154., 0.38),
            ] {
                frame = frame.child(
                    div()
                        .absolute()
                        .left(relative(x))
                        .top(px(y))
                        .w(relative(width))
                        .h(px(28.))
                        .px_1()
                        .flex()
                        .items_center()
                        .text_xs()
                        .bg(colors.line)
                        .child(label),
                );
            }
        }
        let mut shell = styles::stack();
        if kind == Example::Patch {
            shell = shell.child(
                styles::row()
                    .child(
                        styles::button(Button::new(), false)
                            .child("Synth into 3")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.command("synth", "3");
                                cx.notify();
                            })),
                    )
                    .child(
                        styles::button(Button::new(), false)
                            .child("Cancel")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.cancel();
                                cx.notify();
                            })),
                    ),
            );
        }
        if kind == Example::Match {
            shell = shell.child(
                styles::row()
                    .flex_wrap()
                    .child(
                        styles::button(Button::new().disabled(links.is_empty()), false)
                            .child("Check Answers")
                            .on_click(cx.listener(|this, _, _, cx| {
                                *this.checked.borrow_mut() = true;
                                cx.notify();
                            })),
                    )
                    .child(styles::button(Button::new(), false).child("Hint").on_click(
                        cx.listener(|this, _, _, cx| {
                            let word =
                                ["brisk", "candid", "frugal", "serene"]
                                    .into_iter()
                                    .find(|word| {
                                        !this.links.borrow().contains(&(
                                            word.to_string(),
                                            format!("meaning-{word}"),
                                        ))
                                    });
                            if let Some(word) = word {
                                this.command(word, &format!("meaning-{word}"));
                                cx.notify();
                            }
                        }),
                    ))
                    .child(
                        styles::button(Button::new(), false)
                            .child("Start over")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.cancel();
                                this.links.borrow_mut().clear();
                                *this.checked.borrow_mut() = false;
                                cx.notify();
                            })),
                    ),
            );
        }
        if matches!(kind, Example::Automation | Example::Schema) {
            frame = frame.children(links.iter().filter_map(|(source, target)| {
                let from = self.ports.iter().find(|port| port.key == source)?;
                let to = self.ports.iter().find(|port| port.key == target)?;
                let (x, y, key) = if kind == Example::Automation {
                    let from_y = if from.key == "order-out" {
                        from.y + 60.
                    } else {
                        from.y + 26.
                    };
                    ((from.x + to.x) / 2. + 0.18, (from_y + to.y) / 2., to.key)
                } else {
                    (
                        (from.x + 0.42 + to.x) / 2.,
                        (from.y + to.y) / 2. + 14.,
                        from.key,
                    )
                };
                let edit = cx.weak_entity();
                let name = format!("Remove {} → {}", from.label, to.label);
                Some(
                    div()
                        .absolute()
                        .left(relative(x))
                        .top(px(y))
                        .ml(px(-11.))
                        .mt(px(-11.))
                        .child(
                            styles::button(Button::new(), false)
                                .w(px(22.))
                                .h(px(22.))
                                .px_0()
                                .aria_label(name)
                                .child("×")
                                .on_click(move |_, window, cx| {
                                    let _ = edit.update(cx, |this, cx| {
                                        this.remove(key);
                                        if let Some(index) =
                                            this.ports.iter().position(|port| port.key == key)
                                        {
                                            this.focus[index].focus(window, cx);
                                        }
                                        cx.notify();
                                    });
                                }),
                        ),
                )
            }));
        }
        shell = shell.child(frame);
        if kind == Example::Match {
            let result = if *self.checked.borrow() {
                let correct = links
                    .iter()
                    .filter(|(word, meaning)| meaning.strip_prefix("meaning-") == Some(word))
                    .count();
                format!("{correct} of 4 right.")
            } else {
                format!("{} of 4 matched.", links.len())
            };
            shell = shell.child(
                div()
                    .id("match-result")
                    .role(gpui::Role::Status)
                    .child(result),
            );
        }
        for (text, priority) in self.announcements.take() {
            announce(
                text,
                AnnounceOptions {
                    priority,
                    window: Some(window.window_handle()),
                },
                cx,
            );
        }
        shell.child(prepare_announcements(window, cx))
    }
}

pub(crate) fn open(kind: Example, window: &mut Window, cx: &mut App) -> Entity<impl Render> {
    window.use_state(cx, |window, cx| {
        let ports = kind.ports();
        let policy = ports.clone();
        let labels = ports.clone();
        let initial = match kind {
            Example::Automation => vec![("order-out", "receipt-in"), ("receipt-out", "review-in")],
            Example::Schema => vec![("orders.customer_id", "customers.id")],
            _ => vec![],
        };
        let state = Rc::new(RefCell::new(
            initial
                .into_iter()
                .map(|(from, to)| (from.to_owned(), to.to_owned()))
                .collect::<Links>(),
        ));
        let links = state.clone();
        let policy_links = state.clone();
        let checked = Rc::new(RefCell::new(false));
        let reset_checked = checked.clone();
        let announcements = Rc::new(RefCell::new(Vec::new()));
        let pending = announcements.clone();
        let board = Rc::new(Cell::new(ResizeBox::default()));
        let radius_board = board.clone();
        let point_board = board.clone();
        let connect = create_connect(ConnectOptions {
            can_connect: Some(Box::new(move |from, to| {
                kind.can_connect(from, to, &policy, &policy_links.borrow())
            })),
            label: Some(Box::new(move |key| label(&labels, key))),
            point: matches!(kind, Example::Automation | Example::Schema | Example::Match).then(
                || {
                    Box::new(move |point: Point| {
                        let board = point_board.get();
                        Point {
                            x: point.x.clamp(board.x, board.x + board.width),
                            y: point.y.clamp(board.y, board.y + board.height),
                        }
                    }) as Box<dyn Fn(Point) -> Point>
                },
            ),
            radius: match kind {
                Example::Patch => Some(Box::new(|| 48.)),
                Example::Match => Some(Box::new(move || radius_board.get().width / 4.)),
                _ => None,
            },
            announce: Some(Box::new(move |message, priority| {
                let priority = match priority {
                    AnnouncementPriority::Assertive => AnnouncePriority::Assertive,
                    AnnouncementPriority::Polite => AnnouncePriority::Polite,
                };
                pending.borrow_mut().push((message, priority));
            })),
            message: Some(Box::new(move |message, label| match (kind, message) {
                (Example::Match, ConnectMessage::Start(from)) => {
                    let choice = if from.starts_with("meaning-") {
                        "word"
                    } else {
                        "meaning"
                    };
                    format!(
                        "Matching {}. Arrows choose a {choice}, Enter matches, Escape cancels.",
                        label(from)
                    )
                }
                (Example::Patch, ConnectMessage::Connect(from, to)) => {
                    format!("{} into {}.", label(from), label(to))
                }
                (Example::Automation, ConnectMessage::Connect(from, to)) => {
                    format!("{} now runs after {}.", label(to), label(from))
                }
                _ => connect_message(message, label),
            })),
            connect: Some(Box::new(move |from, to, _| {
                let pair = kind.normalize(from, to);
                let mut links = links.borrow_mut();
                if let Some(index) = links.iter().position(|existing| *existing == pair) {
                    if kind == Example::Patch {
                        links.remove(index);
                        return true;
                    }
                    return false;
                }
                links.retain(|(from, to)| match kind {
                    Example::Automation => *to != pair.1,
                    Example::Schema => *from != pair.0,
                    Example::Match => *from != pair.0 && *to != pair.1,
                    _ => true,
                });
                links.push(pair);
                *reset_checked.borrow_mut() = false;
                true
            })),
            ..Default::default()
        });
        let bounds = ports
            .iter()
            .map(|port| PartBounds {
                key: port.key.to_owned(),
                rect: Rect::default(),
            })
            .collect();
        let focus: Vec<_> = ports
            .iter()
            .map(|_| cx.focus_handle().tab_stop(true))
            .collect();
        let mut subscriptions =
            vec![
                cx.observe_window_activation(window, |this: &mut Network, window, cx| {
                    if !window.is_window_active() && (this.dragging || this.connect.active()) {
                        this.cancel();
                        cx.notify();
                    }
                }),
            ];
        subscriptions.extend(focus.iter().map(|handle| {
            cx.on_blur(handle, window, |this: &mut Network, _, cx| {
                if this.connect.draft().is_some_and(|draft| draft.keyboard) {
                    this.cancel();
                    cx.notify();
                }
            })
        }));
        subscriptions.extend(focus.iter().enumerate().map(|(index, handle)| {
            cx.on_focus(handle, window, move |this: &mut Network, _, cx| {
                this.tab_stop = index;
                cx.notify();
            })
        }));
        Network {
            kind,
            bounds: Rc::new(RefCell::new(bounds)),
            board,
            links: state,
            announcements,
            connect,
            dragging: false,
            focus,
            ports,
            checked,
            tab_stop: 0,
            _subscriptions: subscriptions,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drag(view: &mut gpui::VisualTestContext, from: &'static str, to: &'static str, dx: f32) {
        let start = view.debug_bounds(from).unwrap().center();
        let end = view.debug_bounds(to).unwrap().center() + point(px(dx), px(0.));
        let button = gpui::MouseButton::Left;
        let mods = gpui::Modifiers::none();
        view.simulate_mouse_move(start, None, mods);
        view.simulate_mouse_down(start, button, mods);
        view.simulate_mouse_move(end, button, mods);
        view.simulate_mouse_up(end, button, mods);
        view.run_until_parked();
    }

    #[gpui::test]
    fn canvas_flow_drag_then_keyboard_connects_both_targets(cx: &mut gpui::TestAppContext) {
        use crate::tests::{focused, mount, press};
        let view = mount("behaviors/connect", cx);
        drag(view, "connect-port-prompt", "connect-port-answer", 10.);
        assert_eq!(focused(view)["description"], "Connected to Answer.");
        press("c right enter", view);
        assert_eq!(
            focused(view)["description"],
            "Connected to Answer, Summary."
        );
    }

    #[gpui::test]
    fn canvas_flow_clears_the_snap_target_when_drag_leaves_the_board(
        cx: &mut gpui::TestAppContext,
    ) {
        use crate::tests::{focused, mount};
        let view = mount("behaviors/connect", cx);
        let start = view.debug_bounds("connect-port-prompt").unwrap().center();
        let target = view.debug_bounds("connect-port-answer").unwrap().center();
        let frame = view.debug_bounds("connect-frame").unwrap();
        let outside = point(target.x, frame.bottom() + px(50.));
        let button = gpui::MouseButton::Left;
        let mods = gpui::Modifiers::none();
        view.simulate_mouse_move(start, None, mods);
        view.simulate_mouse_down(start, button, mods);
        view.simulate_mouse_move(target, button, mods);
        view.simulate_mouse_move(outside, button, mods);
        view.simulate_mouse_up(outside, button, mods);
        view.run_until_parked();
        assert_ne!(focused(view)["description"], "Connected to Answer.");
        view.simulate_mouse_move(start, None, mods);
        view.simulate_mouse_down(start, button, mods);
        view.simulate_mouse_move(target, button, mods);
        view.simulate_mouse_move(outside, None, mods);
        view.run_until_parked();
        assert_eq!(focused(view)["description"], "Connected to Answer.");
    }

    #[gpui::test]
    fn canvas_patch_snaps_forty_pixels_short_then_unplugs(cx: &mut gpui::TestAppContext) {
        use crate::tests::{focused, mount, nodes};
        let view = mount("behaviors/connect-patch", cx);
        drag(view, "connect-port-mic", "connect-port-2", -40.);
        assert_eq!(focused(view)["description"], "Into Channel 2.");
        view.executor()
            .advance_clock(std::time::Duration::from_millis(110));
        view.run_until_parked();
        assert!(
            nodes("Alert", view)
                .iter()
                .any(|node| node["label"] == "Mic into Channel 2.")
        );
        drag(view, "connect-port-mic", "connect-port-2", -40.);
        assert_ne!(focused(view)["description"], "Into Channel 2.");
    }

    fn link(from: &str, to: &str) -> (String, String) {
        (from.to_owned(), to.to_owned())
    }

    #[test]
    fn automation_cannot_close_an_existing_path_into_a_cycle() {
        let kind = Example::Automation;
        let ports = kind.ports();
        let links = vec![
            link("order-out", "receipt-in"),
            link("receipt-out", "review-in"),
        ];
        assert!(kind.can_connect("order-out", "stock-in", &ports, &links));
        assert!(kind.can_connect("stock-out", "receipt-in", &ports, &links));
        assert!(!kind.can_connect("review-out", "receipt-in", &ports, &links));
        assert!(!kind.can_connect("order-out", "receipt-in", &ports, &links));
    }

    #[test]
    fn schema_accepts_reverse_compatible_relations_and_rejects_duplicates() {
        let kind = Example::Schema;
        let ports = kind.ports();
        let links = vec![link("orders.customer_id", "customers.id")];
        assert!(kind.can_connect("products.id", "orders.product_id", &ports, &links));
        assert!(!kind.can_connect("customers.id", "orders.customer_id", &ports, &links));
        assert!(!kind.can_connect("products.id", "orders.quantity", &ports, &links));
        assert_eq!(
            kind.normalize("products.id", "orders.product_id"),
            link("orders.product_id", "products.id")
        );
    }

    #[test]
    fn patch_and_match_apply_different_duplicate_policies() {
        let patch = Example::Patch;
        let ports = patch.ports();
        assert!(patch.can_connect("mic", "2", &ports, &[link("mic", "2")]));
        assert!(!patch.can_connect("mic", "4", &ports, &[]));

        let quiz = Example::Match;
        let ports = quiz.ports();
        let links = [link("brisk", "meaning-brisk")];
        assert!(quiz.can_connect("meaning-frugal", "frugal", &ports, &links));
        assert!(!quiz.can_connect("meaning-brisk", "brisk", &ports, &links));
    }
}
