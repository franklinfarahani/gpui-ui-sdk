use super::{Pattern, PatternNode, PatternSnapshot, check_pattern, mount};
use crate::{
    combobox::{Combobox, ComboboxOptions},
    dialog::{
        AlertDialog, AlertDialogContent, AlertDialogContentProps, AlertDialogOptions,
        AlertDialogTrigger, AlertDialogTriggerProps, Dialog, DialogContent, DialogContentProps,
        DialogOptions, DialogTrigger, DialogTriggerProps,
    },
    popover::{
        Popover, PopoverContent, PopoverContentProps, PopoverOptions, PopoverTrigger,
        PopoverTriggerProps,
    },
    popups::{Modal, PopupController, popup_title},
    text::TextInput,
};
use gpui::{
    AnyElement, AppContext, Context, Entity, EntityInputHandler, FocusHandle, Focusable,
    InteractiveElement, IntoElement, ParentElement, Render, Role, StatefulInteractiveElement,
    Styled, TestAppContext, Window, div, px,
};

mod focus;
mod interop;

enum DialogKind {
    Dialog(Dialog),
    Alert(AlertDialog),
    Popover(Popover),
}

impl DialogKind {
    fn controller(&self) -> &PopupController<(), String> {
        match self {
            Self::Dialog(root) => root.api(),
            Self::Alert(root) => root.api(),
            Self::Popover(root) => &root.api().popup,
        }
    }
}

struct DialogPattern {
    root: DialogKind,
    trigger: FocusHandle,
    panel: FocusHandle,
    buttons: [FocusHandle; 2],
    description: Option<&'static str>,
}

impl Render for DialogPattern {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let trigger = self.trigger.clone();
        let focus = self.panel.clone();
        let buttons = self.buttons.clone();
        let body = move || {
            div().w(px(240.)).h(px(100.)).children(
                ["Cancel", "Save"]
                    .into_iter()
                    .zip(&buttons)
                    .map(|(label, handle)| {
                        div()
                            .id(label)
                            .role(Role::Button)
                            .aria_label(label)
                            .track_focus(handle)
                    }),
            )
        };
        let label = Some("Settings".into());
        let rendered_trigger = || div().w(px(80.)).h(px(32.)).child("Settings");
        let (trigger, content) = match &self.root {
            DialogKind::Dialog(root) => (
                DialogTrigger::bind(
                    root,
                    "settings".into(),
                    trigger,
                    DialogTriggerProps {
                        label: label.clone(),
                        ..Default::default()
                    },
                    window,
                    cx,
                    move |_| rendered_trigger(),
                ),
                DialogContent::bind(
                    root,
                    focus,
                    DialogContentProps::default(),
                    window,
                    cx,
                    move |_, _, _| body(),
                ),
            ),
            DialogKind::Alert(root) => (
                AlertDialogTrigger::bind(
                    root,
                    "settings".into(),
                    trigger,
                    AlertDialogTriggerProps {
                        label: label.clone(),
                        ..Default::default()
                    },
                    window,
                    cx,
                    move |_| rendered_trigger(),
                ),
                AlertDialogContent::bind(
                    root,
                    focus,
                    AlertDialogContentProps {
                        description: self.description.map(Into::into),
                        ..Default::default()
                    },
                    window,
                    cx,
                    move |_, _, _| body(),
                ),
            ),
            DialogKind::Popover(root) => {
                let title_controller = root.api().popup.clone();
                (
                    PopoverTrigger::bind(
                        Some(root),
                        "settings".into(),
                        trigger,
                        None,
                        PopoverTriggerProps {
                            label,
                            ..Default::default()
                        },
                        window,
                        cx,
                        move |_| rendered_trigger(),
                    ),
                    PopoverContent::bind(
                        root,
                        focus,
                        PopoverContentProps::default(),
                        window,
                        cx,
                        move |_| {
                            body().child(popup_title(
                                &title_controller,
                                "Settings",
                                div().child("Settings"),
                            ))
                        },
                    ),
                )
            }
        };
        div().size_full().child(trigger).children(content)
    }
}

