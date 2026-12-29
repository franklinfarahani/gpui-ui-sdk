use crate::shared::styles;
use gpui::{App, Context, Entity, FocusHandle, Render, SharedString, Window, div, prelude::*};
use gpui_ui_sdk::{
    button::Button,
    field::{Field, FieldLabel},
    input::{Input, InputController, Textarea, create_input_controller},
    shortcuts::{AllowInInput, ShortcutContext, ShortcutOptions, Shortcuts},
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Example {
    Basic,
    Inbox,
    Keys,
    Player,
    QuickAdd,
    Scope,
}

#[derive(Clone, Copy)]
enum Command {
    New,
    Save,
    Previous,
    Next,
    Star,
    Archive,
    Help,
    Undo,
    Redo,
    Play,
    Seek(i32),
    Mute,
    Open,
    Add,
    Clear,
}

const MAIL: [(&str, &str); 4] = [
    ("Ada Okafor", "Design review moved to Thursday"),
    ("Billing", "Your March invoice is ready"),
    ("Noor Haddad", "Photos from the offsite"),
    ("Build bot", "Deploy finished in 2m 14s"),
];

type Binding = (&'static str, &'static str, Command);

impl Example {
    fn label(self) -> &'static str {
        match self {
            Self::Basic => "Notes",
            Self::Inbox => "Inbox",
            Self::Keys => "Tasks",
            Self::Player => "Player",
            Self::QuickAdd => "Task list",
            Self::Scope => "Note",
        }
    }

    fn bindings(self) -> &'static [Binding] {
        use Command::*;
        match self {
            Self::Basic => &[("n", "New note", New), ("mod+s", "Save", Save)],
            Self::Inbox => &[
                ("j", "Next message", Next),
                ("k", "Previous message", Previous),
                ("s", "Star", Star),
                ("e", "Archive", Archive),
                ("?", "Show shortcuts", Help),
            ],
            Self::Keys => &[("mod+z", "Undo", Undo), ("mod+shift+z mod+y", "Redo", Redo)],
            Self::Player => &[
                ("k", "Play or pause", Play),
                ("j", "Back 10 seconds", Seek(-10)),
                ("l", "Forward 10 seconds", Seek(10)),
                ("m", "Mute", Mute),
            ],
            Self::QuickAdd => &[
                ("c", "Quick add", Open),
                ("mod+enter", "Add task", Add),
                ("escape", "Cancel", Clear),
            ],
            Self::Scope => &[
                ("mod+enter", "Save the note", Save),
                ("escape", "Clear the note", Clear),
            ],
        }
    }
}

struct Fixture {
    kind: Example,
    shortcuts: Entity<Shortcuts>,
    focus: FocusHandle,
    editor: InputController,
    status: String,
    note: SharedString,
    tasks: Vec<SharedString>,
    undone: Vec<SharedString>,
    mail: Vec<usize>,
    starred: Vec<usize>,
    active: usize,
    showing_help: bool,
    editing: bool,
    playing: bool,
    muted: bool,
    seconds: i32,
}

impl Fixture {
    fn run(&mut self, command: Command) {
        match command {
            Command::New => {
                self.tasks
                    .push(format!("Note {}", self.tasks.len() + 1).into());
                self.status = "New note".into();
            }
            Command::Save if self.kind == Example::Scope => {
                if !self.note.trim().is_empty() {
                    self.status = format!("Characters saved: {}", self.note.trim().chars().count());
                }
            }
            Command::Save => self.status = "Saved".into(),
            Command::Previous => self.active = self.active.saturating_sub(1),
            Command::Next => self.active = (self.active + 1).min(self.mail.len().saturating_sub(1)),
            Command::Star => {
                if let Some(id) = self.mail.get(self.active) {
                    if let Some(index) = self.starred.iter().position(|star| star == id) {
                        self.starred.remove(index);
                    } else {
                        self.starred.push(*id);
                    }
                }
            }
            Command::Archive => {
                if self.active < self.mail.len() {
                    self.mail.remove(self.active);
                    self.active = self.active.min(self.mail.len().saturating_sub(1));
                }
            }
            Command::Help => self.showing_help = !self.showing_help,
            Command::Undo => self.undone.extend(self.tasks.pop()),
            Command::Redo => self.tasks.extend(self.undone.pop()),
            Command::Play => self.playing = !self.playing,
            Command::Seek(delta) => self.seconds = (self.seconds + delta).clamp(0, 42 * 60 + 10),
            Command::Mute => self.muted = !self.muted,
            Command::Open => self.editing = true,
            Command::Add => {
                if !self.note.trim().is_empty() {
                    self.tasks.push(self.note.trim().to_owned().into());
                    self.undone.clear();
                    self.note = SharedString::default();
                    self.editing = false;
                }
            }
            Command::Clear => {
                self.note = SharedString::default();
                self.editing = false;
                self.status = if self.kind == Example::Scope {
                    "Cleared"
                } else {
                    "Cancelled"
                }
                .into();
            }
        }
    }

