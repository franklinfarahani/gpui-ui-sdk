use super::*;
use gpui::{Context, IntoElement, ParentElement, Render, TestAppContext};
use std::cell::Cell;

fn file(name: &str, mime: &str, size: u64) -> SelectedFile {
    SelectedFile {
        path: name.into(),
        relative_path: None,
        mime_type: mime.into(),
        size,
    }
}

fn text(name: &str) -> SelectedFile {
    file(name, "text/plain", 10)
}

struct Fixture(FileInputOptions);
impl Render for Fixture {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        FileInput::with_options(self.0.clone())
            .id("files")
            .child(FileInputDropzone::new().child(FileInputTrigger::new().child("Choose files")))
            .child(FileInputControl::new())
            .child(FileInputList::new().with_state(|list, s| {
                list.children(s.value.iter().cloned().map(|file| {
                    let name = file.name().to_owned();
                    FileInputItem::new()
                        .file(file)
                        .child(name)
                        .child(FileInputItemRemove::new().child("Remove"))
                }))
            }))
    }
}

#[gpui::test]
fn file_parts_validate_append_and_report_every_failed_candidate(cx: &mut TestAppContext) {
    let controller = create_file_input_controller();
    let events = Rc::new(RefCell::new(Vec::new()));
    let rejected = Rc::new(Cell::new(0));
    let (_, cx) = cx.add_window_view(|_, _| {
        let events = events.clone();
        let rejected = rejected.clone();
        Fixture(FileInputOptions {
            controller: Some(controller.clone()),
            multiple: true,
            max_files: Some(2),
            accept: Some("text/plain".into()),
            on_value_change: Some(Rc::new(move |_, details| {
                events.borrow_mut().push(details.change.clone())
            })),
            on_reject: Some(Rc::new(move |files, _| {
                rejected.set(rejected.get() + files.len())
            })),
            ..FileInputOptions::default()
        })
    });
    assert_eq!(controller.get_value(), Some(vec![]));
    assert!(!controller.is_dragging());
    cx.update(|_, cx| {
        assert!(controller.add_files(
            vec![text("a.txt"), file("b.png", "image/png", 5)],
            FileInputChangeOptions::default(),
            cx
        ));
        assert!(controller.add_files(
            vec![text("c.txt"), text("d.txt")],
            FileInputChangeOptions::default(),
            cx
        ));
        controller.add_files(vec![text("e.txt")], FileInputChangeOptions::default(), cx);
    });
    assert_eq!(
        controller.get_value(),
        Some(vec![text("a.txt"), text("c.txt")])
    );
    assert_eq!(rejected.get(), 3);
    let events = events.borrow();
    assert_eq!(events[0].added, vec![text("a.txt")]);
    assert!(events[0].removed.is_empty());
    assert_eq!(events[1].added, vec![text("c.txt")]);
}

#[gpui::test]
fn single_file_replacement_and_cancellation_keep_previous_value(cx: &mut TestAppContext) {
    let controller = create_file_input_controller();
    let cancel = Rc::new(Cell::new(false));
    let (_, cx) = cx.add_window_view(|_, _| {
        let cancel = cancel.clone();
        Fixture(FileInputOptions {
            controller: Some(controller.clone()),
            default_value: Some(vec![text("original")]),
            accept: Some("text/plain".into()),
            on_value_change: Some(Rc::new(move |_, details| {
                if cancel.get() {
                    details.cancel();
                }
            })),
            ..FileInputOptions::default()
        })
    });
    cx.update(|_, cx| {
        controller.add_files(
            vec![file("wrong.png", "image/png", 1)],
            FileInputChangeOptions::default(),
            cx,
        );
        assert_eq!(controller.get_value(), Some(vec![text("original")]));
        cancel.set(true);
        assert!(!controller.add_files(vec![text("new")], FileInputChangeOptions::default(), cx));
        assert_eq!(controller.get_value(), Some(vec![text("original")]));
        cancel.set(false);
        assert!(controller.add_files(vec![text("new")], FileInputChangeOptions::default(), cx));
        assert_eq!(controller.get_value(), Some(vec![text("new")]));
        assert!(controller.remove_file(&text("new"), FileInputChangeOptions::default(), cx));
        assert_eq!(controller.get_value(), Some(vec![]));
    });
}

