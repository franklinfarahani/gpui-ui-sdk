use super::*;
#[cfg(debug_assertions)]
use crate::styled_select::SelectionChanged;
use crate::{navigation::Item, styled_select::Select};
use gpui::VisualTestContext;
#[cfg(debug_assertions)]
use gpui::{ScrollDelta, ScrollSource, TouchPhase};
use serde_json::Value;

fn fruit(window: &mut Window, cx: &mut Context<Select>) -> Select {
    Select::new(
        "Fruit",
        ["Pear", "Plum"].map(Item::new).into(),
        None,
        window,
        cx,
    )
}

fn assert_fruit_tree(cx: &mut VisualTestContext, value: &str, options: &[&str]) -> Value {
    fn visit<'a>(
        tree: &'a Value,
        id: &str,
        editor: bool,
        list: bool,
        values: &mut Vec<&'a str>,
        rows: &mut Vec<&'a str>,
    ) {
        let node = &tree["nodes"][id];
        let aria = &node["aria"];
        let label = aria["label"].as_str().unwrap_or_default();
        let role = aria["role"].as_str().unwrap_or_default();
        let editor = editor || (role == "Dialog" && label == "Editor");
        let list = list || (role == "ListBox" && label == "Fruit");
        match role {
            "ComboBox" if label == "Fruit" => {
                assert!(editor, "Fruit trigger is outside Editor");
                values.push(aria["value"].as_str().unwrap());
            }
            "ListBox" => assert!(editor && list, "Fruit list is outside Editor"),
            "ListBoxOption" => {
                assert!(editor && list);
                rows.push(label);
            }
            _ => {}
        }
        for child in node["children"].as_array().into_iter().flatten() {
            visit(tree, child.as_str().unwrap(), editor, list, values, rows);
        }
    }
    let json = cx.update(|window, _| window.debug_a11y_tree_json().unwrap());
    let tree: Value = serde_json::from_str(&json).unwrap();
    let (mut values, mut rows) = (Vec::new(), Vec::new());
    visit(
        &tree,
        tree["root"].as_str().unwrap(),
        false,
        false,
        &mut values,
        &mut rows,
    );
    assert_eq!(values, [value]);
    assert_eq!(rows, options);
    tree
}

fn assert_focused_label(tree: &Value, label: &str) {
    let focused = tree["gpui_focus"]
        .as_str()
        .unwrap_or_else(|| panic!("expected focus on {label} in {tree}"));
    assert_eq!(tree["nodes"][focused]["aria"]["label"], label, "{tree}");
}

