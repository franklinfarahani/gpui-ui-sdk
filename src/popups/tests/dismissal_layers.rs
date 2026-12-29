// Cross-layer cases from dismissal.test.ts. Select and DatePicker use their mounted fixtures.
use super::*;
use crate::lists::ListItem;

const POPUP_REASONS: [ChangeReason; 3] = [
    ChangeReason::EscapeKey,
    ChangeReason::OutsidePress,
    ChangeReason::FocusOut,
];

fn check_layer_dismissal<R: PartialEq + std::fmt::Debug, Reason: Copy + std::fmt::Debug>(
    blocked: bool,
    expected: R,
    attempts: &RefCell<Vec<DismissAttemptReason>>,
    changes: &RefCell<Vec<(bool, R)>>,
    reasons: [Reason; 3],
    mut close: impl FnMut(Option<Reason>) -> (bool, bool),
) {
    if blocked {
        for reason in reasons {
            assert_eq!(close(Some(reason)), (false, true), "{reason:?}");
        }
        assert_eq!(
            *attempts.borrow(),
            [
                DismissAttemptReason::EscapeKey,
                DismissAttemptReason::OutsidePress
            ]
        );
        assert!(changes.borrow().is_empty());
        assert_eq!(close(None), (true, false));
        assert_eq!(attempts.borrow().len(), 2);
    } else {
        assert_eq!(close(Some(reasons[0])), (true, false));
        assert!(attempts.borrow().is_empty());
    }
    assert_eq!(*changes.borrow(), [(false, expected)]);
}

#[gpui::test]
fn popover_dismissal_preserves_explicit_close_and_default_escape(cx: &mut TestAppContext) {
    let (_, cx) = cx.add_window_view(|_, _| Empty);
    use crate::popover::PopoverOpenChangeReason::{EscapeKey, Imperative};
    for (blocked, expected) in [(true, Imperative), (false, EscapeKey)] {
        let attempts = Rc::new(RefCell::new(Vec::new()));
        let changes = Rc::new(RefCell::new(Vec::new()));
        let heard = attempts.clone();
        let changed = changes.clone();
        cx.update(|window, cx| {
            let popover = crate::popover::Popover::<(), String>::new(
                crate::popover::PopoverOptions {
                    default_open: true,
                    dismissible: blocked.then_some(false),
                    on_dismiss_attempt: Some(Rc::new(move |details| {
                        heard.borrow_mut().push(details.reason)
                    })),
                    on_open_change: Some(Rc::new(move |open, details| {
                        changed.borrow_mut().push((open, details.reason))
                    })),
                    ..Default::default()
                },
                window,
                cx,
            );
            let api = popover.api();
            assert!(api.is_open());
            check_layer_dismissal(
                blocked,
                expected,
                &attempts,
                &changes,
                POPUP_REASONS.map(crate::popover::PopoverOpenChangeReason::from),
                |reason| {
                    let accepted = api.set_open(
                        false,
                        PopupChangeOptions {
                            reason,
                            event: None,
                        },
                        window,
                        cx,
                    );
                    (accepted, api.is_open())
                },
            );
        });
    }
}

#[gpui::test]
fn menu_dismissal_preserves_explicit_close_and_default_escape(cx: &mut TestAppContext) {
    use crate::menu::{MenuChangeOptions, MenuOptions, create_menu_controller};
    use crate::menus::{Menu, MenuItem};

    use crate::menu::MenuOpenChangeReason::{EscapeKey, Imperative};
    for (blocked, expected) in [(true, Imperative), (false, EscapeKey)] {
        let attempts = Rc::new(RefCell::new(Vec::new()));
        let changes = Rc::new(RefCell::new(Vec::new()));
        let heard = attempts.clone();
        let changed = changes.clone();
        let api = create_menu_controller();
        let (_, view) = cx.add_window_view(|window, cx| {
            let mut options = MenuOptions {
                controller: Some(api.clone()),
                default_open: true,
                on_dismiss_attempt: Some(Rc::new(move |details| {
                    heard.borrow_mut().push(details.reason)
                })),
                on_open_change: Some(Rc::new(move |open, details| {
                    changed.borrow_mut().push((open, details.reason))
                })),
                items: vec![MenuItem::action("copy", "Copy").into()],
                ..Default::default()
            };
            if blocked {
                options.dismissible = false;
            }
            Menu::from_options("File", options, window, cx)
        });
        view.update(|window, cx| {
            assert!(api.is_open());
            check_layer_dismissal(
                blocked,
                expected,
                &attempts,
                &changes,
                POPUP_REASONS,
                |reason| {
                    let accepted = api.set_open(
                        false,
                        MenuChangeOptions {
                            reason: reason.map(Into::into),
                            event: None,
                        },
                        window,
                        cx,
                    );
                    (accepted, api.is_open())
                },
            );
        });
    }
}

