use super::*;
use crate::menu::{MenuTrigger, create_menu_controller};
use crate::overlays::{OverlayHost, Popup};
use gpui::{KeyUpEvent, Keystroke, PlatformInput, TestAppContext};

#[gpui::test]
fn focused_menu_buttons_open_with_enter_inside_a_dialog(cx: &mut TestAppContext) {
    for (detached, modal) in [
        (false, MenubarModal::Pointer),
        (true, MenubarModal::Pointer),
        (false, MenubarModal::Full),
        (true, MenubarModal::Full),
    ] {
        let (host, cx) = cx.add_window_view(OverlayHost::empty);
        let controller = create_menu_controller();
        let (dialog, other) = cx.update(|window, cx| {
            window.activate_window();
            let menu = cx.new(|cx| {
                let menu = Menu::new(
                    "File",
                    vec![MenuItem::action("save", "Save").into()],
                    window,
                    cx,
                )
                .modal(modal)
                .controller(controller.clone(), cx);
                if detached {
                    menu.external_triggers()
                } else {
                    menu
                }
            });
            let other = cx.focus_handle().tab_stop(true);
            let stop = other.clone();
            let button = controller.clone();
            let popup = Popup::centered("Editor", Role::Dialog, move |window, cx| {
                div()
                    .child(div().track_focus(&stop).child("Other"))
                    .when(detached, |body| {
                        body.child(
                            MenuTrigger::new(Default::default(), |_| div().child("File"))
                                .bind("file", "File", &button, window, cx),
                        )
                    })
                    .child(menu.clone())
                    .into_any_element()
            });
            let (dialog, _) = host.update(cx, |host, cx| host.open(popup, window, cx));
            (dialog, other)
        });
        cx.run_until_parked();
        crate::testing::settle(cx);
        cx.update(|window, cx| {
            other.focus(window, cx);
            drop(controller.open(
                crate::menu::MenuOpenOptions {
                    event: Some(InputEvent::Key(KeyDownEvent {
                        keystroke: Keystroke::parse("ctrl-j").unwrap(),
                        is_held: false,
                        prefer_character_input: false,
                    })),
                    ..Default::default()
                },
                window,
                cx,
            ));
        });
        crate::testing::settle(cx);
        cx.update(|w, cx| assert!(controller.popup_element(cx).unwrap().focus.is_focused(w)));
        cx.simulate_keystrokes("escape");
        crate::testing::settle(cx);
        cx.update(|w, cx| assert!(controller.trigger_element(cx).unwrap().focus.is_focused(w)));
        assert_eq!(host.read_with(cx, |host, _| host.top()), Some(dialog));
        for settle_after_focus in [true, false] {
            // Paint with a different focused element to start both cases from
            // the same state.
            cx.update(|window, cx| {
                other.focus(window, cx);
                window.draw(cx).clear(cx);
            });
            cx.run_until_parked();
            cx.update(|window, cx| {
                let trigger = controller.trigger_element(cx).unwrap().focus;
                trigger.focus(window, cx);
                assert!(trigger.is_focused(window));
                if settle_after_focus {
                    window.draw(cx).clear(cx);
                }
                let keystroke = Keystroke::parse("enter").unwrap();
                window.dispatch_keystroke(keystroke.clone(), cx);
                assert!(controller.is_open(), "Enter activates on key-down");
                window.dispatch_event(PlatformInput::KeyUp(KeyUpEvent { keystroke }), cx);
            });
            cx.run_until_parked();
            assert!(
                controller.is_open(),
                "Enter should open the focused trigger (detached={detached}, settled={settle_after_focus})"
            );
            cx.update(|window, cx| window.draw(cx).clear(cx));
            cx.run_until_parked();
            if modal == MenubarModal::Full {
                crate::testing::settle(cx);
                cx.update(|w, cx| other.focus(w, cx));
                crate::testing::settle(cx);
                cx.update(|w, cx| {
                    assert!(controller.popup_element(cx).unwrap().focus.is_focused(w))
                });
            }
            cx.simulate_keystrokes("escape");
            assert!(!controller.is_open());
            assert_eq!(host.read_with(cx, |host, _| host.top()), Some(dialog));
        }
    }
}
