use super::*;
use crate::kernel::ChangeSource;
use crate::menu::{
    MenuContextTrigger, MenuContextTriggerProps, MenuOpenOptions, MenuOptions,
    create_menu_controller,
};
use crate::testing::mount;
use futures_util::FutureExt;
use gpui::TestAppContext;

#[gpui::test]
fn context_key_delivers_payload_and_waits_for_controlled_owner(cx: &mut TestAppContext) {
    let controller = create_menu_controller();
    let veto = Rc::new(Cell::new(true));
    let proposals = Rc::new(RefCell::new(Vec::new()));
    let payloads = Rc::new(RefCell::new(Vec::new()));
    let completions = Rc::new(RefCell::new(Vec::new()));
    let mut view = mount(cx, |window, cx| {
        Menu::from_options(
            "Context",
            MenuOptions {
                controller: Some(controller.clone()),
                open: Some(false),
                items: vec![MenuItem::action("copy", "Copy").into()],
                on_open_change: Some(Rc::new({
                    let veto = veto.clone();
                    let proposals = proposals.clone();
                    move |open, details| {
                        let Some(InputEvent::Key(event)) = &details.event else {
                            panic!("expected a keyboard event");
                        };
                        assert_eq!(details.source, ChangeSource::Keyboard);
                        if open {
                            assert_eq!(details.reason, MenuOpenChangeReason::TriggerPress);
                            assert_eq!(event.keystroke.key, "f10");
                            assert!(event.keystroke.modifiers.shift);
                        } else {
                            assert_eq!(details.reason, MenuOpenChangeReason::EscapeKey);
                            assert_eq!(event.keystroke.key, "escape");
                        }
                        proposals.borrow_mut().push(open);
                        if veto.get() {
                            details.cancel();
                        }
                    }
                })),
                on_payload_change: Some(Rc::new({
                    let payloads = payloads.clone();
                    move |payload, details| {
                        assert_eq!(details.reason, MenuPayloadChangeReason::TriggerPress);
                        assert_eq!(details.source, ChangeSource::Keyboard);
                        let Some(InputEvent::Key(event)) = &details.event else {
                            panic!("expected the context key on the payload proposal");
                        };
                        assert_eq!(event.keystroke.key, "f10");
                        assert!(event.keystroke.modifiers.shift);
                        payloads.borrow_mut().push(payload.cloned());
                    }
                })),
                on_open_change_complete: Some(Rc::new({
                    let completions = completions.clone();
                    move |open| completions.borrow_mut().push(open)
                })),
                ..Default::default()
            },
            window,
            cx,
        )
        .context_trigger(MenuContextTrigger::new(
            MenuContextTriggerProps {
                payload: Some("selection".into()),
                ..Default::default()
            },
            |_| div().size(px(60.)).child("Selected text"),
        ))
    });
    let root = view.root().clone();
    view.context().update(|window, cx| {
        window.activate_window();
        root.read(cx).focus_handle(cx).focus(window, cx);
    });
    view.settle();

    view.keys("shift-f10");
    view.settle();
    assert_eq!(*proposals.borrow(), [true]);
    assert_eq!(*payloads.borrow(), [Some("selection".into()), None]);
    assert_eq!(controller.get_payload(), None);
    assert!(!controller.is_open());
    assert!(completions.borrow().is_empty());
    assert!(view.read(|menu, _, _| menu.highlighted().is_none()));

    veto.set(false);
    view.keys("shift-f10");
    view.settle();
    assert_eq!(*proposals.borrow(), [true, true]);
    assert_eq!(controller.get_payload(), Some("selection".into()));
    assert!(!controller.is_open());
    assert!(completions.borrow().is_empty());
    assert!(view.read(|menu, _, _| menu.highlighted().is_none()));
    root.update(view.context(), |menu, cx| {
        menu.set_controlled_open(true, cx)
    });
    view.settle();
    assert!(controller.is_open());
    assert_eq!(*completions.borrow(), [true]);
    view.read(|menu, window, cx| {
        assert!(menu.focus_handle(cx).is_focused(window));
        assert_eq!(menu.highlighted().unwrap().value, "copy");
    });

    let result = view.context().update(|window, cx| {
        controller.open(
            MenuOpenOptions {
                focus: MenuInitialFocus::None,
                ..Default::default()
            },
            window,
            cx,
        )
    });
    let mut result = std::pin::pin!(result);
    veto.set(true);
    view.keys("escape");
    view.settle();
    assert!(controller.is_open());
    assert!(result.as_mut().now_or_never().is_none());

    veto.set(false);
    view.keys("escape");
    view.settle();
    assert!(controller.is_open());
    assert!(result.as_mut().now_or_never().is_none());
    assert_eq!(*proposals.borrow(), [true, true, false, false]);
    assert_eq!(*completions.borrow(), [true]);
    root.update(view.context(), |menu, cx| {
        menu.set_controlled_open(false, cx)
    });
    view.settle();
    assert!(!controller.is_open());
    assert_eq!(*completions.borrow(), [true, false]);
    let result = result.now_or_never().unwrap();
    assert_eq!(
        result.reason,
        PopupResultReason::Closed(MenuOpenChangeReason::EscapeKey)
    );
    assert_eq!(result.source, ChangeSource::Keyboard);
    assert_eq!(result.return_value, None);
}
