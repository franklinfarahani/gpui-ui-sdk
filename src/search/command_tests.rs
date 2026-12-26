use super::{Command, CommandOptions, SearchEvent, SearchItem};
use gpui::{
    Context, IntoElement, Keystroke, Render, Role, TestAppContext, VisualContext, Window, div,
    prelude::*, px,
};
use std::{cell::RefCell, rc::Rc, time::Duration};

impl<K: Clone + Eq + 'static> Render for Command<K> {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let owner = cx.weak_entity();
        let list = div()
            .id("engine-list")
            .role(Role::ListBox)
            .max_h(px(232.))
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .children(self.visible().into_iter().enumerate().map(|(index, item)| {
                let key = item.key.clone();
                let owner = owner.clone();
                div()
                    .id(("option", index))
                    .debug_selector(move || format!("option-{index}"))
                    .h(px(32.))
                    .role(Role::ListBoxOption)
                    .child(item.label.clone())
                    .on_click(move |_, window, cx| {
                        _ = owner.update(cx, |command, cx| command.press_command(&key, window, cx));
                    })
            }));
        div()
            .id("command-engine")
            .track_focus(&self.focus)
            .capture_key_down(cx.listener(Self::key_down))
            .child(self.input.clone())
            .child(list)
    }
}

#[core::prelude::v1::test]
fn command_fuzzy_scores_follow_match_quality() {
    let scores = [
        "Set",
        "Settings",
        "Quick setup",
        "Assets",
        "Show emoji teams",
    ]
    .map(|text| super::fuzzy_score(text, "set"));
    assert!(scores.windows(2).all(|pair| pair[0] > pair[1]));
    assert!(scores.iter().all(|score| *score > 0.0));
}

#[core::prelude::v1::test]
fn command_fuzzy_scores_require_order_and_reward_word_starts() {
    let score = super::fuzzy_score;
    assert!(score("Git push", "gp") > score("Grep", "gp"));
    assert!(score("git push", "git ps") > 0.0);
    assert_eq!(score("Calendar", "xyz"), 0.0);
    assert_eq!(score("Calendar", "rac"), 0.0);
}

#[core::prelude::v1::test]
fn command_fuzzy_scores_ignore_case_and_accents() {
    assert!(super::fuzzy_score("Éclair", "ECL") > 0.9);
}

#[gpui::test]
fn command_custom_scoring_ranks_and_hides_zeroes(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|window, cx| {
        Command::new(
            "Command",
            ["a", "bb", "ccc"]
                .map(|key| SearchItem::new(key, key))
                .to_vec(),
            Default::default(),
            window,
            cx,
        )
    });
    view.update(cx, |command, cx| {
        command.set_filter(|item, _| item.label.len() as f64 - 1.0, cx);
        command.set_query("x", cx);
        let keys: Vec<_> = command.visible().iter().map(|item| item.key).collect();
        assert_eq!(keys, ["ccc", "bb"]);
    });
}

#[gpui::test]
fn command_filters_ten_thousand_items_within_a_frame_budget(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|window, cx| {
        let items = (0..10_000)
            .map(|index| {
                let suffix = if index % 7 == 0 { "settings" } else { "action" };
                SearchItem::new(index, format!("Item {index} {suffix}"))
            })
            .collect();
        Command::new("Command", items, Default::default(), window, cx)
    });
    view.read_with(cx, |command, _| {
        let slowest = || {
            assert_eq!(command.visible_for("").len(), 10_000);
            ["s", "se", "set", "sett", "99"]
                .into_iter()
                .map(|query| {
                    let started = web_time::Instant::now();
                    let rows = command.visible_for(query);
                    let elapsed = started.elapsed();
                    assert!(!rows.is_empty());
                    elapsed
                })
                .max()
                .unwrap()
        };
        let best = (0..3).map(|_| slowest()).min().unwrap();
        assert!(best < Duration::from_millis(50), "{best:?}");
    });
}

#[gpui::test]
fn command_page_path_selects_child_items(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|window, cx| {
        let mut theme = SearchItem::new("theme", "Theme");
        theme.page = Some(vec![
            SearchItem::new("light", "Light"),
            SearchItem::new("dark", "Dark"),
        ]);
        Command::new(
            "Command",
            vec![SearchItem::new("profile", "Profile"), theme],
            Default::default(),
            window,
            cx,
        )
    });
    view.update(cx, |command, cx| {
        assert!(std::ptr::eq(
            command.current_items(),
            command.items.as_slice()
        ));
        assert!(!command.push_page("missing", cx));
        assert!(command.pages().is_empty());
        assert!(command.push_page("theme", cx));
        let keys: Vec<_> = command
            .current_items()
            .iter()
            .map(|item| item.key)
            .collect();
        assert_eq!(keys, ["light", "dark"]);
    });
}

