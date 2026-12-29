use crate::shared::{log, styles};
use gpui::{
    App, ClipboardItem, Context, Entity, Render, SharedString, Task, Window, div, prelude::*, px,
};
use gpui_ui_sdk::{
    button::Button,
    field::{Field, FieldLabel},
    input::{Input, InputController, Textarea, create_input_controller},
    kernel::{
        ActionDetails, ReasonVocabulary, UndoStack, UndoStackOptions, create_undo_stack, dispatch,
    },
    slider::Slider,
    text::fuzzy_score,
};
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Example {
    Copy,
    Search,
    Autosize,
    FirstEmpty,
    Mute,
    Confirm,
    ConfirmDetails,
    Notice,
    Disclosure,
    Dispatch,
    Volume,
    Seats,
    Filter,
    Timer,
    Undo,
    Notes,
    Source,
    Icon,
}

const ICONS: [(&str, &str); 12] = [
    ("Star", "★"),
    ("Heart", "♥"),
    ("Moon", "☾"),
    ("Sun", "☀"),
    ("Cloud", "☁"),
    ("Check", "✓"),
    ("Flag", "⚑"),
    ("Bell", "♢"),
    ("Music", "♪"),
    ("Home", "⌂"),
    ("Search", "⌕"),
    ("Arrow", "→"),
];

#[derive(Clone, Copy)]
enum Action {
    Main,
    Select(usize),
    Clear,
    Undo,
    Redo,
    Fix,
    Stop,
    ToggleLock,
}

struct Recipe {
    kind: Example,
    active: bool,
    locked: bool,
    status: String,
    value: SharedString,
    selected: Option<usize>,
    hovered: Option<usize>,
    timer: Option<Task<()>>,
    primary: InputController,
    secondary: InputController,
    fields: [SharedString; 2],
    countdown: usize,
    pixels: Vec<bool>,
    paint: UndoStack<Vec<bool>>,
    notes: UndoStack<SharedString>,
    clock: Box<dyn Fn() -> Duration>,
}

impl Recipe {
    fn action(&mut self, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        match (self.kind, action) {
            (Example::Copy, Action::Main) => {
                cx.write_to_clipboard(ClipboardItem::new_string("cargo add gpui-ui-sdk".into()));
                self.active = true;
                self.timer = Some(cx.spawn(async move |view, cx| {
                    cx.background_executor().timer(Duration::from_secs(2)).await;
                    let _ = view.update(cx, |this, cx| {
                        this.active = false;
                        cx.notify();
                    });
                }));
            }
            (Example::Mute | Example::Disclosure | Example::Icon, Action::Main) => {
                self.active = !self.active;
                if self.kind == Example::Icon && self.active {
                    let editor = self.primary.clone();
                    window.on_next_frame(move |window, cx| editor.focus(window, cx));
                }
            }
            (Example::Confirm | Example::ConfirmDetails, Action::Main) if !self.locked => {
                if self.active {
                    self.status = "Confirmed".into();
                    self.active = false;
                    self.timer = None;
                } else {
                    self.active = true;
                    self.status = "Armed".into();
                    self.timer = Some(cx.spawn(async move |view, cx| {
                        cx.background_executor().timer(Duration::from_secs(3)).await;
                        let _ = view.update(cx, |this, cx| {
                            this.active = false;
                            this.status = "Timed out".into();
                            cx.notify();
                        });
                    }));
                }
            }
            (_, Action::ToggleLock) => self.locked = !self.locked,
            (Example::Notice, Action::Main) => {
                self.active = !self.active;
                self.status = if self.active {
                    "Opened"
                } else {
                    "Closed: button"
                }
                .into();
            }
            (Example::FirstEmpty, Action::Main) => {
                if self.fields[0].is_empty() {
                    self.primary.focus(window, cx);
                } else if self.fields[1].is_empty() {
                    self.secondary.focus(window, cx);
                } else {
                    self.status = "All fields are complete".into();
                }
            }
            (Example::Timer, Action::Main) => {
                self.countdown = 10;
                self.timer = Some(cx.spawn(async move |view, cx| {
                    for _ in 0..10 {
                        cx.background_executor().timer(Duration::from_secs(1)).await;
                        let _ = view.update(cx, |this, cx| {
                            this.countdown = this.countdown.saturating_sub(1);
                            cx.notify();
                        });
                    }
                }));
            }
            (Example::Timer, Action::Stop) => {
                self.timer = None;
            }
            (Example::Dispatch, Action::Main) => {
                dispatch(
                    "draft.txt",
                    ReasonVocabulary::trigger_press(None),
                    |name, _| {
                        self.status = format!("Delete requested for {name}");
                        log(self.status.clone());
                    },
                );
            }
            (Example::Seats | Example::Icon, Action::Select(index)) => {
                self.selected = Some(index);
                if self.kind == Example::Icon {
                    self.active = false;
                }
            }
            (Example::Undo, Action::Select(index)) => {
                self.pixels[index] = !self.pixels[index];
                self.paint
                    .record(self.pixels.clone(), None, Some((self.clock)()));
            }
            (Example::Undo, Action::Undo) => {
                if let Some(pixels) = self.paint.undo() {
                    self.pixels = pixels.clone();
                }
            }
            (Example::Undo, Action::Redo) => {
                if let Some(pixels) = self.paint.redo() {
                    self.pixels = pixels.clone();
                }
            }
            (Example::Notes, Action::Undo) => {
                if let Some(text) = self.notes.undo() {
                    self.value = text.clone();
                }
            }
            (Example::Notes, Action::Redo) => {
                if let Some(text) = self.notes.redo() {
                    self.value = text.clone();
                }
            }
            (Example::Notes, Action::Fix) => {
                self.notes.map(|text| text.replace("teh", "the").into());
                self.value = self.value.replace("teh", "the").into();
            }
            (Example::Notes, Action::Clear) => {
                self.value = SharedString::default();
                self.notes.reset(self.value.clone());
            }
            (Example::Search | Example::Filter, Action::Clear) => {
                self.value = SharedString::default()
            }
            _ => {}
        }
        cx.notify();
    }