#[cfg(debug_assertions)]
#[gpui::test]
fn scrollable_dialog_select_options_belong_to_editor_and_receive_clicks_outside(
    cx: &mut TestAppContext,
) {
    let (host, cx) = cx.add_window_view(OverlayHost::empty);
    cx.update(|window, _| window.activate_window());
    let background = cx.update(|window, cx| {
        let page = cx.new(|cx| {
            Select::new(
                "Background",
                ["Red", "Blue"].map(Item::new).into(),
                Some(1),
                window,
                cx,
            )
        });
        page.read(cx).focus_handle(cx).focus(window, cx);
        host.update(cx, |host, cx| host.set_page(page.clone(), cx));
        page
    });
    let changes = Rc::new(RefCell::new(Vec::new()));
    let (id, dialog, picker) = cx.update(|window, cx| {
        let picker = cx.new(|cx| fruit(window, cx));
        let observed = changes.clone();
        cx.subscribe(&picker, move |_, change: &SelectionChanged, _| {
            observed.borrow_mut().push(change.0)
        })
        .detach();
        let child = picker.clone();
        let (id, dialog) = host.update(cx, |host, cx| {
            host.open(
                Dialog::build("Editor", move |_, _| {
                    div()
                        .id("scroll")
                        .overflow_y_scroll()
                        .w(px(200.))
                        .h(px(80.))
                        .child(div().h(px(100.)))
                        .child(div().debug_selector(|| "fruit".into()).child(child.clone()))
                        .into_any_element()
                }),
                window,
                cx,
            )
        });
        (id, dialog, picker)
    });
    cx.simulate_accessibility_activation();
    let bounds = dialog.read_with(cx, |d, _| d.mounted.as_ref().unwrap().bounds.get().unwrap());
    let before = cx.debug_bounds("fruit").unwrap().top();
    cx.simulate_event(ScrollEvent {
        position: bounds.center(),
        delta: ScrollDelta::Pixels(point(px(0.), px(-100.))),
        modifiers: Modifiers::default(),
        touch_phase: TouchPhase::Moved,
        source: ScrollSource::Pointer,
    });
    cx.run_until_parked();
    let trigger = cx.debug_bounds("fruit").unwrap();
    assert!(trigger.top() < before);
    assert_fruit_tree(cx, "Fruit", &[]);
    cx.simulate_click(trigger.center(), Modifiers::default());
    assert_fruit_tree(cx, "Fruit", &["Pear", "Plum"]);
    let row = cx.debug_bounds("select-option-0").unwrap();
    cx.simulate_click(
        point(row.center().x, row.top() - px(2.)),
        Modifiers::default(),
    );
    assert!(picker.read_with(cx, |s, _| s.is_open()));
    cx.simulate_keystrokes("escape");
    assert_eq!(host.read_with(cx, |h, _| h.top()), Some(id));
    assert_fruit_tree(cx, "Fruit", &[]);
    cx.update(|window, cx| assert!(picker.read(cx).focus_handle(cx).is_focused(window)));
    cx.simulate_click(trigger.center(), Modifiers::default());
    assert_fruit_tree(cx, "Fruit", &["Pear", "Plum"]);
    let pear = cx.debug_bounds("select-option-0").unwrap().center();
    let plum = cx.debug_bounds("select-option-1").unwrap();
    let viewport = cx.update(|window, _| window.viewport_size());
    assert!(pear.y > trigger.bottom() && !bounds.contains(&pear));
    assert!(plum.bottom() <= viewport.height && plum.right() <= viewport.width);
    cx.simulate_click(pear, Modifiers::default());
    assert_eq!(*changes.borrow(), [Some(0)]);
    assert_eq!(picker.read_with(cx, |s, _| s.selected()), Some(0));
    assert_eq!(background.read_with(cx, |s, _| s.selected()), Some(1));
    assert_eq!(host.read_with(cx, |h, _| h.top()), Some(id));
    assert_fruit_tree(cx, "Pear", &[]);
}

fn open_picker_dialog(
    host: &Entity<OverlayHost>,
    picker: &Entity<Select>,
    modality: Modality,
    cx: &mut VisualTestContext,
) {
    cx.update(|window, cx| {
        let control = picker.clone();
        host.update(cx, |host, cx| {
            host.open(
                Dialog::build("Editor", move |_, _| {
                    div().w(px(200.)).child(control.clone()).into_any_element()
                })
                .modality(modality),
                window,
                cx,
            );
        });
    });
    settle_dialog(cx);
    if modality != Modality::Modal {
        cx.focus(picker);
    }
}

#[gpui::test]
fn only_searchable_select_wraps_to_its_trigger_when_search_closes(cx: &mut TestAppContext) {
    for modality in [Modality::Modal, Modality::NonModal] {
        let (host, cx) = cx.add_window_view(OverlayHost::empty);
        cx.update(|window, _| window.activate_window());
        let picker = cx.update(|window, cx| {
            cx.new(|cx| {
                let mut picker = fruit(window, cx)
                    .with_popup_focus(crate::styled_select::SelectInitialFocus::Option(1), None);
                picker.enable_search("Search fruit", true, window, cx);
                picker
            })
        });
        open_picker_dialog(&host, &picker, modality, cx);
        for key in ["tab", "shift-tab"] {
            // Shift+Tab from the initially focused option reaches search.
            cx.simulate_keystrokes("enter shift-tab p l");
            assert_eq!(picker.read_with(cx, |s, _| s.query().to_owned()), "pl");
            cx.simulate_keystrokes(key);
            cx.update(|window, cx| {
                assert!(
                    picker.read(cx).focus_handle(cx).is_focused(window),
                    "{modality:?} {key}"
                )
            });
            assert!(!picker.read_with(cx, |s, _| s.is_open()));
        }
    }
}

fn open_between_neighbors(
    host: &Entity<OverlayHost>,
    picker: &Entity<Select>,
    cx: &mut VisualTestContext,
) -> (FocusHandle, FocusHandle) {
    let neighbors = cx.update(|window, cx| {
        let before = cx.focus_handle().tab_stop(true);
        let after = cx.focus_handle().tab_stop(true);
        let controls = (before.clone(), picker.clone(), after.clone());
        host.update(cx, |host, cx| {
            host.open(
                Dialog::build("Editor", move |_, _| {
                    div()
                        .w(px(200.))
                        .child(div().track_focus(&controls.0).child("Before"))
                        .child(controls.1.clone())
                        .child(div().track_focus(&controls.2).child("After"))
                        .into_any_element()
                }),
                window,
                cx,
            );
        });
        (before, after)
    });
    settle_dialog(cx);
    neighbors
}

