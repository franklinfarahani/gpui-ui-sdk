use crate::shared::styles;
use gpui::{
    App, Context, Entity, FocusHandle, PathBuilder, Render, Window, canvas, div, point, prelude::*,
    px,
};
use gpui_ui_sdk::{
    button::Button,
    canvas::{Connect, ConnectOptions, ConnectRole, create_connect},
    direct_manipulation::Point,
    direct_manipulation::{PartBounds, Pointer, Rect},
};
use std::{cell::RefCell, rc::Rc};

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
                port("prompt", "Prompt", 8., 80., true),
                port("answer", "Answer", 210., 20., false),
                port("summary", "Summary", 210., 142., false),
            ],
            Self::Automation => vec![
                port("order-out", "New order", 125., 21., true),
                port("receipt-in", "Send receipt input", 38., 102., false),
                port("stock-in", "Update stock input", 232., 102., false),
                port("receipt-out", "Send receipt output", 38., 137., true),
                port("stock-out", "Update stock output", 232., 137., true),
                port("review-in", "Ask for review", 38., 214., false),
                port("team-in", "Notify team", 232., 214., false),
            ],
            Self::Patch => {
                let mut ports = vec![
                    port("mic", "Mic", 14., 22., true),
                    port("guitar", "Guitar", 14., 78., true),
                    port("synth", "Synth", 14., 134., true),
                ];
                ports.extend(
                    ["1", "2", "3", "4"]
                        .into_iter()
                        .enumerate()
                        .map(|(index, label)| {
                            port(label, label, 218., 16. + 56. * index as f32, false)
                        }),
                );
                ports
            }
            Self::Schema => vec![
                port("orders.customer_id", "orders.customer_id", 8., 63., true),
                port("orders.product_id", "orders.product_id", 8., 108., true),
                port("orders.quantity", "orders.quantity", 8., 153., true),
                port("customers.id", "customers.id", 210., 33., false),
                port("products.id", "products.id", 210., 132., false),
            ],
            Self::Match => vec![
                port("brisk", "Brisk", 12., 12., true),
                port("candid", "Candid", 12., 68., true),
                port("frugal", "Frugal", 12., 124., true),
                port("serene", "Serene", 12., 180., true),
                port("meaning-frugal", "Careful with money", 202., 12., false),
                port("meaning-serene", "Calm and peaceful", 202., 68., false),
                port("meaning-candid", "Honest and direct", 202., 124., false),
                port(
                    "meaning-brisk",
                    "Quick and full of energy",
                    202.,
                    180.,
                    false,
                ),
            ],
        }
    }

    fn can_connect(self, from: &str, to: &str, ports: &[Port]) -> bool {
        let direction = |key| {
            ports
                .iter()
                .find(|port| port.key == key)
                .map(|port| port.output)
        };
        match (direction(from), direction(to)) {
            (Some(a), Some(b)) if self == Self::Match => a != b,
            (Some(true), Some(false)) if self == Self::Schema => {
                matches!(from, "orders.customer_id" | "orders.product_id")
            }
            (Some(true), Some(false)) if self == Self::Automation => {
                from.split('-').next() != to.split('-').next()
                    && !matches!(
                        (from, to),
                        ("receipt-out" | "stock-out", "receipt-in" | "stock-in")
                    )
            }
            (Some(true), Some(false)) => true,
            _ => false,
        }
    }
}

type Links = Vec<(String, String)>;

struct Network {
    kind: Example,
    ports: Vec<Port>,
    links: Rc<RefCell<Links>>,
    bounds: Rc<RefCell<Vec<PartBounds>>>,
    status: Rc<RefCell<String>>,
    connect: Connect,
    focus: Vec<FocusHandle>,
    result: Option<String>,
}

impl Network {
    fn remove(&mut self, key: &str) {
        self.links
            .borrow_mut()
            .retain(|(a, b)| a != key && b != key);
        self.status.replace(format!("Unplugged {key}"));
    }