#[gpui::test]
fn combobox_dismissal_preserves_explicit_close_and_default_escape(cx: &mut TestAppContext) {
    use crate::combobox::ComboboxOpenChangeReason as Open;
    use crate::combobox::{Combobox, ComboboxChangeOptions, ComboboxOptions};
    use Open::{EscapeKey, Imperative};
    for (blocked, expected) in [(true, Imperative), (false, EscapeKey)] {
        let attempts = Rc::new(RefCell::new(Vec::new()));
        let changes = Rc::new(RefCell::new(Vec::new()));
        let heard = attempts.clone();
        let changed = changes.clone();
        let (view, cx) = cx.add_window_view(|_, cx| {
            Combobox::new(
                ComboboxOptions::default()
                    .items(Rc::from([ListItem::new("a", "Apple").into()]))
                    .default_open(true)
                    .dismissible(blocked.then_some(false))
                    .on_dismiss_attempt(move |details| heard.borrow_mut().push(details.reason))
                    .on_open_change(move |open, details| {
                        changed.borrow_mut().push((*open, details.reason))
                    }),
                cx,
            )
        });
        view.update_in(cx, |combo, window, cx| {
            assert!(combo.is_open());
            check_layer_dismissal(
                blocked,
                expected,
                &attempts,
                &changes,
                [Open::EscapeKey, Open::OutsidePress, Open::FocusOut],
                |reason| {
                    let accepted = combo.set_open(
                        false,
                        ComboboxChangeOptions {
                            reason,
                            event: None,
                        },
                        window,
                        cx,
                    );
                    (accepted, combo.is_open())
                },
            );
        });
    }
}

#[gpui::test]
fn autocomplete_dismissal_preserves_explicit_close_and_default_escape(cx: &mut TestAppContext) {
    use crate::autocomplete::AutocompleteOpenChangeReason as Open;
    use crate::autocomplete::{Autocomplete, AutocompleteChangeOptions, AutocompleteOptions};
    use Open::{EscapeKey, Imperative};
    for (blocked, expected) in [(true, Imperative), (false, EscapeKey)] {
        let attempts = Rc::new(RefCell::new(Vec::new()));
        let changes = Rc::new(RefCell::new(Vec::new()));
        let heard = attempts.clone();
        let changed = changes.clone();
        let (view, cx) = cx.add_window_view(|_, cx| {
            Autocomplete::new(
                AutocompleteOptions {
                    items: Rc::from([ListItem::new("a", "Apple").into()]),
                    default_open: true,
                    dismissible: blocked.then_some(false),
                    on_dismiss_attempt: Some(Rc::new(move |details| {
                        heard.borrow_mut().push(details.reason)
                    })),
                    ..Default::default()
                }
                .on_open_change(move |open, details| {
                    changed.borrow_mut().push((*open, details.reason))
                }),
                cx,
            )
        });
        view.update_in(cx, |autocomplete, window, cx| {
            assert!(autocomplete.is_open(cx));
            check_layer_dismissal(
                blocked,
                expected,
                &attempts,
                &changes,
                [Open::EscapeKey, Open::OutsidePress, Open::FocusOut],
                |reason| {
                    let accepted = autocomplete.set_open(
                        false,
                        AutocompleteChangeOptions {
                            reason,
                            event: None,
                        },
                        window,
                        cx,
                    );
                    (accepted, autocomplete.is_open(cx))
                },
            );
        });
    }
}
