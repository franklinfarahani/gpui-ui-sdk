use super::*;
use crate::button::{AgentButton, ButtonActionEvent, DefaultActivation};
use gpui::px;

fn accessibility_nodes(visual: &mut VisualTestContext) -> Vec<Value> {
    visual.update(|window, _| {
        let tree: Value = serde_json::from_str(&window.debug_a11y_tree_json().unwrap()).unwrap();
        tree["nodes"]
            .as_object()
            .unwrap()
            .values()
            .map(|node| node["aria"].clone())
            .collect()
    })
}

#[gpui::test]
fn sync_button_records_errors_without_pending(cx: &mut TestAppContext) {
    use std::cell::Cell;
    let changes = Rc::new(RefCell::new(Vec::new()));
    let (view, visual) = cx.add_window_view(|_, cx| {
        let attempts = Cell::new(0);
        AgentButton::new("Save", cx)
            .with_action(move |_, _, _| {
                let attempt = attempts.replace(attempts.get() + 1);
                if attempt == 0 {
                    Err("offline".into())
                } else {
                    Ok(())
                }
            })
            .with_action_debug({
                let changes = changes.clone();
                move |event| changes.borrow_mut().push(event)
            })
    });
    visual.focus(&view);
    keys(visual, "enter");
    view.read_with(visual, |view, _| {
        assert!(!view.is_pending());
        assert_eq!(view.error().map(SharedString::as_str), Some("offline"));
    });
    assert_eq!(
        *changes.borrow(),
        [ButtonActionEvent::Error("offline".into())]
    );
    keys(visual, "enter");
    assert!(view.read_with(visual, |view, _| view.error().is_none()));
    assert_eq!(
        *changes.borrow(),
        [
            ButtonActionEvent::Error("offline".into()),
            ButtonActionEvent::ErrorCleared,
        ]
    );
}

#[gpui::test]
fn button_announces_loading_only_after_one_second_and_until_settled(cx: &mut TestAppContext) {
    use std::time::Duration;
    let app = cx.clone();
    let events = Rc::new(RefCell::new(Vec::new()));
    let (view, visual) = cx.add_window_view(|_, cx| {
        AgentButton::new("Save", cx)
            .with_async_action(|_, _, cx| {
                let timer = cx.background_executor().timer(Duration::from_secs(2));
                async move {
                    timer.await;
                    Err("offline".into())
                }
            })
            .with_action_debug({
                let events = events.clone();
                move |event| events.borrow_mut().push(event)
            })
    });
    visual.simulate_accessibility_activation();
    visual.focus(&view);
    keys(visual, "enter");
    let nodes = accessibility_nodes(visual);
    assert!(nodes.iter().any(|node| {
        node["label"] == "Save"
            && node["description"] == "Pending"
            && node["on_action"]
                .as_array()
                .is_none_or(|actions| !actions.contains(&json!("Click")))
    }));
    app.executor().advance_clock(Duration::from_millis(999));
    visual.run_until_parked();
    assert!(
        !accessibility_nodes(visual)
            .iter()
            .any(|node| node["role"] == "Status")
    );
    app.executor().advance_clock(Duration::from_millis(1));
    visual.run_until_parked();
    assert_eq!(
        accessibility_nodes(visual)
            .iter()
            .filter(|node| node["role"] == "Status" && node["label"] == "Loading")
            .count(),
        1
    );
    view.update(visual, |view, cx| view.set_disabled(true, true, cx));
    app.executor().advance_clock(Duration::from_secs(1));
    visual.run_until_parked();
    assert!(
        !accessibility_nodes(visual)
            .iter()
            .any(|node| node["role"] == "Status")
    );
    keys(visual, "enter");
    assert_eq!(
        *events.borrow(),
        [
            ButtonActionEvent::Pending(true),
            ButtonActionEvent::Pending(false),
            ButtonActionEvent::Error("offline".into())
        ]
    );
}

#[gpui::test]
fn button_pending_announcement_respects_settlement_silence_and_removal(cx: &mut TestAppContext) {
    use std::time::Duration;

    struct Other;
    impl Render for Other {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
        }
    }

    let app = cx.clone();
    for (delay, message, expected, remove) in [
        (500, "Loading", None, false),
        (1500, "", None, false),
        (1500, "Saving changes", Some("Saving changes"), false),
        (1500, "Loading", None, true),
    ] {
        let (view, visual) = cx.add_window_view(|_, cx| {
            AgentButton::new("Save", cx)
                .with_pending_announcement(message)
                .with_async_action(move |_, _, cx| {
                    let timer = cx.background_executor().timer(Duration::from_millis(delay));
                    async move {
                        timer.await;
                        Ok(())
                    }
                })
        });
        visual.simulate_accessibility_activation();
        visual.focus(&view);
        keys(visual, "enter");
        if remove {
            visual.update(|window, cx| {
                window.replace_root(cx, |_, _| Other);
            });
            drop(view);
        }
        app.executor().advance_clock(Duration::from_secs(1));
        visual.run_until_parked();
        let nodes = accessibility_nodes(visual);
        let statuses: Vec<_> = nodes
            .iter()
            .filter(|node| node["role"] == "Status")
            .collect();
        assert_eq!(statuses.len(), usize::from(expected.is_some()));
        if let Some(label) = expected {
            assert_eq!(statuses[0]["label"], label);
        }
    }
}

