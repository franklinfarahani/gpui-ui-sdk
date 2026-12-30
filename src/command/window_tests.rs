use super::*;
use crate::shortcuts::{SHORTCUTS, Shortcuts, bind_shortcuts};
use ::core::prelude::v1::test;

#[gpui::test]
fn command_input_controls_its_mounted_list(app: &mut TestAppContext) {
    let (_, cx) = app.add_window_view(|window, cx| {
        Command::new("Run", CommandOptions::default(), window, cx).input(CommandInput::new(
            |_, input| div().id("custom-input-host").child(input),
        ))
    });
    cx.simulate_accessibility_activation();
    crate::platform::assert_link(cx, Some("ListBox"));
}

struct Host {
    command: Entity<Command>,
    focus: FocusHandle,
    show: bool,
    panel: Option<FocusHandle>,
    registry: Entity<Shortcuts>,
}

impl Focusable for Host {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let content = div()
            .child(div().track_focus(&self.focus))
            .when(self.show, |root| root.child(self.command.clone()));
        let root = if let Some(panel) = &self.panel {
            div().child(crate::platform::bind_dialog_layer(
                content.id("modal").track_focus(panel),
                true,
                crate::platform::DialogLayer {
                    panel: Some(panel.clone()),
                    ..Default::default()
                },
                Rc::new(|_| true),
                |_, _, _, _| {},
            ))
        } else {
            content
        };
        bind_shortcuts(root, self.registry.clone(), |_, _| Default::default())
    }
}

fn item(key: &str, keys: &str) -> CommandEntry {
    CommandDataItem {
        shortcut: Some(keys.into()),
        ..CommandDataItem::new(key)
    }
    .into()
}

#[gpui::test]
fn data_shortcuts_follow_the_mounted_palette_across_focus_and_options(app: &mut TestAppContext) {
    let calls = Rc::new(RefCell::new(Vec::new()));
    let record = calls.clone();
    let (host, cx) = app.add_window_view(|window, cx| Host {
        focus: cx.focus_handle(),
        show: true,
        panel: None,
        registry: SHORTCUTS(window, cx),
        command: cx.new(|cx| {
            Command::new(
                "Search",
                CommandOptions {
                    items: vec![
                        CommandDataItem {
                            items: Some(vec![item("profile", "ctrl+p")]),
                            ..CommandDataItem::new("Settings")
                        }
                        .into(),
                        "Home".into(),
                    ],
                    on_action: Some(Rc::new(move |key, details| {
                        assert_eq!(details.source, ChangeSource::Keyboard);
                        assert!(matches!(details.event, Some(InputEvent::Key(_))));
                        record.borrow_mut().push(key.to_owned());
                        Box::pin(async { Ok(()) })
                    })),
                    ..Default::default()
                },
                window,
                cx,
            )
        }),
    });
    let command = host.update(cx, |host, _| host.command.clone());
    let api = CommandApi::new(&command);
    cx.focus(&host);
    cx.update(|_, cx| assert!(api.set_query("Home", Default::default(), cx)));
    crate::testing::settle(cx);
    cx.simulate_keystrokes("ctrl-p");
    crate::testing::settle(cx);
    assert_eq!(*calls.borrow(), ["profile"]);
    command.update(cx, |command, cx| {
        command.set_options(
            CommandOptions {
                items: vec![
                    item("billing", "ctrl+b"),
                    CommandDataItem {
                        shortcut: Some("ctrl+p".into()),
                        disabled: true,
                        ..CommandDataItem::new("disabled")
                    }
                    .into(),
                ],
                status: AsyncOptionsStatus::Idle,
                ..command.options.clone()
            },
            cx,
        )
    });
    crate::testing::settle(cx);
    host.update(cx, |host, cx| {
        assert_eq!(host.registry.read(cx).list(Default::default()).len(), 1)
    });
    cx.simulate_keystrokes("ctrl-p ctrl-b");
    crate::testing::settle(cx);
    assert_eq!(*calls.borrow(), ["profile", "billing"]);
    host.update(cx, |host, cx| {
        host.show = false;
        cx.notify();
    });
    crate::testing::settle(cx);
    cx.simulate_keystrokes("ctrl-b");
    assert_eq!(*calls.borrow(), ["profile", "billing"]);
    host.update(cx, |host, cx| {
        assert!(host.registry.read(cx).list(Default::default()).is_empty());
        host.show = true;
        cx.notify();
    });
    crate::testing::settle(cx);
    cx.simulate_keystrokes("ctrl-b");
    assert_eq!(*calls.borrow(), ["profile", "billing", "billing"]);
}