#[gpui::test]
fn command_finds_nested_commands_and_shortcuts_from_every_page(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|window, cx| {
        let mut profile = SearchItem::new("profile", "Profile");
        profile.shortcut = Some(Keystroke::parse("ctrl-p").unwrap());
        let mut light = SearchItem::new("light", "Light");
        light.shortcut = Some(Keystroke::parse("ctrl-shift-l").unwrap());
        let mut dark = SearchItem::new("dark", "Dark");
        dark.disabled = true;
        dark.shortcut = Some(Keystroke::parse("ctrl-d").unwrap());
        let mut theme = SearchItem::new("theme", "Theme");
        theme.page = Some(vec![light, dark]);
        let mut settings = SearchItem::new("settings", "Settings");
        settings.shortcut = Some(Keystroke::parse("ctrl-s").unwrap());
        Command::new(
            "Command",
            vec![profile, theme, settings],
            Default::default(),
            window,
            cx,
        )
    });
    let actions = Rc::new(RefCell::new(Vec::new()));
    view.update(cx, |command, _| {
        assert_eq!(command.locate(&"dark").unwrap().label.as_ref(), "Dark");
        let actions = actions.clone();
        command.set_action(move |key| {
            actions.borrow_mut().push(key);
            async { Ok(()) }
        });
    });
    cx.focus(&view);
    cx.simulate_keystrokes("ctrl-p ctrl-shift-l");
    view.update(cx, |command, cx| assert!(command.push_page("theme", cx)));
    cx.simulate_keystrokes("ctrl-d ctrl-s");
    assert_eq!(*actions.borrow(), ["profile", "light", "settings"]);
}

#[gpui::test]
fn command_initial_highlight_is_silent(cx: &mut TestAppContext) {
    let changes = Rc::new(RefCell::new(Vec::new()));
    let (view, cx) = cx.add_window_view(|window, cx| {
        let changes = changes.clone();
        cx.subscribe_self(move |_, event, _| {
            if let SearchEvent::HighlightChanged(key) = event {
                changes.borrow_mut().push(*key);
            }
        })
        .detach();
        Command::new(
            "Command",
            vec![
                SearchItem::new("calendar", "Calendar"),
                SearchItem::new("profile", "Profile"),
            ],
            Default::default(),
            window,
            cx,
        )
    });
    view.read_with(cx, |command, _| {
        assert_eq!(command.highlighted(), Some(&"calendar"))
    });
    assert!(changes.borrow().is_empty());
    cx.focus(&view);
    cx.simulate_keystrokes("down");
    assert_eq!(*changes.borrow(), [Some("profile")]);
}

#[gpui::test]
fn command_waits_for_navigation_without_automatic_highlight(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|window, cx| {
        Command::new(
            "Command",
            vec![
                SearchItem::new("calendar", "Calendar"),
                SearchItem::new("profile", "Profile"),
            ],
            CommandOptions {
                search: super::SearchOptions {
                    auto_highlight: Some(super::AutoHighlight::None),
                    ..Default::default()
                },
                ..Default::default()
            },
            window,
            cx,
        )
    });
    cx.focus(&view);
    view.read_with(cx, |command, _| assert_eq!(command.highlighted(), None));
    cx.simulate_keystrokes("c a l");
    view.read_with(cx, |command, _| {
        assert_eq!(command.query(), "cal");
        assert_eq!(command.highlighted(), None);
    });
    cx.simulate_keystrokes("down");
    view.read_with(cx, |command, _| {
        assert_eq!(command.highlighted(), Some(&"calendar"))
    });
}