#[gpui::test]
fn control_keeps_disabled_picks_outside_the_root_from_opening(cx: &mut TestAppContext) {
    let controller = create_file_input_controller();
    let (_, cx) = cx.add_window_view(|_, _| {
        Fixture(FileInputOptions {
            controller: Some(controller.clone()),
            disabled: true,
            ..FileInputOptions::default()
        })
    });
    cx.update(|_, cx| {
        assert!(!controller.open(cx));
        assert!(!controller.add_files(
            vec![text("disabled")],
            FileInputChangeOptions::default(),
            cx
        ));
    });
    assert_eq!(controller.get_value(), Some(vec![]));
}

#[gpui::test]
fn controlled_files_follow_delivery_and_reset_to_default(cx: &mut TestAppContext) {
    let controller = create_file_input_controller();
    let asked = Rc::new(RefCell::new(Vec::new()));
    let (view, cx) = cx.add_window_view(|_, _| {
        let asked = asked.clone();
        Fixture(FileInputOptions {
            controller: Some(controller.clone()),
            default_value: Some(vec![text("default")]),
            value: Some(vec![text("owner")]),
            on_value_change: Some(Rc::new(move |files, _| {
                asked.replace(files.to_vec()).clear()
            })),
            ..FileInputOptions::default()
        })
    });
    let next = vec![text("delivered")];
    cx.update(|_, cx| {
        assert!(controller.set_value(next.clone(), FileInputChangeOptions::default(), cx));
        assert_eq!(controller.get_value(), Some(vec![text("owner")]));
    });
    assert_eq!(*asked.borrow(), next);
    view.update(cx, |view, cx| {
        view.0.value = Some(next.clone());
        cx.notify();
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        let state = controller.0.instance().unwrap();
        assert_eq!(state.get_value(), next);
        Control::reset(state.as_ref(), window, cx);
    });
    assert_eq!(*asked.borrow(), vec![text("default")]);
}

#[gpui::test]
fn file_remove_part_names_its_file_and_items_keep_distinct_native_handles(cx: &mut TestAppContext) {
    let controller = create_file_input_controller();
    let (_, cx) = cx.add_window_view(|_, _| {
        Fixture(FileInputOptions {
            controller: Some(controller.clone()),
            default_value: Some(vec![text("first"), text("second")]),
            ..FileInputOptions::default()
        })
    });
    cx.simulate_accessibility_activation();
    cx.run_until_parked();
    let instance = controller.0.instance().unwrap();
    let parts = instance.context().parts();
    assert_ne!(
        parts.get("item", "first").unwrap().focus(),
        parts.get("item", "second").unwrap().focus()
    );
    cx.update(|window, _| {
        let tree = window.debug_a11y_tree_json().unwrap();
        assert!(
            tree.contains("Remove first") && tree.contains("Remove second"),
            "{tree}"
        );
    });
}

#[test]
fn file_change_announcement_describes_the_outcome() {
    let mut change = FileInputChange {
        reason: FileInputValueChangeReason::Drop,
        added: vec![text("first"), text("second")],
        removed: Vec::new(),
        rejected: vec![FileRejection {
            file: file("wrong.png", "image/png", 1),
            reasons: vec![crate::forms::FileRejectionReason::FileType],
        }],
    };
    assert_eq!(
        summarize(&change).as_deref(),
        Some("2 files accepted. 1 file rejected.")
    );
    change.added.clear();
    change.rejected.clear();
    change.removed.push(text("gone"));
    assert_eq!(summarize(&change).as_deref(), Some("gone removed."));
}

#[gpui::test]
fn keyboard_opens_native_prompt_and_cancellation_keeps_value(cx: &mut TestAppContext) {
    let controller = create_file_input_controller();
    let mut view = crate::testing::mount(cx, |_, _| {
        Fixture(FileInputOptions {
            controller: Some(controller.clone()),
            default_value: Some(vec![text("prior")]),
            directory: true,
            ..FileInputOptions::default()
        })
    });
    view.keys("tab enter");
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response(|options| {
        assert!(options.directories);
        assert!(options.multiple);
        assert!(!options.files);
        None
    });
    cx.run_until_parked();
    assert_eq!(controller.get_value(), Some(vec![text("prior")]));
}

