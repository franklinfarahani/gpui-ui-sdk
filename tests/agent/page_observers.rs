use gpui::{AppContext, TestAppContext};
use gpui_ui_sdk::{
    agent::{Access, AgentCheckbox},
    forms::CheckedState,
    kernel::ChangeSource,
    page::{AgentStep, HistoryOptions, create_agent, create_history, describe_entry},
};
use serde_json::json;
use std::{cell::RefCell, rc::Rc};

#[gpui::test]
async fn page_history_observes_checkbox_timeline_and_releases_listeners(cx: &mut TestAppContext) {
    let cx = cx.add_empty_window();
    let snapshots = Rc::new(RefCell::new(Vec::new()));
    let (page, wifi, bluetooth, history, observer) = cx.update(|_, cx| {
        let page = create_agent(Default::default(), cx);
        let wifi = cx.new(|cx| AgentCheckbox::new("Wi-Fi", Default::default(), cx));
        let bluetooth = cx.new(|cx| AgentCheckbox::new("Bluetooth", Default::default(), cx));
        page.entity().update(cx, |agent, cx| {
            agent.track(&wifi, Access::Interactive, cx);
            agent.track(&bluetooth, Access::Interactive, cx);
        });
        let history = create_history(
            &page,
            HistoryOptions {
                keys: vec!["checked".into()],
                ..Default::default()
            },
            cx,
        );
        let seen = snapshots.clone();
        let observer = cx.observe(&history, move |history, cx| {
            let history = history.read(cx);
            seen.borrow_mut().push((
                history.position(),
                history
                    .entries()
                    .iter()
                    .map(|entry| entry.reverted)
                    .collect::<Vec<_>>(),
            ));
        });
        (page, wifi, bluetooth, history, observer)
    });
    wifi.update(cx, |wifi, cx| {
        assert!(wifi.set_checked(CheckedState::Checked, cx))
    });
    cx.update(|_, cx| {
        page.act(
            &[AgentStep {
                r#ref: "Bluetooth".into(),
                action: "setChecked".into(),
                args: vec![json!(true)],
            }],
            cx,
        )
        .unwrap();
    });
    cx.update(|_, cx| {
        let history = history.read(cx);
        assert_eq!(history.position(), 2);
        assert_eq!(
            history
                .entries()
                .iter()
                .map(|entry| (
                    entry.label.as_str(),
                    entry.value.clone(),
                    entry.previous.clone(),
                    entry.source
                ))
                .collect::<Vec<_>>(),
            [
                (
                    "Wi-Fi",
                    json!(true),
                    json!(false),
                    ChangeSource::Programmatic
                ),
                ("Bluetooth", json!(true), json!(false), ChangeSource::Agent),
            ]
        );
        assert_eq!(
            history
                .entries()
                .iter()
                .map(describe_entry)
                .collect::<Vec<_>>(),
            ["You set Wi-Fi to true", "Agent set Bluetooth to true"],
        );
    });
    let states = |cx: &gpui::App| [wifi.read(cx).checked(), bluetooth.read(cx).checked()];
    for (position, checked) in [(0, CheckedState::Unchecked), (2, CheckedState::Checked)] {
        let seek = history.update(cx, |history, cx| history.seek(position, cx));
        assert!(seek.await.is_empty());
        cx.update(|_, cx| {
            assert_eq!(states(cx), [checked, checked]);
            assert_eq!(history.read(cx).position(), position);
            assert_eq!(history.read(cx).entries().len(), 2);
        });
    }
    let undo = history.update(cx, |history, cx| {
        history.undo_source(ChangeSource::Agent, cx)
    });
    assert!(undo.await.is_empty());
    cx.update(|_, cx| {
        assert_eq!(states(cx), [CheckedState::Checked, CheckedState::Unchecked]);
        let history = history.read(cx);
        assert!(!history.entries()[0].reverted);
        assert!(history.entries()[1].reverted);
    });
    history.update(cx, |history, cx| history.clear(cx));
    assert_eq!(
        *snapshots.borrow(),
        [
            (1, vec![false]),
            (2, vec![false, false]),
            (0, vec![false, false]),
            (2, vec![false, false]),
            (2, vec![false, true]),
            (0, vec![]),
        ]
    );
    drop(observer);
    wifi.update(cx, |wifi, cx| {
        assert!(wifi.set_checked(CheckedState::Unchecked, cx))
    });
    assert_eq!(snapshots.borrow().len(), 6);
    cx.update(|_, cx| assert_eq!(history.read(cx).entries().len(), 1));
    history.update(cx, |history, _| history.destroy());
    wifi.update(cx, |wifi, cx| {
        assert!(wifi.set_checked(CheckedState::Checked, cx))
    });
    cx.update(|_, cx| assert_eq!(history.read(cx).entries().len(), 1));
}