#[gpui::test]
fn command_escape_clears_query_then_pops_page_then_propagates(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|window, cx| {
        let mut theme = SearchItem::new("theme", "Theme");
        theme.page = Some(vec![SearchItem::new("dark", "Dark")]);
        Command::new(
            "Command",
            vec![theme],
            CommandOptions {
                pages: vec!["theme"],
                ..Default::default()
            },
            window,
            cx,
        )
    });
    cx.focus(&view);
    cx.simulate_keystrokes("d a");
    let escape = |cx: &mut gpui::VisualTestContext| {
        cx.update(|window, app| {
            window.dispatch_event(
                gpui::PlatformInput::KeyDown(gpui::KeyDownEvent {
                    keystroke: Keystroke::parse("escape").unwrap(),
                    is_held: false,
                    prefer_character_input: false,
                }),
                app,
            )
        })
    };
    assert!(escape(cx).default_prevented);
    view.read_with(cx, |command, _| {
        assert_eq!(command.query(), "");
        assert_eq!(command.pages(), ["theme"]);
    });
    assert!(escape(cx).default_prevented);
    view.read_with(cx, |command, _| assert!(command.pages().is_empty()));
    let last = escape(cx);
    assert!(!last.default_prevented && last.propagate);
}

#[gpui::test]
fn command_controller_selection_event_can_cancel_the_action(cx: &mut TestAppContext) {
    let received = Rc::new(RefCell::new(Vec::new()));
    let actions = Rc::new(RefCell::new(Vec::new()));
    let (view, cx) = cx.add_window_view(|window, cx| {
        let mut command = Command::new(
            "Command",
            vec![
                SearchItem::new("profile", "Profile"),
                SearchItem::new("settings", "Settings"),
            ],
            Default::default(),
            window,
            cx,
        );
        let received = received.clone();
        command.set_select_listener(move |event| {
            assert!(!event.default_prevented());
            if *event.key() == "profile" {
                event.prevent_default();
                assert!(event.default_prevented());
            }
            received.borrow_mut().push(*event.key());
            None
        });
        let actions = actions.clone();
        command.set_action(move |key| {
            actions.borrow_mut().push(key);
            async { Ok(()) }
        });
        command
    });
    view.update(cx, |command, cx| {
        assert!(!command.run(&"profile", cx));
        assert!(actions.borrow().is_empty());
        assert!(command.run(&"settings", cx));
    });
    assert_eq!(*received.borrow(), ["profile", "settings"]);
    assert_eq!(*actions.borrow(), ["settings"]);
}

#[gpui::test]
fn command_click_cancels_unavailable_defaults(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|window, cx| {
        let mut disabled = SearchItem::new("calculator", "Calculator");
        disabled.disabled = true;
        let mut command = Command::new(
            "Command",
            vec![SearchItem::new("calendar", "Calendar"), disabled],
            Default::default(),
            window,
            cx,
        );
        command.set_action(|_| std::future::pending());
        command
    });
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    let mut click = |selector| {
        let position = cx.debug_bounds(selector).unwrap().center();
        cx.simulate_event(gpui::MouseDownEvent {
            position,
            button: gpui::MouseButton::Left,
            click_count: 1,
            ..Default::default()
        });
        cx.update(|window, app| {
            window
                .dispatch_event(
                    gpui::PlatformInput::MouseUp(gpui::MouseUpEvent {
                        position,
                        button: gpui::MouseButton::Left,
                        click_count: 1,
                        ..Default::default()
                    }),
                    app,
                )
                .default_prevented
        })
    };
    assert!(click("option-1"));
    assert!(!click("option-0"));
    assert!(click("option-0"));
    view.read_with(cx, |command, _| {
        assert!(!command.is_pending(&"calculator"));
        assert!(command.is_pending(&"calendar"));
    });
}

#[gpui::test]
fn command_controlled_query_waits_for_composition_commit(cx: &mut TestAppContext) {
    use gpui::EntityInputHandler;

    let (view, cx) = cx.add_window_view(|window, cx| {
        let mut command = Command::new(
            "Search",
            vec![
                SearchItem::new("calendar", "Calendar"),
                SearchItem::new("settings", "Settings"),
                SearchItem::new("search", "Search"),
            ],
            Default::default(),
            window,
            cx,
        );
        command.set_controlled_query("", cx);
        command.set_controlled_highlight(Some("calendar"), cx);
        command
    });
    let events = Rc::new(RefCell::new(Vec::new()));
    cx.update(|_, app| {
        let events = events.clone();
        app.subscribe(&view, move |_, event: &SearchEvent<&str>, _| {
            events.borrow_mut().push(event.clone());
        })
        .detach();
    });
    cx.focus(&view);
    let input = view.read_with(cx, |command, _| command.input.clone());
    input.update_in(cx, |input, window, cx| {
        input.replace_and_mark_text_in_range(None, "sx", None, window, cx);
    });
    assert!(events.borrow().is_empty());
    view.update(cx, |command, cx| command.set_controlled_query("set", cx));
    assert!(events.borrow().is_empty());
    input.update_in(cx, |input, window, cx| {
        input.replace_and_mark_text_in_range(None, "set", None, window, cx);
        input.unmark_text(window, cx);
    });
    assert_eq!(
        *events.borrow(),
        [SearchEvent::HighlightChanged(Some("settings"))]
    );
}