#[gpui::test]
fn file_paste_validates_paths_and_ignores_plain_text(cx: &mut TestAppContext) {
    let controller = create_file_input_controller();
    let accepted = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    let rejected = accepted.with_file_name("README.md");
    let mut view = crate::testing::mount(cx, |_, _| {
        Fixture(FileInputOptions {
            controller: Some(controller.clone()),
            accept: Some(".toml".into()),
            multiple: true,
            ..FileInputOptions::default()
        })
    });
    view.keys("tab");
    view.context().update(|_, cx| {
        cx.write_to_clipboard(gpui::ClipboardItem::new_string("Cargo.toml".to_owned()));
    });
    view.keys("ctrl-v");
    assert_eq!(controller.get_value(), Some(vec![]));
    view.context().update(|_, cx| {
        cx.write_to_clipboard(gpui::ClipboardItem {
            entries: vec![gpui::ClipboardEntry::ExternalPaths(gpui::ExternalPaths(
                [accepted.clone(), rejected].into_iter().collect(),
            ))],
        });
    });
    view.keys("ctrl-v");
    cx.run_until_parked();
    let files = controller.get_value().unwrap();
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].path, accepted);
    assert!(files[0].size > 0);
}

#[gpui::test]
fn native_file_drop_reads_metadata_and_submits_the_path(cx: &mut TestAppContext) {
    let controller = create_file_input_controller();
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    let mut view = crate::testing::mount(cx, |_, _| {
        Fixture(FileInputOptions {
            controller: Some(controller.clone()),
            name: Some("attachment".into()),
            accept: Some(".toml".into()),
            ..FileInputOptions::default()
        })
    });
    let position = view.part("file-input-dropzone").expect("drop target");
    let visual = view.context();
    visual.simulate_event(gpui::FileDropEvent::Entered {
        position,
        paths: gpui::ExternalPaths([path.clone()].into_iter().collect()),
    });
    visual.simulate_event(gpui::FileDropEvent::Submit { position });
    visual.run_until_parked();
    let state = controller.0.instance().unwrap();
    assert_eq!(state.get_value()[0].path, path);
    assert!(state.get_value()[0].size > 0);
    let mut data = FormData::default();
    Control::entries(state.as_ref(), &mut data);
    assert_eq!(
        data.get("attachment").map(AsRef::<str>::as_ref),
        path.to_str()
    );
}

#[gpui::test]
fn native_capture_uses_the_requested_camera_and_validates_the_result(cx: &mut TestAppContext) {
    let controller = create_file_input_controller();
    let camera = Rc::new(Cell::new(None));
    let (_, cx) = cx.add_window_view(|_, _| {
        let camera = camera.clone();
        Fixture(FileInputOptions {
            controller: Some(controller.clone()),
            capture: Some(FileCapture::Environment),
            capture_with: Some(Rc::new(move |mode, _| {
                camera.set(Some(mode));
                Task::ready(Ok(Some(vec![gpui::Image::from_bytes(
                    gpui::ImageFormat::Png,
                    vec![1, 2, 3],
                )])))
            })),
            accept: Some("image/png".into()),
            ..FileInputOptions::default()
        })
    });
    cx.update(|_, cx| assert!(controller.open(cx)));
    cx.run_until_parked();
    assert_eq!(camera.get(), Some(FileCapture::Environment));
    let state = controller.0.instance().unwrap();
    let value = state.get_value();
    assert_eq!(value[0].mime_type.as_ref(), "image/png");
    assert_eq!(&*state.in_memory_file(&value[0]).unwrap().bytes, &[1, 2, 3]);
    cx.update(|window, cx| Control::reset(state.as_ref(), window, cx));
    assert!(controller.get_value().unwrap().is_empty());
}