    fn key(&mut self, key: &str, event: &gpui::KeyDownEvent) -> bool {
        let stroke = &event.keystroke;
        let ports = self.bounds.borrow();
        if self.connect.active() {
            return self.connect.key_down(stroke, &ports) && stroke.key != "tab";
        }
        if stroke.key == "delete" {
            drop(ports);
            self.remove(key);
            return true;
        }
        let begin = if self.kind == Example::Flow {
            stroke.key == "c"
        } else {
            matches!(stroke.key.as_str(), "enter" | "space")
        };
        begin && self.connect.start(key, &ports)
    }
}

fn coordinates(point: Point) -> gpui::Point<gpui::Pixels> {
    gpui::point(px(point.x as f32), px(point.y as f32))
}

impl Render for Network {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let bounds = self.bounds.clone();
        let links = self.links.borrow().clone();
        let draft = self.connect.draft().cloned();
        let mut frame = div()
            .id("connect-frame")
            .debug_selector(|| "connect-frame".to_owned())
            .role(gpui::Role::Group)
            .aria_label(self.kind.label())
            .relative()
            .w_full()
            .h(px(258.))
            .rounded_md()
            .border_1()
            .border_color(colors.line)
            .child(
                canvas(
                    |_, _, _| (),
                    move |_, (), window, _| {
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
                            let middle = (a.x + b.x) / 2.;
                            line.line_to(point(middle, a.y));
                            line.line_to(point(middle, b.y));
                            line.line_to(b);
                            if let Ok(path) = line.build() {
                                window.paint_path(path, color);
                            }
                        };
                        for (from, to) in links {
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
            )
            .on_mouse_move(cx.listener(|this, event: &gpui::MouseMoveEvent, _, cx| {
                if this.connect.active() {
                    this.connect.pointer_move(Pointer::from(event));
                    cx.notify();
                }
            }))
            .on_mouse_up(
                gpui::MouseButton::Left,
                cx.listener(|this, event: &gpui::MouseUpEvent, _, cx| {
                    this.connect.pointer_move(Pointer::from(event));
                    this.connect.pointer_up(Pointer::from(event));
                    cx.notify();
                }),
            )
            .on_mouse_up_out(
                gpui::MouseButton::Left,
                cx.listener(|this, event: &gpui::MouseUpEvent, _, cx| {
                    this.connect.pointer_up(Pointer::from(event));
                    cx.notify();
                }),
            );
        for (index, port) in self.ports.iter().copied().enumerate() {
            let handle = self.focus[index].clone();
            let bounds = self.bounds.clone();
            let marked = matches!(
                self.connect.role(port.key),
                Some(ConnectRole::Source | ConnectRole::Target)
            );
            let active = self.connect.role(port.key) == Some(ConnectRole::Candidate);
            frame = frame.child(
                div()
                    .id(port.key)
                    .debug_selector(move || format!("connect-{}", port.key))
                    .role(gpui::Role::Button)
                    .aria_label(port.label)
                    .aria_selected(marked)
                    .track_focus(&handle)
                    .tab_stop(true)
                    .absolute()
                    .left(px(port.x))
                    .top(px(port.y))
                    .w(px(147.))
                    .h(px(34.))
                    .rounded_md()
                    .border_1()
                    .border_color(if active { colors.muted } else { colors.line })
                    .bg(if marked { colors.line } else { colors.paper })
                    .flex()
                    .items_center()
                    .px_1()
                    .text_xs()
                    .child(port.label)
                    .child(
                        canvas(
                            move |area, _, _| {
                                let mut bounds = bounds.borrow_mut();
                                bounds[index].rect = Rect {
                                    left: f64::from(area.left()),
                                    top: f64::from(area.top()),
                                    right: f64::from(area.right()),
                                    bottom: f64::from(area.bottom()),
                                };
                            },
                            |_, (), _, _| {},
                        )
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full(),
                    )
                    .on_mouse_down(
                        gpui::MouseButton::Left,
                        cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                            handle.focus(window, cx);
                            if port.output || this.kind == Example::Match {
                                this.connect.pointer_down(
                                    Pointer::from(event),
                                    port.key,
                                    &this.bounds.borrow(),
                                );
                                cx.notify();
                            }
                        }),
                    )
                    .on_key_down(cx.listener(move |this, event, window, cx| {
                        if this.key(port.key, event) {
                            window.prevent_default();
                            cx.stop_propagation();
                            cx.notify();
                        } else if event.keystroke.key == "tab" {
                            cx.notify();
                        }
                    })),
            );
        }
        let mut shell = styles::stack().child(self.kind.label()).child(frame);
        if matches!(self.kind, Example::Automation | Example::Schema) {
            shell = shell.child(styles::row().flex_wrap().children(
                self.links.borrow().iter().map(|(source, target)| {
                    let key = target.clone();
                    let edit = cx.weak_entity();
                    let label = format!("Unplug {source} → {target}");
                    styles::button(Button::new(), false)
                        .aria_label(label.clone())
                        .child(label)
                        .on_click(move |_, _, cx| {
                            let _ = edit.update(cx, |this, cx| {
                                this.remove(&key);
                                cx.notify();
                            });
                        })
                }),
            ));
        }
        if self.kind == Example::Match {
            shell = shell.child(
                styles::button(Button::new(), false)
                    .aria_label("Check Answers")
                    .child("Check Answers")
                    .on_click(cx.listener(|this, _, _, cx| {
                        let links = this.links.borrow();
                        let correct = links
                            .iter()
                            .filter(|(word, meaning)| {
                                meaning.strip_prefix("meaning-") == Some(word)
                            })
                            .count();
                        this.result = Some(format!("{correct} of 4 correct"));
                        cx.notify();
                    })),
            );
        }
        let status = self
            .result
            .clone()
            .unwrap_or_else(|| self.status.borrow().clone());
        shell.child(
            div()
                .id("connect-status")
                .role(gpui::Role::Status)
                .aria_label(status.clone())
                .child(status),
        )
    }
}