#[gpui::test]
fn command_ranks_settings_ahead_of_suggestions_without_the_separator(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|window, cx| {
        let grouped = |key, label, group: &'static str| {
            let mut item = SearchItem::new(key, label);
            item.group = Some(group.into());
            item
        };
        let mut emoji = grouped("emoji", "Search Emoji", "Suggestions");
        emoji.keywords.push("smiley".into());
        let mut command = Command::new(
            "Search",
            vec![
                grouped("calendar", "Calendar", "Suggestions"),
                emoji,
                grouped("calculator", "Calculator", "Suggestions"),
                grouped("profile", "Profile", "Settings"),
                grouped("theme", "Change theme…", "Settings"),
                grouped("settings", "Settings", "Settings"),
            ],
            Default::default(),
            window,
            cx,
        );
        command.set_separators_before(vec!["profile"], cx);
        command
    });
    view.update(cx, |command, cx| {
        assert_eq!(command.separator_rows(&command.visible()), [3]);
        command.set_query("se", cx);
        let rows = command.visible();
        assert_eq!(
            rows.iter()
                .map(|item| (item.key, item.group.as_deref()))
                .collect::<Vec<_>>(),
            [
                ("settings", Some("Settings")),
                ("emoji", Some("Suggestions"))
            ],
        );
        assert!(command.separator_rows(&rows).is_empty());
    });
}

#[gpui::test]
fn command_reveals_a_retained_highlight_after_filter_reorders_results(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|window, cx| {
        Command::new(
            "Search",
            (0..24)
                .map(|id| SearchItem::new(id, format!("Result {id}")))
                .collect(),
            Default::default(),
            window,
            cx,
        )
    });
    cx.focus(&view);
    view.update(cx, |command, cx| {
        command.set_auto_highlight(super::AutoHighlight::None, cx);
        command.highlight(Some(0), cx);
        command.set_filter(|item, _| if item.key == 0 { 1. } else { 2. }, cx);
        command.set_query("result", cx);
        assert_eq!(command.visible().last().unwrap().key, 0);
        assert_eq!(command.highlighted, Some(0));
    });
    cx.run_until_parked();
    view.read_with(cx, |command, _| {
        assert!(command.scroll.offset().y < px(0.));
    });
}

#[gpui::test]
fn command_keeps_separators_only_when_filtered_rows_keep_their_order(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|window, cx| {
        let mut command = Command::new(
            "Search",
            ["Apple", "Apricot", "Avocado", "Banana"]
                .map(|label| SearchItem::new(label, label))
                .into(),
            Default::default(),
            window,
            cx,
        );
        command.set_separators_before(vec!["Avocado"], cx);
        command
    });
    view.update(cx, |command, cx| {
        command.set_filter(
            |item, _| if item.label.starts_with('A') { 1. } else { 0. },
            cx,
        );
        command.set_query("a", cx);
        let rows = command.visible();
        assert_eq!(
            rows.iter().map(|item| item.key).collect::<Vec<_>>(),
            ["Apple", "Apricot", "Avocado"]
        );
        assert_eq!(command.separator_rows(&rows), [2]);
        command.set_filter(|item, _| if item.key == "Avocado" { 2. } else { 1. }, cx);
        let rows = command.visible();
        assert_eq!(
            rows.iter().map(|item| item.key).collect::<Vec<_>>(),
            ["Avocado", "Apple", "Apricot", "Banana"]
        );
        assert!(command.separator_rows(&rows).is_empty());
    });
}