#[gpui::test]
fn file_list_has_one_tab_stop_and_keeps_a_surviving_items_identity(cx: &mut TestAppContext) {
    let controller = create_file_input_controller();
    let first = text("first");
    let second = text("second");
    let mut view = crate::testing::mount(cx, |_, _| {
        Fixture(FileInputOptions {
            controller: Some(controller.clone()),
            default_value: Some(vec![first.clone(), second.clone()]),
            ..FileInputOptions::default()
        })
    });
    let state = controller.0.instance().unwrap();
    let handle = |name| {
        state
            .context()
            .parts()
            .get("item", name)
            .unwrap()
            .focus()
            .clone()
    };
    let before = handle("second");
    view.keys("tab tab");
    assert!(view.read(|_, window, _| handle("first").is_focused(window)));
    view.keys("delete");
    assert_eq!(controller.get_value(), Some(vec![second]));
    assert_eq!(handle("second"), before);
    assert!(view.read(|_, window, _| before.is_focused(window)));
}

#[gpui::test]
fn clipboard_images_follow_the_paste_target_and_submit_bytes(cx: &mut TestAppContext) {
    struct ImagePaste(FileInputController);

    impl Render for ImagePaste {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            FileInput::new()
                .id("images")
                .controller(self.0.clone())
                .default_value(vec![text("default")])
                .multiple(true)
                .child(FileInputDropzone::new().paste_target(FileInputPasteTarget::Document))
                .child(FileInputTrigger::new().child("Open"))
        }
    }

    let controller = create_file_input_controller();
    let mut view = crate::testing::mount(cx, |_, _| ImagePaste(controller.clone()));
    let image = gpui::Image::from_bytes(gpui::ImageFormat::Png, vec![4, 5, 6]);
    view.keys("tab");
    view.context().update(|_, cx| {
        cx.write_to_clipboard(gpui::ClipboardItem {
            entries: vec![
                gpui::ClipboardEntry::String(gpui::ClipboardString::new("Some text".into())),
                gpui::ClipboardEntry::Image(image.clone()),
            ],
        });
    });
    view.keys("ctrl-v");
    assert_eq!(controller.get_value(), Some(vec![text("default")]));
    view.context().update(|_, cx| {
        cx.write_to_clipboard(gpui::ClipboardItem {
            entries: vec![gpui::ClipboardEntry::Image(image)],
        });
    });
    view.keys("ctrl-v");
    let selected = controller.get_value().unwrap();
    assert_eq!(selected.len(), 2);
    let instance = controller.0.instance().unwrap();
    assert_eq!(
        &*instance.in_memory_file(&selected[1]).unwrap().bytes,
        &[4, 5, 6]
    );
    view.context()
        .update(|window, cx| Control::reset(instance.as_ref(), window, cx));
    assert_eq!(controller.get_value(), Some(vec![text("default")]));
}

#[gpui::test]
fn a_disabled_fieldset_disables_an_external_file_trigger(cx: &mut TestAppContext) {
    struct ExternalTrigger(FileInputController);

    impl Render for ExternalTrigger {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            gpui::div()
                .child(
                    crate::field::FieldSet::new().disabled(true).child(
                        FileInput::new()
                            .id("disabled-files")
                            .controller(self.0.clone()),
                    ),
                )
                .child(
                    FileInputTrigger::new()
                        .controller(self.0.clone())
                        .child("Open files"),
                )
        }
    }

    let controller = create_file_input_controller();
    let mut view = crate::testing::mount(cx, |_, _| ExternalTrigger(controller.clone()));
    view.keys("tab enter");
    assert!(!cx.did_prompt_for_paths());
    view.context().update(|_, cx| assert!(!controller.open(cx)));
    assert!(controller.0.instance().unwrap().api().disabled());
}