#[gpui::test]
fn dialog_tabs_from_search_and_select_all_follow_the_trigger_after_filtering(
    cx: &mut TestAppContext,
) {
    let (host, cx) = cx.add_window_view(OverlayHost::empty);
    cx.update(|window, _| window.activate_window());
    let picker = cx.update(|window, cx| {
        cx.new(|cx| {
            let items = ["Pear", "Plum"].map(Item::new);
            let mut picker = Select::multiple("Fruit", items.into(), &[], window, cx);
            picker.show_select_all(true, cx);
            picker
        })
    });
    let (before, after) = open_between_neighbors(&host, &picker, cx);
    cx.simulate_accessibility_activation();
    for (key, target) in [("tab", &after), ("shift-tab", &before)] {
        cx.focus(&picker);
        cx.simulate_keystrokes("enter shift-tab");
        let tree = assert_fruit_tree(cx, "Fruit", &["Pear", "Plum"]);
        assert_focused_label(&tree, "Select all");
        cx.simulate_keystrokes(key);
        cx.update(|window, _| assert!(target.is_focused(window), "{key} from Select all"));
        assert!(!picker.read_with(cx, |s, _| s.is_open()));
    }
    cx.update(|window, cx| {
        picker.update(cx, |s, cx| {
            s.show_select_all(false, cx);
            s.enable_search("Search fruit", true, window, cx);
        })
    });
    for (key, target) in [("tab", &after), ("shift-tab", &before)] {
        cx.focus(&picker);
        cx.simulate_keystrokes("enter p l");
        assert_fruit_tree(cx, "Fruit", &["Plum"]);
        cx.simulate_keystrokes(key);
        cx.update(|window, _| assert!(target.is_focused(window), "{key} from search"));
        assert!(!picker.read_with(cx, |s, _| s.is_open()));
    }
    picker.update(cx, |s, cx| {
        s.show_select_all(true, cx);
        s.set_groups(
            vec![crate::styled_select::OptionGroup {
                label: "Seasonal".into(),
                items: 0..2,
            }],
            cx,
        );
    });
    for (key, target) in [("tab", &after), ("shift-tab", &before)] {
        cx.focus(&picker);
        cx.simulate_keystrokes("enter p l");
        for label in ["Select all", "Select all in Seasonal"] {
            cx.simulate_keystrokes("tab");
            let tree = assert_fruit_tree(cx, "Fruit", &["Plum"]);
            assert_focused_label(&tree, label);
        }
        if key == "shift-tab" {
            cx.simulate_keystrokes("shift-tab shift-tab u");
            assert_eq!(picker.read_with(cx, |s, _| s.query().to_owned()), "plu");
        }
        cx.simulate_keystrokes(key);
        cx.update(|window, _| assert!(target.is_focused(window), "{key} from panel"));
        assert!(!picker.read_with(cx, |s, _| s.is_open()));
    }
}