    fn button(
        &self,
        label: impl Into<SharedString>,
        action: Action,
        pressed: bool,
        cx: &mut Context<Self>,
    ) -> Button {
        let label = label.into();
        styles::button(Button::new(), pressed)
            .aria_label(label.clone())
            .child(label)
            .on_click(cx.listener(move |this, _, window, cx| this.action(action, window, cx)))
    }

    fn input(&self, label: &'static str, cx: &mut Context<Self>) -> Field {
        let write = cx.weak_entity();
        Field::new().child(FieldLabel::new().child(label)).child(
            Input::new()
                .controller(&self.primary)
                .value(self.value.clone())
                .on_value_change(move |value, _, _, cx| {
                    let _ = write.update(cx, |this, cx| {
                        this.value = value.clone();
                        this.hovered = None;
                        cx.notify();
                    });
                }),
        )
    }

    fn icons(&self) -> Vec<usize> {
        let mut scored = ICONS
            .iter()
            .enumerate()
            .map(|(index, (label, _))| (index, fuzzy_score(label, &self.value)))
            .collect::<Vec<_>>();
        scored.retain(|(_, score)| self.value.is_empty() || *score > 0.);
        scored.sort_by(|(_, a), (_, b)| b.total_cmp(a));
        scored.into_iter().map(|(index, _)| index).collect()
    }
}