#[gpui::test]
fn a_native_drag_checks_type_and_remaining_capacity(cx: &mut TestAppContext) {
    let controller = create_file_input_controller();
    let mut view = crate::testing::mount(cx, |_, _| {
        Fixture(FileInputOptions {
            controller: Some(controller.clone()),
            multiple: true,
            max_files: Some(1),
            accept: Some("image/*".into()),
            ..FileInputOptions::default()
        })
    });
    let position = view.part("file-input-dropzone").expect("drop target");
    let instance = controller.0.instance().unwrap();
    let drag = |view: &mut crate::testing::Mounted<Fixture>, path: &str| {
        view.context().simulate_event(gpui::FileDropEvent::Entered {
            position,
            paths: gpui::ExternalPaths([PathBuf::from(path)].into_iter().collect()),
        });
        view.settle();
        let state = instance.get();
        assert_eq!(state.drags.len(), 1);
        state.drags.values().next().copied().unwrap()
    };
    assert!(drag(&mut view, "photo.png"));
    view.context().simulate_event(gpui::FileDropEvent::Exited);
    view.settle();
    assert!(!controller.is_dragging());
    assert!(!drag(&mut view, "wrong.pdf"));
    view.context().simulate_event(gpui::FileDropEvent::Exited);
    view.settle();
    view.context().update(|_, cx| {
        assert!(controller.add_files(
            vec![file("existing.png", "image/png", 1)],
            FileInputChangeOptions::default(),
            cx
        ));
    });
    assert!(!drag(&mut view, "photo.png"));
}

#[gpui::test]
fn a_document_dropzone_accepts_a_drop_outside_its_bounds(cx: &mut TestAppContext) {
    use gpui::Styled as _;

    struct DocumentZone(FileInputController);

    impl Render for DocumentZone {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            gpui::div().size(gpui::px(200.)).child(
                FileInput::new()
                    .id("document-zone")
                    .controller(self.0.clone())
                    .child(
                        FileInputDropzone::new()
                            .target(FileInputDropzoneTarget::Document)
                            .size(gpui::px(20.)),
                    ),
            )
        }
    }

    let controller = create_file_input_controller();
    let mut view = crate::testing::mount(cx, |_, _| DocumentZone(controller.clone()));
    let position = gpui::point(gpui::px(100.), gpui::px(100.));
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    view.context().simulate_event(gpui::FileDropEvent::Entered {
        position,
        paths: gpui::ExternalPaths([path.clone()].into_iter().collect()),
    });
    assert!(controller.is_dragging());
    view.context()
        .simulate_event(gpui::FileDropEvent::Submit { position });
    view.settle();
    assert_eq!(controller.get_value().unwrap()[0].path, path);
    assert!(!controller.is_dragging());
}

#[gpui::test]
fn a_disabled_local_dropzone_claims_the_drop_before_document_fallback(cx: &mut TestAppContext) {
    use gpui::Styled as _;

    let document = create_file_input_controller();
    let local = create_file_input_controller();
    struct DropZones(FileInputController, FileInputController);
    impl Render for DropZones {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            gpui::div()
                .size(gpui::px(200.))
                .child(
                    FileInput::new()
                        .id("document")
                        .controller(self.0.clone())
                        .child(
                            FileInputDropzone::new()
                                .target(FileInputDropzoneTarget::Document)
                                .size(gpui::px(20.)),
                        ),
                )
                .child(
                    FileInput::new()
                        .id("local")
                        .controller(self.1.clone())
                        .disabled(true)
                        .child(FileInputDropzone::new().size(gpui::px(100.))),
                )
        }
    }
    let mut view = crate::testing::mount(cx, |_, _| DropZones(document.clone(), local.clone()));
    let position = gpui::point(gpui::px(50.), gpui::px(50.));
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    view.context().simulate_event(gpui::FileDropEvent::Entered {
        position,
        paths: gpui::ExternalPaths([path].into_iter().collect()),
    });
    view.context()
        .simulate_event(gpui::FileDropEvent::Submit { position });
    view.settle();
    assert_eq!(local.get_value(), Some(vec![]));
    assert_eq!(document.get_value(), Some(vec![]));
}