pub(crate) fn open(kind: Example, window: &mut Window, cx: &mut App) -> Entity<impl Render> {
    window.use_state(cx, |_, cx| {
        let ports = kind.ports();
        let policy = ports.clone();
        let labels = ports.clone();
        let state = Rc::new(RefCell::new(Links::new()));
        let links = state.clone();
        let status = Rc::new(RefCell::new(String::new()));
        let announce = status.clone();
        let connect = create_connect(ConnectOptions {
            can_connect: Some(Box::new(move |from, to| {
                kind.can_connect(from, to, &policy)
            })),
            label: Some(Box::new(move |key| {
                labels
                    .iter()
                    .find(|port| port.key == key)
                    .map_or_else(|| key.to_owned(), |port| port.label.to_owned())
            })),
            radius: (kind == Example::Patch).then(|| Box::new(|| 44.) as Box<dyn Fn() -> f64>),
            announce: Some(Box::new(move |message, _| {
                announce.replace(message);
            })),
            connect: Some(Box::new(move |from, to, _| {
                let (from, to) = if from.starts_with("meaning-") {
                    (to, from)
                } else {
                    (from, to)
                };
                let mut links = links.borrow_mut();
                if let Some(index) = links.iter().position(|(a, b)| a == from && b == to) {
                    if kind == Example::Patch {
                        links.remove(index);
                        return true;
                    }
                    return false;
                }
                if matches!(kind, Example::Match | Example::Patch) {
                    links.retain(|(a, b)| a != from && b != to);
                }
                links.push((from.to_owned(), to.to_owned()));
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
        Network {
            kind,
            bounds: Rc::new(RefCell::new(bounds)),
            links: state,
            status,
            connect,
            focus: ports
                .iter()
                .map(|_| cx.focus_handle().tab_stop(true))
                .collect(),
            ports,
            result: None,
        }
    })
}