#[gpui::test]
fn escape_restores_select_then_dialog_openers_after_reopening(cx: &mut TestAppContext) {
    let (host, cx) = cx.add_window_view(|window, cx| {
        let page = cx.new(|cx| Page {
            focus: cx.focus_handle(),
            presses: Rc::new(Cell::new(0)),
        });
        page.read(cx).focus.clone().focus(window, cx);
        OverlayHost::new(page, window, cx)
    });
    cx.update(|window, _| window.activate_window());
    let (original, parent, opener, picker) = cx.update(|window, cx| {
        let original = window.focused(cx).unwrap();
        let opener = cx.focus_handle().tab_stop(true);
        let button = opener.clone();
        let parent = host.update(cx, |host, cx| {
            host.open(
                Dialog::build("Settings", move |_, _| {
                    div().track_focus(&button).child("Edit").into_any_element()
                }),
                window,
                cx,
            )
            .0
        });
        (original, parent, opener, cx.new(|cx| fruit(window, cx)))
    });
    settle_dialog(cx);
    cx.simulate_accessibility_activation();
    for _ in 0..2 {
        let child = cx.update(|window, cx| {
            assert!(opener.is_focused(window));
            let control = picker.clone();
            host.update(cx, |host, cx| {
                host.open_child(
                    parent,
                    Dialog::build("Editor", move |_, _| {
                        div().w(px(200.)).child(control.clone()).into_any_element()
                    }),
                    window,
                    cx,
                )
                .unwrap()
                .0
            })
        });
        settle_dialog(cx);
        cx.update(|window, cx| assert!(picker.read(cx).focus_handle(cx).is_focused(window)));
        cx.simulate_keystrokes("tab");
        cx.update(|window, cx| assert!(picker.read(cx).focus_handle(cx).is_focused(window)));
        cx.simulate_keystrokes("shift-tab");
        cx.update(|window, cx| assert!(picker.read(cx).focus_handle(cx).is_focused(window)));
        for key in ["tab", "shift-tab"] {
            cx.simulate_keystrokes("enter");
            assert_fruit_tree(cx, "Fruit", &["Pear", "Plum"]);
            cx.simulate_keystrokes(key);
            assert_fruit_tree(cx, "Fruit", &[]);
            cx.update(|window, cx| {
                assert!(picker.read(cx).focus_handle(cx).is_focused(window), "{key}")
            });
        }
        cx.simulate_keystrokes("enter down");
        let tree = assert_fruit_tree(cx, "Fruit", &["Pear", "Plum"]);
        assert_focused_label(&tree, "Plum");
        cx.simulate_keystrokes("escape");
        assert_eq!(host.read_with(cx, |h, _| h.top()), Some(child));
        assert_fruit_tree(cx, "Fruit", &[]);
        cx.update(|window, cx| assert!(picker.read(cx).focus_handle(cx).is_focused(window)));
        cx.simulate_keystrokes("escape");
        assert_eq!(host.read_with(cx, |h, _| h.top()), Some(parent));
        cx.update(|window, _| assert!(opener.is_focused(window)));
    }
    cx.simulate_keystrokes("escape");
    assert_eq!(host.read_with(cx, |h, _| h.top()), None);
    cx.update(|window, _| assert!(original.is_focused(window)));
}

struct BackgroundStops(Vec<FocusHandle>);

impl Render for BackgroundStops {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().children(
            self.0
                .iter()
                .map(|stop| div().track_focus(stop).child("Page")),
        )
    }
}

#[gpui::test]
fn dialog_tabs_wrap_from_open_selects_with_many_background_stops(cx: &mut TestAppContext) {
    let (host, cx) = cx.add_window_view(|window, cx| {
        let page = cx.new(|cx| {
            BackgroundStops((0..128).map(|_| cx.focus_handle().tab_stop(true)).collect())
        });
        page.read(cx).0[0].clone().focus(window, cx);
        OverlayHost::new(page, window, cx)
    });
    cx.update(|window, _| window.activate_window());
    let (first, last) = cx.update(|window, cx| {
        let first = cx.new(|cx| fruit(window, cx));
        let last = cx.new(|cx| Select::new("Colour", vec![Item::new("Red")], None, window, cx));
        let controls = [first.clone(), last.clone()];
        host.update(cx, |host, cx| {
            host.open(
                Dialog::build("Editor", move |_, _| {
                    div()
                        .w(px(200.))
                        .children(controls.clone())
                        .into_any_element()
                }),
                window,
                cx,
            );
        });
        (first, last)
    });
    settle_dialog(cx);
    for (key, target) in [
        ("tab", &last),
        ("tab", &first),
        ("shift-tab", &last),
        ("shift-tab", &first),
    ] {
        cx.simulate_keystrokes(key);
        cx.update(|window, cx| {
            assert!(target.read(cx).focus_handle(cx).is_focused(window), "{key}")
        });
    }
    for (from, key, target) in [(&first, "shift-tab", &last), (&last, "tab", &first)] {
        cx.simulate_keystrokes("enter");
        assert!(from.read_with(cx, |s, _| s.is_open()));
        cx.simulate_keystrokes(key);
        cx.update(|window, cx| {
            assert!(!from.read(cx).is_open());
            assert!(
                target.read(cx).focus_handle(cx).is_focused(window),
                "{key} from open Select"
            );
        });
    }

    cx.simulate_keystrokes("enter down");
    assert!(first.read_with(cx, |s, _| s.is_open()));
    cx.focus(&last);
    settle_dialog(cx);
    cx.update(|window, cx| assert!(last.read(cx).focus_handle(cx).is_focused(window)));
    assert!(
        !first.read_with(cx, |s, _| s.is_open()),
        "moving focus to a different control must dismiss Fruit"
    );
    cx.simulate_keystrokes("escape");
    let empty = cx.update(|window, cx| {
        first.update(cx, |picker, cx| picker.set_disabled(true, cx));
        host.update(cx, |host, cx| {
            host.open(
                Dialog::build("Unavailable", move |_, _| {
                    div().w(px(200.)).child(first.clone()).into_any_element()
                }),
                window,
                cx,
            )
            .1
        })
    });
    settle_dialog(cx);
    for key in ["tab", "tab", "shift-tab", "shift-tab"] {
        cx.simulate_keystrokes(key);
        cx.update(|window, cx| {
            assert!(
                empty.read(cx).focus_handle(cx).is_focused(window),
                "{key} with no enabled controls"
            )
        });
    }
}