#[gpui::test]
fn collapsible_mount_and_keyboard_lifecycle(cx: &mut TestAppContext) {
    use std::cell::Cell;
    for keep_mounted in [false, true] {
        let renders = Rc::new(Cell::new(0));
        let requests = Rc::new(RefCell::new(Vec::new()));
        let (view, visual) = cx.add_window_view(|_, cx| {
            let view = Collapsible::new(
                "Details",
                false,
                {
                    let renders = renders.clone();
                    move |_, _| {
                        renders.set(renders.get() + 1);
                        div()
                    }
                },
                cx,
            )
            .with_change_handler(false, {
                let requests = requests.clone();
                move |request, _| {
                    requests
                        .borrow_mut()
                        .push((request.next.0, request.source.is_some()))
                }
            });
            if keep_mounted {
                view.keep_mounted()
            } else {
                view
            }
        });
        visual.simulate_accessibility_activation();
        visual.focus(&view);
        assert_eq!(renders.get() > 0, keep_mounted);
        assert!(requests.borrow().is_empty());
        assert!(
            accessibility_nodes(visual)
                .iter()
                .any(|node| node["label"] == "Details" && node["expanded"] == false)
        );
        visual.simulate_keystrokes("space");
        visual.simulate_event(KeyUpEvent {
            keystroke: Keystroke::parse("shift").unwrap(),
        });
        assert!(!view.read_with(visual, |view, _| view.is_open()));
        visual.simulate_event(KeyUpEvent {
            keystroke: Keystroke::parse("space").unwrap(),
        });
        assert!(view.read_with(visual, |view, _| view.is_open()));
        assert!(
            accessibility_nodes(visual)
                .iter()
                .any(|node| node["label"] == "Details" && node["expanded"] == true)
        );
        assert!(renders.get() > 0);
        view.update(visual, |view, cx| {
            view.set_disabled(true, cx);
            assert!(view.change_open(false, cx));
        });
        keys(visual, "enter");
        assert_eq!(*requests.borrow(), [(true, true), (false, false)]);
    }
}

#[gpui::test]
fn handled_keydown_cannot_activate_disclosure(cx: &mut TestAppContext) {
    struct Host(gpui::Entity<Collapsible>);

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .capture_key_down(|event, window, _| {
                    if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                        window.prevent_default();
                    }
                })
                .child(self.0.clone())
        }
    }

    let (host, visual) = cx.add_window_view(|_, cx| {
        Host(cx.new(|cx| Collapsible::new("Details", false, |_, _| div(), cx)))
    });
    let view = host.read_with(visual, |host, _| host.0.clone());
    visual.focus(&view);
    keys(visual, "enter space");
    assert!(!view.read_with(visual, |view, _| view.is_open()));
}

#[gpui::test]
fn standalone_link_ignores_space_and_disabled_activation(cx: &mut TestAppContext) {
    let app = cx.clone();
    let (host, visual) = cx.add_window_view(|_, cx| {
        let link = cx.new(|cx| AgentButton::new("Open", cx).with_link("https://example.com/"));
        let successor = cx.new(|cx| AgentButton::new("Next", cx));
        LinkHost { link, successor }
    });

    struct LinkHost {
        link: gpui::Entity<AgentButton>,
        successor: gpui::Entity<AgentButton>,
    }

    impl Render for LinkHost {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .flex()
                .child(self.link.clone())
                .child(self.successor.clone())
        }
    }

    let (link, successor) = host.read_with(visual, |host, _| {
        (host.link.clone(), host.successor.clone())
    });
    visual.simulate_accessibility_activation();
    visual.focus(&link);
    keys(visual, "space");
    assert!(app.opened_url().is_none());
    keys(visual, "enter");
    assert_eq!(app.opened_url().as_deref(), Some("https://example.com/"));
    link.update(visual, |link, cx| {
        link.activation = Some(DefaultActivation::Link(
            "https://example.com/disabled".into(),
        ));
        link.set_disabled(true, false, cx);
    });
    visual.update(|window, cx| {
        window.blur(cx);
        window.focus_next(cx);
    });
    visual.update(|window, cx| assert!(successor.read(cx).focus_handle(cx).is_focused(window)));
    visual.simulate_click(gpui::point(px(10.), px(10.)), gpui::Modifiers::default());
    assert_eq!(app.opened_url().as_deref(), Some("https://example.com/"));
    let nodes = accessibility_nodes(visual);
    assert!(nodes.iter().any(|node| node["label"] == "Open"
        && node["role"] == "Link"
        && node["description"] == "Unavailable"));
    link.update(visual, |link, cx| link.set_disabled(true, true, cx));
    visual.update(|window, cx| {
        window.blur(cx);
        window.focus_next(cx);
    });
    keys(visual, "enter");
    visual.update(|window, cx| assert!(link.read(cx).focus_handle(cx).is_focused(window)));
    assert_eq!(app.opened_url().as_deref(), Some("https://example.com/"));
}

#[gpui::test]
fn collapsible_pointer_veto_leaves_closed_and_reports_its_source(cx: &mut TestAppContext) {
    let requests = Rc::new(RefCell::new(Vec::new()));
    let (view, visual) = cx.add_window_view(|_, cx| {
        Collapsible::new("Details", false, |_, _| div(), cx).with_change_handler(false, {
            let requests = requests.clone();
            move |request, _| {
                requests.borrow_mut().push((
                    request.next.0,
                    matches!(request.source, Some(ClickEvent::Mouse(_))),
                ));
                request.cancel();
            }
        })
    });
    visual.simulate_click(gpui::point(px(10.), px(10.)), gpui::Modifiers::default());
    assert_eq!(*requests.borrow(), [(true, true)]);
    assert!(!view.read_with(visual, |view, _| view.is_open()));
}