impl Render for Recipe {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let kind = self.kind;
        let colors = styles::colors();
        let editing = matches!(
            kind,
            Example::Icon | Example::Notice | Example::Undo | Example::Notes
        );
        let mut shell = styles::stack()
            .id("kernel-recipe")
            .debug_selector(|| "kernel-recipe".to_owned());
        if editing {
            shell = shell.capture_key_down(cx.listener(
                move |this, event: &gpui::KeyDownEvent, window, cx| {
                    let stroke = &event.keystroke;
                    let action = match (kind, stroke.key.as_str()) {
                        (Example::Notice, "escape") if this.active && !this.locked => {
                            this.active = false;
                            this.status = "Closed: escape".into();
                            cx.notify();
                            None
                        }
                        (Example::Undo | Example::Notes, "z")
                            if stroke.modifiers.control || stroke.modifiers.platform =>
                        {
                            Some(if stroke.modifiers.shift {
                                Action::Redo
                            } else {
                                Action::Undo
                            })
                        }
                        (Example::Icon, "enter") if this.active => {
                            let icons = this.icons();
                            icons
                                .get(this.hovered.unwrap_or(0))
                                .copied()
                                .map(Action::Select)
                        }
                        (Example::Icon, "down" | "up") if this.active => {
                            let next = if stroke.key == "down" { 1 } else { -1 };
                            this.hovered = Some(this.hovered.map_or(0, |at| {
                                at.saturating_add_signed(next)
                                    .min(this.icons().len().saturating_sub(1))
                            }));
                            cx.notify();
                            None
                        }
                        _ => return,
                    };
                    if let Some(action) = action {
                        this.action(action, window, cx);
                    }
                    window.prevent_default();
                    cx.stop_propagation();
                },
            ));
        }
        match kind {
            Example::Copy => {
                shell = shell.child("cargo add gpui-ui-sdk").child(self.button(
                    if self.active { "Copied" } else { "Copy" },
                    Action::Main,
                    self.active,
                    cx,
                ));
            }
            Example::Search => {
                shell = shell.child(self.input("Search", cx)).child(
                    self.button("Clear", Action::Clear, false, cx)
                        .disabled(self.value.is_empty()),
                );
            }
            Example::Filter => {
                shell = shell.child(self.input("Filter", cx)).children(
                    [
                        "Apricot",
                        "Blackberry",
                        "Cherry",
                        "Fig",
                        "Nectarine",
                        "Pear",
                    ]
                    .into_iter()
                    .filter(|item| {
                        item.to_lowercase()
                            .contains(self.value.trim().to_lowercase().as_str())
                    })
                    .map(|item| div().child(item)),
                );
            }
            Example::Autosize | Example::Notes => {
                let notes = cx.weak_entity();
                let area = Textarea::new()
                    .value(self.value.clone())
                    .min_h(px(if kind == Example::Autosize {
                        38. + 15. * self.value.lines().count().min(7) as f32
                    } else {
                        90.
                    }))
                    .on_value_change(move |value, _, _, cx| {
                        let _ = notes.update(cx, |this, cx| {
                            this.value = value.clone();
                            if kind == Example::Notes {
                                this.notes.record(
                                    value.clone(),
                                    Some("typing"),
                                    Some((this.clock)()),
                                );
                            }
                            cx.notify();
                        });
                    });
                shell = shell.child(
                    Field::new()
                        .child(FieldLabel::new().child("Notes"))
                        .child(area),
                );
                if kind == Example::Notes {
                    shell = shell.child(
                        styles::row()
                            .child(self.button("Undo", Action::Undo, false, cx))
                            .child(self.button("Redo", Action::Redo, false, cx))
                            .child(self.button("Fix", Action::Fix, false, cx))
                            .child(self.button("Clear", Action::Clear, false, cx)),
                    );
                }
            }
            Example::FirstEmpty => {
                for (index, (label, controller)) in [
                    ("Name", self.primary.clone()),
                    ("Email", self.secondary.clone()),
                ]
                .into_iter()
                .enumerate()
                {
                    let owner = cx.weak_entity();
                    shell = shell.child(
                        Field::new().child(FieldLabel::new().child(label)).child(
                            Input::new()
                                .controller(&controller)
                                .value(self.fields[index].clone())
                                .on_value_change(move |value, _, _, cx| {
                                    let _ = owner.update(cx, |this, cx| {
                                        this.fields[index] = value.clone();
                                        cx.notify();
                                    });
                                }),
                        ),
                    );
                }
                shell =
                    shell.child(self.button("Focus first empty field", Action::Main, false, cx));
            }
            Example::Mute => {
                shell = shell.child(self.button(
                    if self.active { "Unmute" } else { "Mute" },
                    Action::Main,
                    self.active,
                    cx,
                ));
            }
            Example::Confirm | Example::ConfirmDetails => {
                shell = shell.child(self.button(
                    if self.active { "Confirm" } else { "Delete" },
                    Action::Main,
                    self.active,
                    cx,
                ));
                if kind == Example::ConfirmDetails {
                    shell = shell.child(self.button(
                        if self.locked { "Unlock" } else { "Lock" },
                        Action::ToggleLock,
                        self.locked,
                        cx,
                    ));
                }
            }
            Example::Notice => {
                shell = shell
                    .child(self.button(
                        if self.active { "Close" } else { "Show notice" },
                        Action::Main,
                        false,
                        cx,
                    ))
                    .child(self.button(
                        if self.locked {
                            "Allow Escape"
                        } else {
                            "Refuse Escape"
                        },
                        Action::ToggleLock,
                        self.locked,
                        cx,
                    ))
                    .when(self.active, |shell| shell.child("Your changes are ready."));
            }
            Example::Disclosure => {
                shell = shell
                    .child(self.button("Show details", Action::Main, self.active, cx))
                    .child(self.button("Details", Action::Main, self.active, cx))
                    .when(self.active, |shell| {
                        shell.child("The checkbox and disclosure share a single value.")
                    });
            }
            Example::Dispatch => {
                shell = shell.child(self.button("Delete file", Action::Main, false, cx))
            }
            Example::Volume => {
                shell = shell.child(crate::shared::slider::slider(
                    "Volume",
                    Slider::new()
                        .default_value(50.)
                        .step(5.)
                        .on_value_commit(|value, _| log(format!("Saved {}", value.as_ref()[0]))),
                    &["Volume"],
                ));
            }
            Example::Seats => {
                for start in [0, 5, 10] {
                    shell = shell.child(styles::row().children((start..start + 5).map(|index| {
                        let row = (b'A' + (index / 5) as u8) as char;
                        self.button(
                            format!("{row}{}", index % 5 + 1),
                            Action::Select(index),
                            self.selected == Some(index),
                            cx,
                        )
                        .on_hover(cx.listener(
                            move |this, hovered: &bool, _, cx| {
                                this.hovered = (*hovered).then_some(index);
                                cx.notify();
                            },
                        ))
                    })));
                }
                if let Some(at) = self.hovered {
                    shell = shell.child(format!(
                        "Seat {}{}",
                        (b'A' + (at / 5) as u8) as char,
                        at % 5 + 1
                    ));
                }
            }
            Example::Timer => {
                shell = shell
                    .child(
                        styles::row()
                            .child(self.button("Start", Action::Main, false, cx))
                            .child(self.button("Stop", Action::Stop, false, cx)),
                    )
                    .child(format!("{} seconds", self.countdown));
            }
            Example::Undo => {
                for start in [0, 5, 10, 15, 20] {
                    shell = shell.child(styles::row().children((start..start + 5).map(|index| {
                        self.button(
                            format!("Pixel {}", index + 1),
                            Action::Select(index),
                            self.pixels[index],
                            cx,
                        )
                        .w(px(52.))
                        .h(px(34.))
                    })));
                }
                shell = shell.child(
                    styles::row()
                        .child(
                            self.button("Undo", Action::Undo, false, cx)
                                .disabled(!self.paint.can_undo()),
                        )
                        .child(
                            self.button("Redo", Action::Redo, false, cx)
                                .disabled(!self.paint.can_redo()),
                        ),
                );
            }
            Example::Source => {
                shell = shell.child(
                    styles::button(Button::new(), false)
                        .aria_label("Save")
                        .child("Save")
                        .on_click(cx.listener(|this, details: &ActionDetails, _, cx| {
                            this.status = format!("Input source: {:?}", details.source);
                            cx.notify();
                        })),
                );
            }
            Example::Icon => {
                let label = self.selected.map_or("Pick an Icon".to_owned(), |index| {
                    format!("Pick an Icon · {} {}", ICONS[index].1, ICONS[index].0)
                });
                shell = shell.child(self.button(label, Action::Main, self.active, cx));
                if self.active {
                    shell = shell.child(self.input("Search icons", cx));
                    shell = shell.child(
                        div()
                            .id("recipe-icons")
                            .role(gpui::Role::ListBox)
                            .aria_label("Icons")
                            .flex()
                            .flex_wrap()
                            .gap_1()
                            .children(self.icons().into_iter().enumerate().map(|(at, index)| {
                                self.button(
                                    format!("{} {}", ICONS[index].1, ICONS[index].0),
                                    Action::Select(index),
                                    self.hovered.unwrap_or(0) == at,
                                    cx,
                                )
                            })),
                    );
                }
            }
        }
        shell.child(
            div()
                .id("kernel-recipe-status")
                .role(gpui::Role::Status)
                .aria_label(self.status.clone())
                .text_color(colors.muted)
                .child(self.status.clone()),
        )
    }
}

pub(crate) fn open(kind: Example, window: &mut Window, cx: &mut App) -> Entity<impl Render> {
    window.use_state(cx, |_, cx| {
        let executor = cx.background_executor().clone();
        let start = executor.now();
        Recipe {
            kind,
            active: kind == Example::Notice,
            locked: false,
            status: String::new(),
            value: SharedString::default(),
            selected: None,
            hovered: None,
            timer: None,
            primary: create_input_controller(),
            secondary: create_input_controller(),
            fields: Default::default(),
            countdown: 10,
            pixels: vec![false; 25],
            paint: create_undo_stack(vec![false; 25], UndoStackOptions::default()),
            notes: create_undo_stack(SharedString::default(), UndoStackOptions::default()),
            clock: Box::new(move || executor.now().duration_since(start)),
        }
    })
}