#[gpui::test]
fn scoped_observation_follows_registered_sections_even_behind_a_closed_parent(
    cx: &mut TestAppContext,
) {
    use gpui_ui_sdk::{
        agent::Observation,
        page::{element_of, observe},
    };
    let scoped = Rc::new(RefCell::new(Vec::new()));
    let visible = Rc::new(RefCell::new(Vec::new()));
    let (page, parent, admin, target, history, _scoped, _visible) = cx.update(|cx| {
        let page = create_agent(Default::default(), cx);
        let parent = cx.new(|_| super::Disclosure::new("Settings", false));
        let admin = cx.new(|cx| AgentCheckbox::new("Make admin", Default::default(), cx));
        let target = page.entity().update(cx, |a, cx| {
            let owner = a.track(&parent, Access::Interactive, cx);
            let target = a.track_in_row(&admin, Access::Interactive, "Alice", cx);
            a.place_behind(&target, &owner, json!(true), "Settings > Team", cx)
                .unwrap();
            target
        });
        let within = Some("Settings".to_owned());
        let history = create_history(
            &page,
            HistoryOptions {
                within: within.clone(),
                ..Default::default()
            },
            cx,
        );
        let events = scoped.clone();
        let scoped = observe(
            &page,
            Observation::Committed,
            within,
            move |c, _| events.borrow_mut().push(c.clone()),
            cx,
        );
        let events = visible.clone();
        let visible = page.subscribe(
            move |c, _| {
                if c.key == "checked" {
                    events.borrow_mut().push(c.clone())
                }
            },
            cx,
        );
        (page, parent, admin, target, history, scoped, visible)
    });
    admin.update(cx, |c, cx| {
        assert!(c.set_checked(CheckedState::Checked, cx))
    });
    assert!(visible.borrow().is_empty());
    assert_eq!(scoped.borrow().len(), 1);
    cx.update(|cx| {
        assert_eq!(history.read(cx).entries().len(), 1);
        assert_eq!(element_of(&page, &target, cx), None);
        assert!(!parent.read(cx).is_open());
    });
    parent.update(cx, |p, cx| p.set_open(true, cx));
    admin.update(cx, |c, cx| {
        assert!(c.set_checked(CheckedState::Unchecked, cx))
    });
    assert_eq!(visible.borrow().as_slice(), &scoped.borrow()[1..]);
    assert_eq!(scoped.borrow().len(), 2);
    cx.update(|cx| {
        let snapshot = page.snapshot(cx);
        let control = snapshot.iter().find(|c| c.r#ref == target).unwrap();
        assert_eq!(control.label, "Make admin");
        assert_eq!(control.row.as_deref(), Some("Alice"));
        let change = &scoped.borrow()[1];
        assert_eq!(change.row, control.row);
        assert_eq!(change.label, control.label);
        assert_eq!(change.id, admin.entity_id());
        assert_eq!(element_of(&page, &target, cx), Some(change.id));
    });
    page.entity()
        .update(cx, |a, cx| a.place(&target, "Settings backup", true, cx));
    admin.update(cx, |c, cx| {
        assert!(c.set_checked(CheckedState::Checked, cx))
    });
    assert_eq!(scoped.borrow().len(), 2);
    assert_eq!(visible.borrow().len(), 2);
    cx.update(|cx| assert_eq!(history.read(cx).entries().len(), 2));
}

#[gpui::test]
fn page_history_follows_the_original_registry_across_clones(cx: &mut TestAppContext) {
    use gpui_ui_sdk::{agent::AgentSwitch, page::AgentActOptions};

    let (page, control, history, step) = cx.update(|cx| {
        let page = create_agent(Default::default(), cx);
        let control = cx.new(|cx| AgentSwitch::new("Alerts", Default::default(), cx));
        let id = page.entity().update(cx, |registry, cx| {
            registry.track(&control, Access::Interactive, cx)
        });
        let history = create_history(&page.clone(), HistoryOptions::default(), cx);
        let step = AgentStep {
            r#ref: id,
            action: "setChecked".into(),
            args: vec![json!(true)],
        };
        let (abort, signal) = futures_channel::oneshot::channel();
        abort.send(()).unwrap();
        let failure = page
            .act_with_options(
                std::slice::from_ref(&step),
                AgentActOptions {
                    signal: Some(signal),
                },
                cx,
            )
            .unwrap_err();
        assert_eq!(failure.step, 0);
        assert!(failure.message.contains("cancelled"));
        assert!(!control.read(cx).checked());
        (page, control, history, step)
    });

    cx.update(|cx| {
        assert!(history.read(cx).entries().is_empty());
        let changes = page.act(std::slice::from_ref(&step), cx).unwrap();
        assert_eq!(changes[0].key, "checked");
        assert_eq!(changes[0].value, true);
    });
    cx.update(|cx| {
        let history = history.read(cx);
        assert_eq!(history.position(), 1);
        let [entry] = history.entries() else {
            panic!("expected one page history entry");
        };
        assert_eq!(entry.r#ref, step.r#ref);
        assert_eq!(entry.previous, false);
        assert_eq!(entry.value, true);
        assert_eq!(entry.source, ChangeSource::Agent);
        let (journal, cursor) = page.entity().read(cx).history();
        assert!(journal.is_empty());
        assert_eq!(cursor, 0);
    });
    history.update(cx, |history, cx| history.clear(cx));
    cx.update(|cx| {
        assert_eq!(history.read(cx).position(), 0);
        assert!(history.read(cx).entries().is_empty());
        assert!(control.read(cx).checked());
    });
}