    fn control(
        &self,
        text: &'static str,
        command: Command,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        styles::button(Button::new(), false)
            .aria_label(text)
            .child(text)
            .on_click(cx.listener(move |this, _, window, cx| {
                this.run(command);
                if matches!(command, Command::Open) {
                    let editor = this.editor.clone();
                    window.on_next_frame(move |window, cx| editor.focus(window, cx));
                }
                cx.notify();
            }))
    }
}

impl Render for Fixture {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let kind = self.kind;
        let field = kind == Example::Scope || kind == Example::Keys || self.editing;
        let colors = styles::colors();
        let edit = cx.weak_entity();
        let mut view = styles::stack()
            .id("shortcut-fixture")
            .debug_selector(|| "shortcut-fixture".to_owned())
            .role(if kind == Example::Inbox {
                gpui::Role::ListBox
            } else {
                gpui::Role::Group
            })
            .aria_label(kind.label())
            .track_focus(&self.focus)
            .tab_stop(true)
            .when(!field, |view| {
                view.on_mouse_down(
                    gpui::MouseButton::Left,
                    cx.listener(|this, _, window, cx| this.focus.focus(window, cx)),
                )
            })
            .capture_key_down(cx.listener(move |this, event, window, cx| {
                if !this.focus.contains_focused(window, cx) {
                    return;
                }
                let typing = field && !this.focus.is_focused(window);
                this.shortcuts.update(cx, |registry, _| {
                    registry.set_scope(kind.label(), kind != Example::Scope || typing);
                    registry.set_scope("quick-add-editor", this.editing && typing);
                });
                Shortcuts::dispatch(
                    &this.shortcuts,
                    event,
                    ShortcutContext {
                        typing,
                        ..Default::default()
                    },
                    window,
                    cx,
                );
            }))
            .child(kind.label());
        if kind == Example::Scope {
            view = view.child(
                Field::new().child(FieldLabel::new().child("Note")).child(
                    Textarea::new()
                        .placeholder("Write a note…")
                        .value(self.note.clone())
                        .on_value_change(move |value, _, _, cx| {
                            let _ = edit.update(cx, |this, cx| {
                                this.note = value.clone();
                                cx.notify();
                            });
                        }),
                ),
            );
        } else if field {
            view = view.child(
                Input::new()
                    .controller(&self.editor)
                    .aria_label("Task title")
                    .placeholder("Add a task…")
                    .value(self.note.clone())
                    .on_value_change(move |value, _, _, cx| {
                        let _ = edit.update(cx, |this, cx| {
                            this.note = value.clone();
                            cx.notify();
                        });
                    }),
            );
        }
        match kind {
            Example::Basic => {
                view = view.child(
                    styles::row()
                        .child(self.control("New note", Command::New, cx))
                        .child(self.control("Save", Command::Save, cx)),
                );
            }
            Example::Inbox => {
                for (index, id) in self.mail.iter().copied().enumerate() {
                    let (from, subject) = MAIL[id];
                    view = view.child(
                        div()
                            .id(("message", index))
                            .role(gpui::Role::ListBoxOption)
                            .aria_label(format!("{from}: {subject}"))
                            .aria_selected(index == self.active)
                            .p_1()
                            .when(index == self.active, |row| row.bg(colors.surface_2))
                            .child(format!(
                                "{from} · {subject}{}",
                                if self.starred.contains(&id) {
                                    " ★"
                                } else {
                                    ""
                                }
                            ))
                            .on_mouse_down(
                                gpui::MouseButton::Left,
                                cx.listener(move |this, _, window, cx| {
                                    this.active = index;
                                    this.focus.focus(window, cx);
                                    cx.notify();
                                }),
                            ),
                    );
                }
            }
            Example::Keys => {
                view = view.child(
                    styles::row()
                        .child(self.control("Add task", Command::Add, cx))
                        .child(self.control("Undo", Command::Undo, cx))
                        .child(self.control("Redo", Command::Redo, cx)),
                );
            }
            Example::QuickAdd => {
                view = if self.editing {
                    view.child(
                        styles::row()
                            .child(self.control("Add task", Command::Add, cx))
                            .child(self.control("Cancel", Command::Clear, cx)),
                    )
                } else {
                    view.child(self.control("Quick add", Command::Open, cx))
                };
            }
            Example::Player => {
                let status = format!(
                    "{} · {}:{:02} · {}",
                    if self.playing { "Playing" } else { "Paused" },
                    self.seconds / 60,
                    self.seconds % 60,
                    if self.muted { "Muted" } else { "Sound on" },
                );
                view = view
                    .child("Shipping on Fridays")
                    .child(
                        div()
                            .id("playback-status")
                            .role(gpui::Role::Status)
                            .aria_label(status.clone())
                            .child(status),
                    )
                    .child(
                        styles::row()
                            .child(self.control("Play or pause", Command::Play, cx))
                            .child(self.control("Mute", Command::Mute, cx)),
                    );
            }
            Example::Scope => {}
        }
        view = view.children(self.tasks.iter().cloned().map(|task| div().child(task)));
        if !self.status.is_empty() {
            view = view.child(
                div()
                    .id("shortcut-status")
                    .role(gpui::Role::Status)
                    .aria_label(self.status.clone())
                    .child(self.status.clone()),
            );
        }
        if self.showing_help || matches!(kind, Example::Basic | Example::Keys | Example::Player) {
            view = view.children(
                self.shortcuts
                    .read(cx)
                    .list(Default::default())
                    .into_iter()
                    .map(|info| {
                        let description = info.description.unwrap_or_default();
                        div()
                            .text_xs()
                            .child(format!("{description} · {}", info.hint))
                    }),
            );
        }
        view
    }
}