#[gpui::test]
fn command_ranks_items_within_groups_and_moves_groups_together(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|window, cx| {
        let group = |key, label, group| {
            let mut item = SearchItem::new(key, label);
            item.group = Some(group);
            item
        };
        Command::new(
            "Search",
            vec![
                group("emoji", "Search Emoji", "Suggestions".into()),
                group("setup", "Open Setup", "Settings".into()),
                group("settings", "Settings", "Settings".into()),
                SearchItem::new("send", "Send"),
            ],
            Default::default(),
            window,
            cx,
        )
    });
    view.update(cx, |command, cx| {
        let keys = |command: &Command<&'static str>| {
            command
                .visible()
                .iter()
                .map(|item| item.key)
                .collect::<Vec<_>>()
        };
        assert_eq!(keys(command), ["emoji", "setup", "settings", "send"]);
        command.set_query("se", cx);
        assert_eq!(keys(command), ["send", "settings", "setup", "emoji"]);
    });
}

#[gpui::test]
fn command_controlled_highlight_waits_for_owner(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|window, cx| {
        let mut command = Command::new(
            "Search",
            vec![
                SearchItem::new("calendar", "Calendar"),
                SearchItem::new("profile", "Profile"),
                SearchItem::new("theme", "Theme"),
            ],
            Default::default(),
            window,
            cx,
        );
        command.set_controlled_highlight(Some("profile"), cx);
        command
    });
    let events = Rc::new(RefCell::new(Vec::new()));
    cx.update(|_, app| {
        let events = events.clone();
        app.subscribe(&view, move |_, event, _| {
            events.borrow_mut().push(event.clone())
        })
        .detach();
    });
    cx.focus(&view);
    cx.simulate_keystrokes("down");
    assert_eq!(
        *events.borrow(),
        [SearchEvent::HighlightChanged(Some("theme"))]
    );
    view.update(cx, |command, cx| {
        assert_eq!(command.highlighted(), Some(&"profile"));
        command.set_controlled_highlight(Some("theme"), cx);
        assert_eq!(command.highlighted(), Some(&"theme"));
    });
    assert_eq!(events.borrow().len(), 1);
}

#[gpui::test]
fn command_controlled_query_proposes_highlight_and_reconciles_owner_updates(
    cx: &mut TestAppContext,
) {
    for accept_query in [true, false] {
        let (view, cx) = cx.add_window_view(|window, cx| {
            let mut command = Command::new(
                "Search",
                vec![
                    SearchItem::new("calendar", "Calendar"),
                    SearchItem::new("settings", "Settings"),
                    SearchItem::new("emoji", "Choose Emoji"),
                ],
                Default::default(),
                window,
                cx,
            );
            command.set_controlled_query("", cx);
            command.set_controlled_highlight(Some("calendar"), cx);
            command
        });
        let events = Rc::new(RefCell::new(Vec::new()));
        cx.update(|_, app| {
            let events = events.clone();
            app.subscribe(&view, move |_, event, _| {
                events.borrow_mut().push(event.clone())
            })
            .detach();
        });
        view.update(cx, |command, cx| {
            command
                .input
                .update(cx, |input, cx| input.set_value("se", cx));
        });
        assert_eq!(
            *events.borrow(),
            [
                SearchEvent::QueryChanged("se".into()),
                SearchEvent::HighlightChanged(Some("settings")),
            ]
        );
        view.update(cx, |command, cx| {
            assert_eq!(command.query(), "");
            assert_eq!(command.highlighted(), Some(&"calendar"));
            if accept_query {
                command.set_controlled_query("se", cx);
            }
            command.set_controlled_highlight(Some("settings"), cx);
        });
        cx.run_until_parked();
        view.read_with(cx, |command, _| {
            assert_eq!(command.highlighted(), Some(&"settings"));
            if accept_query {
                assert_eq!(command.query(), "se");
                assert_eq!(
                    command
                        .visible()
                        .iter()
                        .map(|row| row.key)
                        .collect::<Vec<_>>(),
                    ["settings", "emoji"]
                );
            }
        });
        if accept_query {
            assert_eq!(events.borrow().len(), 2);
        } else {
            assert_eq!(
                events.borrow().last(),
                Some(&SearchEvent::HighlightChanged(Some("calendar")))
            );
        }
    }
}