#[gpui::test]
fn checks_native_dialog_and_alert_dialog_focus_and_escape(cx: &mut TestAppContext) {
    for (pattern, is_popover, modal, description) in [
        (Pattern::Dialog, false, Modal::Full, None),
        (Pattern::Dialog, false, Modal::None, None),
        (Pattern::Dialog, false, Modal::TrapFocus, None),
        (Pattern::Dialog, true, Modal::None, None),
        (
            Pattern::Alertdialog,
            false,
            Modal::Full,
            Some("This cannot be undone."),
        ),
        (Pattern::Alertdialog, false, Modal::Full, None),
    ] {
        let role = if pattern == Pattern::Alertdialog {
            Role::AlertDialog
        } else {
            Role::Dialog
        };
        let mut view = mount(cx, |window, cx| {
            let root = if pattern == Pattern::Alertdialog {
                DialogKind::Alert(AlertDialog::new(AlertDialogOptions::default(), window, cx))
            } else if is_popover {
                DialogKind::Popover(Popover::new(
                    PopoverOptions {
                        modal: Some(crate::popups::DialogModal::None),
                        ..Default::default()
                    },
                    window,
                    cx,
                ))
            } else {
                DialogKind::Dialog(Dialog::new(
                    DialogOptions {
                        modal,
                        ..Default::default()
                    },
                    window,
                    cx,
                ))
            };
            DialogPattern {
                root,
                trigger: cx.focus_handle().tab_stop(true),
                panel: cx.focus_handle(),
                buttons: std::array::from_fn(|_| cx.focus_handle().tab_stop(true)),
                description,
            }
        });
        assert_eq!(
            view.read(|fixture, _, _| fixture.root.controller().state().modal),
            modal
        );
        view.keys("tab enter");
        let tree = view.accessibility_tree().unwrap();
        assert!(tree["nodes"].as_object().unwrap().values().any(|node| {
            node["aria"]["role"] == format!("{role:?}")
                && node["aria"]["label"] == "Settings"
                && node["aria"]["description"].as_str() == description
        }));
        let result =
            check_pattern(&mut view, pattern, |fixture, _, _| {
                let open = fixture.root.controller().is_open();
                let mut trigger = PatternNode::new("trigger", Role::Button);
                trigger.name = "Settings".into();
                trigger.controls.push("dialog".into());
                trigger.focus = Some(fixture.trigger.clone());
                trigger.tab_stop = true;
                trigger.inert = open && modal == Modal::Full;
                let mut dialog = PatternNode::new("dialog", role);
                dialog.name = "Settings".into();
                dialog.description = description.unwrap_or_default().into();
                dialog.visible = open;
                dialog.modal = modal == Modal::Full;
                dialog.focus = Some(fixture.panel.clone());
                let nodes =
                    [trigger, dialog]
                        .into_iter()
                        .chain(fixture.buttons.iter().zip(["Cancel", "Save"]).map(
                            |(handle, label)| {
                                let mut button = PatternNode::new(label, Role::Button);
                                button.name = label.into();
                                button.parent = Some("dialog".into());
                                button.focus = Some(handle.clone());
                                button.tab_stop = true;
                                button
                            },
                        ))
                        .collect();
                PatternSnapshot {
                    nodes,
                    ..Default::default()
                }
            });
        if pattern == Pattern::Alertdialog && description.is_none() {
            assert_eq!(
                result.unwrap_err().problems(),
                ["dialog needs an accessible alert message"]
            );
        } else {
            assert!(
                result.is_ok(),
                "{role:?} {modal:?} popover={is_popover}: {result:?}"
            );
        }
        assert!(view.read(|fixture, _, _| fixture.root.controller().is_open()));
    }
}

#[gpui::test]
fn escape_with_no_focused_element_dismisses_only_the_modal_dialog(cx: &mut TestAppContext) {
    for modal in [Modal::Full, Modal::None] {
        let mut view = mount(cx, |window, cx| DialogPattern {
            root: DialogKind::Dialog(Dialog::new(
                DialogOptions {
                    modal,
                    default_open: true,
                    ..Default::default()
                },
                window,
                cx,
            )),
            trigger: cx.focus_handle().tab_stop(true),
            panel: cx.focus_handle(),
            buttons: std::array::from_fn(|_| cx.focus_handle().tab_stop(true)),
            description: None,
        });
        let handled = view.context().update(|window, cx| {
            window.blur(cx);
            assert!(window.focused(cx).is_none());
            window.dispatch_keystroke(gpui::Keystroke::parse("escape").unwrap(), cx)
        });
        assert_eq!(handled, modal == Modal::Full);
        view.settle();
        assert_eq!(
            view.read(|fixture, _, _| fixture.root.controller().is_open()),
            modal == Modal::None,
        );
    }
}

#[derive(Clone)]
enum Editor {
    Input(Entity<TextInput>),
    Combobox(Entity<Combobox>),
}

struct InitialEditor {
    root: Dialog,
    field: Editor,
    panel: FocusHandle,
}

impl Render for InitialEditor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let editor = self.field.clone();
        div().size_full().children(DialogContent::bind(
            &self.root,
            self.panel.clone(),
            DialogContentProps {
                label: Some("Rename".into()),
                ..Default::default()
            },
            window,
            cx,
            move |_, _, _| {
                let field: AnyElement = match &editor {
                    Editor::Input(input) => input.clone().into_any_element(),
                    Editor::Combobox(combo) => combo.clone().into_any_element(),
                };
                div().w(px(240.)).child(field)
            },
        ))
    }
}

#[gpui::test]
fn dialog_initial_focus_selects_filled_text_and_keeps_an_open_combobox_query(
    cx: &mut TestAppContext,
) {
    for expanded in [false, true] {
        let mut view = mount(cx, |window, cx| {
            let field =
                if expanded {
                    let mut options = ComboboxOptions::default();
                    options.default_open = true;
                    options.default_query = Some("den".into());
                    options.label = Some("Country".into());
                    Editor::Combobox(cx.new(|cx| Combobox::new(options, cx)))
                } else {
                    Editor::Input(cx.new(|cx| {
                        TextInput::new("Name", window, cx).with_default_value("Spam filter")
                    }))
                };
            let root = Dialog::new(
                DialogOptions {
                    default_open: true,
                    ..Default::default()
                },
                window,
                cx,
            );
            InitialEditor {
                root,
                field,
                panel: cx.focus_handle(),
            }
        });
        let editor = view.read(|fixture, _, cx| match &fixture.field {
            Editor::Input(input) => input.clone(),
            Editor::Combobox(combo) => {
                let combo = combo.read(cx);
                assert!(combo.is_open());
                assert_eq!(combo.get_query(), "den");
                combo
                    .input_controller()
                    .editor()
                    .expect("combobox editor mounted")
            }
        });
        view.context().update(|window, app| {
            assert!(editor.read(app).focus_handle(app).is_focused(window));
            editor.update(app, |editor, cx| {
                let selection = editor.selected_text_range(false, window, cx).unwrap().range;
                if expanded {
                    assert!(selection.is_empty());
                } else {
                    assert_eq!(selection, 0..11);
                }
            });
        });
    }
}