#[gpui::test]
fn reset_and_a_new_single_selection_discard_outstanding_paths(cx: &mut TestAppContext) {
    let controller = create_file_input_controller();
    let mut view = crate::testing::mount(cx, |_, _| {
        Fixture(FileInputOptions {
            controller: Some(controller.clone()),
            ..FileInputOptions::default()
        })
    });
    let instance = controller.0.instance().unwrap();
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    view.context().update(|window, cx| {
        instance.load_paths(vec![path.clone()], FileInputValueChangeReason::Drop, cx);
        Control::reset(instance.as_ref(), window, cx);
    });
    view.settle();
    assert_eq!(controller.get_value(), Some(vec![]));
    let replacement = text("replacement");
    view.context().update(|_, cx| {
        instance.load_paths(vec![path], FileInputValueChangeReason::Drop, cx);
        assert!(controller.add_files(
            vec![replacement.clone()],
            FileInputChangeOptions::default(),
            cx
        ));
    });
    view.settle();
    assert_eq!(controller.get_value(), Some(vec![replacement]));
}

#[gpui::test]
fn a_rejected_controlled_image_releases_its_bytes(cx: &mut TestAppContext) {
    let controller = create_file_input_controller();
    let mut view = crate::testing::mount(cx, |_, _| {
        Fixture(FileInputOptions {
            controller: Some(controller.clone()),
            value: Some(vec![]),
            accept: Some("text/plain".into()),
            ..FileInputOptions::default()
        })
    });
    let instance = controller.0.instance().unwrap();
    view.context().update(|_, cx| {
        instance.receive_images(
            vec![gpui::Image::from_bytes(
                gpui::ImageFormat::Png,
                vec![4, 5, 6],
            )],
            FileInputValueChangeReason::Paste,
            cx,
        );
    });
    assert!(instance.memory.borrow().is_empty());
}

#[gpui::test]
fn controlled_image_bytes_follow_the_latest_proposal_and_owner_value(cx: &mut TestAppContext) {
    let controller = create_file_input_controller();
    let proposed = Rc::new(RefCell::new(Vec::new()));
    let (view, cx) = cx.add_window_view(|_, _| {
        let proposed = proposed.clone();
        Fixture(FileInputOptions {
            controller: Some(controller.clone()),
            value: Some(vec![]),
            on_value_change: Some(Rc::new(move |files, _| {
                proposed.replace(files.to_vec());
            })),
            ..FileInputOptions::default()
        })
    });
    let instance = controller.0.instance().unwrap();
    let paste = |cx: &mut App, byte| {
        instance.receive_images(
            vec![gpui::Image::from_bytes(gpui::ImageFormat::Png, vec![byte])],
            FileInputValueChangeReason::Paste,
            cx,
        );
        proposed.borrow()[0].clone()
    };
    let first = cx.update(|_, cx| paste(cx, 1));
    assert!(instance.in_memory_file(&first).is_some());
    let second = cx.update(|_, cx| paste(cx, 2));
    assert!(instance.in_memory_file(&first).is_none());
    assert!(instance.in_memory_file(&second).is_some());
    for files in [vec![second.clone()], vec![]] {
        view.update(cx, |view, cx| {
            view.0.value = Some(files.clone());
            cx.notify();
        });
        cx.run_until_parked();
        assert_eq!(
            instance.in_memory_file(&second).is_some(),
            !files.is_empty()
        );
    }
}

#[gpui::test]
fn a_file_input_inherits_its_form_name_and_rejects_removal_while_disabled(cx: &mut TestAppContext) {
    let controller = create_file_input_controller();
    let selected = text("attachment.txt");
    struct NamedInput(FileInputController, SelectedFile);
    impl Render for NamedInput {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            crate::field::Field::new()
                .name("attachment")
                .disabled(true)
                .child(
                    FileInput::new()
                        .controller(self.0.clone())
                        .default_value(vec![self.1.clone()]),
                )
        }
    }
    let mut view =
        crate::testing::mount(cx, |_, _| NamedInput(controller.clone(), selected.clone()));
    let instance = controller.0.instance().unwrap();
    let mut data = FormData::default();
    Control::entries(instance.as_ref(), &mut data);
    assert_eq!(
        data.get("attachment").map(AsRef::<str>::as_ref),
        Some("attachment.txt")
    );
    view.context().update(|_, cx| {
        assert!(!instance.remove_file(&selected, FileInputChangeOptions::default(), cx));
    });
    assert_eq!(controller.get_value(), Some(vec![selected]));
}