#[gpui::test]
fn forward_tab_skips_the_closing_panel_in_non_trapping_dialogs(cx: &mut TestAppContext) {
    for modality in [Modality::NonModal, Modality::Pointer] {
        for (search, select_all) in [(false, false), (true, false), (false, true), (true, true)] {
            let page_stop = cx.update(|cx| cx.focus_handle().tab_stop(true));
            let (host, cx) = cx.add_window_view(|window, cx| {
                let page = cx.new(|_| BackgroundStops(vec![page_stop.clone()]));
                OverlayHost::new(page, window, cx)
            });
            cx.update(|window, _| window.activate_window());
            let picker = cx.update(|window, cx| {
                cx.new(|cx| {
                    let mut picker = if select_all {
                        let items = ["Pear", "Plum"].map(Item::new);
                        Select::multiple("Fruit", items.into(), &[], window, cx)
                    } else {
                        fruit(window, cx)
                    };
                    if search {
                        picker.enable_search("Search fruit", true, window, cx);
                    }
                    picker.show_select_all(select_all, cx);
                    picker
                })
            });
            open_picker_dialog(&host, &picker, modality, cx);
            cx.simulate_keystrokes("enter");
            if select_all {
                cx.simulate_keystrokes(if search { "tab" } else { "shift-tab" });
            }
            assert!(picker.read_with(cx, |s, _| s.is_open()));
            cx.simulate_keystrokes("tab");
            settle_dialog(cx);
            assert!(!picker.read_with(cx, |s, _| s.is_open()));
            cx.update(|window, _| {
                assert!(
                    page_stop.is_focused(window),
                    "{modality:?} search={search} all={select_all}"
                )
            });
        }
    }
}

#[gpui::test]
fn tab_from_controlled_search_requests_close_once_before_owner_acknowledgement(
    cx: &mut TestAppContext,
) {
    use crate::kernel::ChangeSource;
    for veto in [false, true] {
        let (host, cx) = cx.add_window_view(OverlayHost::empty);
        cx.update(|window, _| window.activate_window());
        let closes = Rc::new(RefCell::new(Vec::new()));
        let picker = cx.update(|window, cx| {
            let requests = closes.clone();
            cx.new(|cx| {
                let mut picker =
                    fruit(window, cx).with_open_change_handler(true, move |open, details, _| {
                        if !open {
                            requests.borrow_mut().push(details.interaction.source);
                            if veto {
                                details.cancel();
                            }
                        }
                    });
                picker.enable_search("Search fruit", true, window, cx);
                picker
            })
        });
        let (before, after) = open_between_neighbors(&host, &picker, cx);
        for (key, target) in [("tab", &after), ("shift-tab", &before)] {
            cx.focus(&picker);
            picker.update_in(cx, |s, window, cx| s.set_open(true, window, cx));
            cx.simulate_keystrokes("p l");
            assert_eq!(picker.read_with(cx, |s, _| s.query().to_owned()), "pl");
            cx.simulate_keystrokes(key);
            settle_dialog(cx);
            assert_eq!(closes.take(), [ChangeSource::Keyboard], "{key} veto={veto}");
            assert!(picker.read_with(cx, |s, _| s.is_open()));
            cx.update(|window, _| assert!(target.is_focused(window)));
            picker.update_in(cx, |s, window, cx| s.set_open(false, window, cx));
            cx.update(|window, _| assert!(target.is_focused(window)));
        }
    }
}