pub(crate) fn open(kind: Example, window: &mut Window, cx: &mut App) -> Entity<impl Render> {
    window.use_state(cx, |_, cx| {
        let focus = cx.focus_handle().tab_stop(true);
        let view: gpui::WeakEntity<Fixture> = cx.weak_entity();
        let shortcuts = cx.new(|_| Shortcuts::default());
        shortcuts.update(cx, |registry, _| {
            registry.set_scope(kind.label(), true);
            for &(keys, description, command) in kind.bindings() {
                let view = view.clone();
                let scope = if kind == Example::QuickAdd
                    && matches!(command, Command::Add | Command::Clear)
                {
                    "quick-add-editor"
                } else {
                    kind.label()
                };
                registry.register(
                    keys,
                    move |_, window, cx| {
                        let view = view.clone();
                        window.defer(cx, move |window, cx| {
                            let _ = view.update(cx, |this, cx| {
                                this.run(command);
                                if matches!(command, Command::Open) {
                                    let editor = this.editor.clone();
                                    window
                                        .on_next_frame(move |window, cx| editor.focus(window, cx));
                                } else if kind == Example::QuickAdd && !this.editing {
                                    this.focus.focus(window, cx);
                                }
                                cx.notify();
                            });
                        });
                    },
                    ShortcutOptions {
                        scope: Some(scope.into()),
                        description: Some(description.into()),
                        repeat: matches!(
                            command,
                            Command::Next | Command::Previous | Command::Seek(_)
                        ),
                        allow_in_input: match command {
                            Command::Clear => AllowInInput::Always,
                            Command::Undo | Command::Redo => AllowInInput::Never,
                            _ => AllowInInput::Modifier,
                        },
                        ..Default::default()
                    },
                );
            }
        });
        Fixture {
            kind,
            shortcuts,
            focus,
            editor: create_input_controller(),
            status: if kind == Example::Scope {
                "Focus the note to turn on its shortcuts.".into()
            } else {
                String::new()
            },
            note: SharedString::default(),
            tasks: Vec::new(),
            undone: Vec::new(),
            mail: (0..MAIL.len()).collect(),
            starred: Vec::new(),
            active: 0,
            showing_help: false,
            editing: false,
            playing: false,
            muted: false,
            seconds: 754,
        }
    })
}