#[gpui::test]
fn controlled_removal_restores_a_tab_stop_to_the_remaining_file(cx: &mut TestAppContext) {
    let controller = create_file_input_controller();
    let (view, cx) = cx.add_window_view(|_, _| {
        Fixture(FileInputOptions {
            controller: Some(controller.clone()),
            value: Some(vec![text("first"), text("second")]),
            ..FileInputOptions::default()
        })
    });
    let instance = controller.0.instance().unwrap();
    let first = instance.context().parts().get("item", "first").unwrap();
    cx.update(|window, cx| {
        window.activate_window();
        first.focus().focus(window, cx);
        assert!(first.focus().is_focused(window));
    });
    cx.run_until_parked();
    assert_eq!(instance.get().active.as_deref(), Some("first"));
    view.update(cx, |fixture, cx| {
        fixture.0.value = Some(vec![text("second")]);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(instance.get().active.is_none());
    let second = instance.context().parts().get("item", "second").unwrap();
    let trigger = instance.context().parts().all("trigger").pop().unwrap();
    cx.update(|window, cx| trigger.focus().focus(window, cx));
    cx.update(|window, cx| window.focus_next(cx));
    assert!(cx.update(|window, _| second.focus().is_focused(window)));
}

#[gpui::test]
fn page_file_actions_use_public_keys_and_respect_labels_marks_and_vetoes(cx: &mut TestAppContext) {
    use crate::agent::{Access, Agent, Step};
    use gpui::AppContext as _;
    use serde_json::json;
    let controller = create_file_input_controller();
    let (_, cx) = cx.add_window_view(|_, _| {
        Fixture(FileInputOptions {
            controller: Some(controller.clone()),
            default_value: Some(vec![text("/private/a.txt"), text("/private/b.txt")]),
            multiple: true,
            on_value_change: Some(Rc::new(|files, details| {
                if files.is_empty()
                    && details.change.removed.len() > 1
                    && details.source == ChangeSource::Agent
                {
                    details.cancel();
                }
            })),
            ..Default::default()
        })
    });
    let binding = cx.new(|_| FileInputBinding::new("Attachments", &controller));
    let agent = cx.new(|cx| {
        let mut agent = Agent::default();
        agent.track(&binding, Access::Interactive, cx);
        agent
    });
    agent.update(cx, |agent, cx| {
        let snapshot = agent.call("snapshot", &json!({}), cx);
        assert!(!snapshot.to_string().contains("private"));
        let items = &snapshot[0]["items"];
        assert_eq!(items[0]["label"], "a.txt");
        let run = |action: &str, args| Step {
            target: "Attachments".into(),
            action: action.into(),
            args,
        };
        for action in ["setValue", "addFiles"] {
            assert!(
                agent
                    .act(&[run(action, vec![json!("outside.txt")])], cx)
                    .unwrap_err()
                    .message
                    .contains("takes files")
            );
        }
        let remove = |value| run("removeFile", vec![value]);
        assert!(
            agent
                .act(&[remove(json!("missing.txt"))], cx)
                .unwrap_err()
                .message
                .contains("a.txt, b.txt")
        );
        assert!(agent.act(&[run("clear", vec![])], cx).is_err());
        agent
            .confirm_item(
                "Attachments",
                items[0]["value"].clone(),
                Some("Approve".into()),
                cx,
            )
            .unwrap();
        assert!(agent.act(&[remove(json!("a.txt"))], cx).is_err());
        assert_eq!(controller.get_value().unwrap().len(), 2);
        agent
            .act_with(
                &[remove(json!("a.txt"))],
                |info, _| info.confirm.as_deref() == Some("Approve"),
                cx,
            )
            .unwrap();
        assert_eq!(controller.get_value(), Some(vec![text("/private/b.txt")]));
        agent.act(&[remove(items[1]["value"].clone())], cx).unwrap();
        assert_eq!(controller.get_value(), Some(vec![]));
        agent.act(&[run("clear", vec![])], cx).unwrap();
    });
}