#[gpui::test]
fn command_page_changes_request_controlled_query_updates(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|window, cx| {
        let mut page = SearchItem::new("git", "Git");
        page.page = Some(vec![SearchItem::new("push", "Push")]);
        let mut command = Command::new("Search", vec![page], Default::default(), window, cx);
        command.set_controlled_query("git", cx);
        command
    });
    let queries = Rc::new(RefCell::new(Vec::new()));
    cx.update(|_, app| {
        let queries = queries.clone();
        app.subscribe(&view, move |_, event, _| {
            if let SearchEvent::QueryChanged(query) = event {
                queries.borrow_mut().push(query.clone());
            }
        })
        .detach();
    });
    view.update(cx, |command, cx| {
        assert!(command.push_page("git", cx));
        assert_eq!(command.query(), "git");
        command.set_controlled_query("", cx);
        assert!(command.pop_page(cx));
        assert_eq!(command.query(), "");
    });
    assert_eq!(*queries.borrow(), ["", "git"]);
}

#[gpui::test]
fn command_controlled_unfiltered_query_waits_for_replacement_items(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|window, cx| {
        let mut command = Command::new(
            "Search",
            vec![
                SearchItem::new("calendar", "Calendar"),
                SearchItem::new("profile", "Profile"),
            ],
            super::CommandOptions {
                search: super::SearchOptions {
                    filter: Some(super::MatchMode::Unfiltered),
                    ..Default::default()
                },
                ..Default::default()
            },
            window,
            cx,
        );
        command.set_controlled_query("", cx);
        command.set_controlled_highlight(Some("profile"), cx);
        command
    });
    let events = Rc::new(RefCell::new(Vec::new()));
    cx.update(|_, app| {
        let events = events.clone();
        app.subscribe(&view, move |_, event, _| {
            events.borrow_mut().push(event.clone())
        })
        .detach();
    });
    view.update(cx, |command, cx| {
        command
            .input
            .update(cx, |input, cx| input.set_value("se", cx));
    });
    assert_eq!(*events.borrow(), [SearchEvent::QueryChanged("se".into())]);
    view.update(cx, |command, cx| {
        command.set_controlled_query("se", cx);
        command.set_items(vec![SearchItem::new("settings", "Settings")], cx);
    });
    assert_eq!(
        events.borrow().last(),
        Some(&SearchEvent::HighlightChanged(Some("settings")))
    );
}

#[gpui::test]
fn command_run_guard_cancels_the_action(cx: &mut TestAppContext) {
    let invoked = Rc::new(RefCell::new(Vec::new()));
    let (view, cx) = cx.add_window_view(|window, cx| {
        let mut command = Command::new(
            "Command",
            vec![
                SearchItem::new(1, "Profile"),
                SearchItem::new(2, "Settings"),
            ],
            Default::default(),
            window,
            cx,
        );
        command.set_select_listener(|event| {
            if *event.key() == 1 {
                event.prevent_default();
            }
            None
        });
        let invoked = invoked.clone();
        command.set_action(move |key| {
            invoked.borrow_mut().push(key);
            async { Ok(()) }
        });
        command
    });
    view.update(cx, |v, cx| {
        assert!(!v.run(&1, cx));
        assert!(!v.is_pending(&1));
        assert!(v.run(&2, cx));
    });
    assert_eq!(*invoked.borrow(), [2]);
}

#[gpui::test]
fn shortcuts_open_a_sibling_command_page(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|window, cx| {
        let mut theme = SearchItem::new(1, "Theme");
        theme.page = Some(vec![SearchItem::new(2, "Dark")]);
        let mut settings = SearchItem::new(3, "Settings");
        settings.page = Some(vec![SearchItem::new(4, "Profile")]);
        settings.shortcut = Some(Keystroke::parse("ctrl-s").unwrap());
        Command::new(
            "Menu",
            vec![theme, settings],
            Default::default(),
            window,
            cx,
        )
    });
    cx.focus(&view);
    view.update(cx, |v, cx| assert!(v.push_page(1, cx)));
    cx.simulate_keystrokes("ctrl-s");
    view.read_with(cx, |v, _| assert_eq!(v.pages(), &[3]));
}