#[gpui::test]
fn composed_shortcuts_follow_the_current_page_and_keep_the_event(app: &mut TestAppContext) {
    let calls = Rc::new(RefCell::new(Vec::new()));
    let record = calls.clone();
    let (host, cx) = app.add_window_view(|window, cx| Host {
        focus: cx.focus_handle(),
        show: true,
        panel: None,
        registry: SHORTCUTS(window, cx),
        command: cx.new(|cx| {
            Command::new(
                "Search",
                CommandOptions {
                    on_pages_change: Some(Rc::new(|_, details| {
                        assert_eq!(details.reason, CommandPagesChangeReason::Shortcut);
                        assert_eq!(details.source, ChangeSource::Keyboard);
                    })),
                    on_action: Some(Rc::new(move |key, _| {
                        record.borrow_mut().push(key.to_owned());
                        Box::pin(async { Ok(()) })
                    })),
                    ..Default::default()
                },
                window,
                cx,
            )
            .compose(
                vec![
                    CommandPage(
                        Default::default(),
                        vec![CommandItem(CommandItemProps {
                            value: "choose".into(),
                            label: "Choose".into(),
                            page: Some("theme".into()),
                            shortcut: Some("ctrl+t".into()),
                            ..Default::default()
                        })],
                    ),
                    CommandPage(
                        CommandPageProps {
                            value: Some("theme".into()),
                        },
                        vec![CommandItem(CommandItemProps {
                            value: "dark".into(),
                            label: "Dark".into(),
                            shortcut: Some("ctrl+d".into()),
                            ..Default::default()
                        })],
                    ),
                ],
                cx,
            )
        }),
    });
    cx.focus(&host);
    crate::testing::settle(cx);
    cx.simulate_keystrokes("ctrl-d ctrl-t");
    crate::testing::settle(cx);
    assert!(calls.borrow().is_empty());
    host.update(cx, |host, cx| {
        assert_eq!(CommandApi::new(&host.command).get_pages(cx), ["theme"]);
        let entries = host.registry.read(cx).list(Default::default());
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].keys, "ctrl+d");
    });
    cx.simulate_keystrokes("ctrl-d");
    assert_eq!(*calls.borrow(), ["dark"]);
}

#[gpui::test]
fn modal_palette_accepts_sibling_focus_but_blocks_page_shortcuts(app: &mut TestAppContext) {
    let calls = Rc::new(RefCell::new(Vec::new()));
    let record = calls.clone();
    let (host, cx) = app.add_window_view(|window, cx| {
        let registry = SHORTCUTS(window, cx);
        registry.update(cx, |registry, _| {
            registry.register(
                "ctrl+j",
                |_, _, _| panic!("page shortcut escaped modal"),
                Default::default(),
            );
        });
        Host {
            focus: cx.focus_handle(),
            panel: Some(cx.focus_handle()),
            show: true,
            registry,
            command: cx.new(|cx| {
                Command::new(
                    "Search",
                    CommandOptions {
                        items: vec![item("billing", "ctrl+b")],
                        on_action: Some(Rc::new(move |key, _| {
                            record.borrow_mut().push(key.to_owned());
                            Box::pin(async { Ok(()) })
                        })),
                        ..Default::default()
                    },
                    window,
                    cx,
                )
            }),
        }
    });
    cx.focus(&host);
    crate::testing::settle(cx);
    cx.simulate_keystrokes("ctrl-j ctrl-b");
    assert_eq!(*calls.borrow(), ["billing"]);
}