#[gpui::test]
fn command_shortcuts_run_across_pages_and_refresh_preserves_highlight(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|window, cx| {
        let mut dark = SearchItem::new(3, "Dark");
        dark.shortcut = Some(Keystroke::parse("ctrl-d").unwrap());
        let mut theme = SearchItem::new(2, "Theme");
        theme.page = Some(vec![dark]);
        Command::new(
            "Command",
            vec![SearchItem::new(1, "Profile"), theme],
            Default::default(),
            window,
            cx,
        )
    });
    let actions = Rc::new(RefCell::new(Vec::new()));
    cx.update(|_, app| {
        let actions = actions.clone();
        app.subscribe(&view, move |_, event, _| {
            if let SearchEvent::Action(key) = event {
                actions.borrow_mut().push(*key);
            }
        })
        .detach();
    });
    cx.focus(&view);
    cx.simulate_keystrokes("ctrl-d");
    assert_eq!(*actions.borrow(), [3]);
    view.update(cx, |v, cx| {
        assert_eq!(v.highlighted(), Some(&1));
        v.set_items(
            vec![
                SearchItem::new(4, "Settings"),
                SearchItem::new(1, "Profile"),
            ],
            cx,
        );
        assert_eq!(v.highlighted(), Some(&1));
        v.set_items(vec![SearchItem::new(4, "Settings")], cx);
        assert_eq!(v.highlighted(), Some(&4));
    });
}

#[gpui::test]
fn command_can_run_shortcuts_and_restore_parent_queries(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|window, cx| {
        let mut page = SearchItem::new("git", "Git");
        let mut leaf = SearchItem::new("push", "Push");
        leaf.shortcut = Some(Keystroke::parse("ctrl-p").unwrap());
        page.page = Some(vec![leaf]);
        Command::new("Search", vec![page], Default::default(), window, cx)
    });
    let actions = Rc::new(RefCell::new(Vec::new()));
    cx.update(|_, app| {
        let actions = actions.clone();
        app.subscribe(&view, move |_, event, _| {
            if let SearchEvent::Action(key) = event {
                actions.borrow_mut().push(*key);
            }
        })
        .detach();
    });
    cx.focus(&view);
    cx.simulate_keystrokes("g enter p ctrl-p");
    view.read_with(cx, |view, _| assert_eq!(view.pages(), &["git"]));
    assert_eq!(*actions.borrow(), ["push"]);
    cx.simulate_keystrokes("escape backspace");
    view.read_with(cx, |view, _| {
        assert!(view.pages().is_empty());
        assert_eq!(view.query(), "g");
    });
}

#[gpui::test]
fn command_keyboard_wraps_skips_disabled_and_selects_best_rank(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|window, cx| {
        let mut disabled = SearchItem::new(2, "Disabled");
        disabled.disabled = true;
        Command::new(
            "Command",
            vec![
                SearchItem::new(1, "Open settings"),
                disabled,
                SearchItem::new(3, "Settings"),
            ],
            Default::default(),
            window,
            cx,
        )
    });
    cx.focus(&view);
    view.read_with(cx, |v, _| assert_eq!(v.highlighted(), Some(&1)));
    cx.simulate_keystrokes("up");
    view.read_with(cx, |v, _| assert_eq!(v.highlighted(), Some(&3)));
    cx.simulate_keystrokes("down");
    view.read_with(cx, |v, _| assert_eq!(v.highlighted(), Some(&1)));
    cx.simulate_keystrokes("s e");
    view.read_with(cx, |v, _| {
        assert_eq!(v.visible()[0].key, 3);
        assert_eq!(v.highlighted(), Some(&3));
    });
}

#[gpui::test]
fn command_failure_leaves_other_action_pending(cx: &mut TestAppContext) {
    let executor = cx.executor();
    let (view, cx) = cx.add_window_view(|window, cx| {
        let mut command = Command::new(
            "Command",
            vec![
                SearchItem::new(1, "Profile"),
                SearchItem::new(2, "Settings"),
            ],
            Default::default(),
            window,
            cx,
        );
        command.set_action(move |key| {
            let timer = executor.timer(Duration::from_millis(20));
            async move {
                if key == 2 {
                    std::future::pending::<()>().await;
                }
                timer.await;
                Err("offline".into())
            }
        });
        command
    });
    cx.focus(&view);
    cx.simulate_keystrokes("enter");
    view.update(cx, |v, cx| {
        assert!(v.is_pending(&1));
        assert!(!v.run(&1, cx));
        assert!(v.run(&2, cx));
    });
    cx.executor().advance_clock(Duration::from_millis(20));
    cx.run_until_parked();
    view.update(cx, |v, cx| {
        assert_eq!(v.action_error(), Some((&1, "offline")));
        assert!(!v.is_pending(&1));
        assert!(v.is_pending(&2));
        assert!(v.run(&1, cx));
        assert_eq!(v.action_error(), None);
    });
}
