use super::*;
use crate::forms::FileRejectionReason;
use gpui::{Context, IntoElement, ParentElement, Render, TestAppContext};
use std::{cell::Cell, path::Path};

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

fn drop_fixture_dir() -> PathBuf {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let directory =
        std::env::temp_dir().join(format!("gpui-file-drop-{}-{id}", std::process::id()));
    std::fs::create_dir(&directory).unwrap();
    directory
}

#[gpui::test]
fn folder_drop_keeps_early_and_late_files_around_an_unreadable_path(cx: &mut TestAppContext) {
    let root = drop_fixture_dir();
    let folder = root.join("photos");
    std::fs::create_dir(&folder).unwrap();
    let early = folder.join("a.txt");
    let late = root.join("b.txt");
    for file in [
        &early,
        &late,
        &folder.join(".DS_Store"),
        &folder.join("desktop.ini"),
        &folder.join("Thumbs.db"),
    ] {
        std::fs::write(file, "example").unwrap();
    }
    let events = Rc::new(RefCell::new(Vec::new()));
    let controller = create_file_input_controller();
    let mut view = crate::testing::mount(cx, |_, _| {
        Fixture(FileInputOptions {
            controller: Some(controller.clone()),
            directory: true,
            on_value_change: Some(Rc::new({
                let events = events.clone();
                move |_, event| events.borrow_mut().push(event.clone())
            })),
            ..Default::default()
        })
    });
    let instance = controller.0.instance().unwrap();
    view.context().update(|_, cx| {
        instance.load_paths(
            vec![folder, root.join("missing"), late.clone()],
            FileInputValueChangeReason::Drop,
            cx,
        );
    });
    cx.run_until_parked();
    let files = controller.get_value().unwrap();
    assert_eq!(
        files.iter().map(|file| &file.path).collect::<Vec<_>>(),
        [&early, &late]
    );
    assert_eq!(
        files[0].relative_path.as_deref(),
        Some(Path::new("photos/a.txt"))
    );
    assert_eq!(events.borrow().len(), 1);
    assert!(events.borrow()[0].rejected.is_empty());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_dropped_folder_reads_all_250_files() {
    let folder = drop_fixture_dir();
    for index in 0..250 {
        std::fs::File::create(folder.join(format!("{index}.jpg"))).unwrap();
    }
    let mut paths = crate::forms::collect_paths(vec![folder.clone()], true, true)
        .into_iter()
        .map(|file| file.unwrap().path)
        .collect::<Vec<_>>();
    std::fs::remove_dir_all(&folder).unwrap();
    let mut expected = (0..250)
        .map(|index| folder.join(format!("{index}.jpg")))
        .collect::<Vec<_>>();
    paths.sort_unstable();
    expected.sort_unstable();
    assert_eq!(paths, expected);
}

#[gpui::test]
fn a_nested_folder_drop_submits_the_relative_paths_in_selection_order(cx: &mut TestAppContext) {
    use crate::form::{Form, FormController};
    use crate::forms::FormValue;

    struct Upload(
        FormController,
        FileInputController,
        Rc<RefCell<Option<FormData>>>,
    );
    impl Render for Upload {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let data = self.2.clone();
            Form::new()
                .controller(&self.0)
                .on_submit(move |submitted, _, _| *data.borrow_mut() = Some(submitted.clone()))
                .child(
                    FileInput::with_options(FileInputOptions {
                        controller: Some(self.1.clone()),
                        directory: true,
                        name: Some("documents".into()),
                        accept: Some(".md".into()),
                        ..Default::default()
                    })
                    .child(FileInputDropzone::new().child("Drop folder"))
                    .child(FileInputControl::new()),
                )
        }
    }

    let root = drop_fixture_dir();
    let docs = root.join("docs");
    std::fs::create_dir_all(docs.join("sub")).unwrap();
    std::fs::write(docs.join("a.md"), "A").unwrap();
    std::fs::write(docs.join("sub/b.md"), "BB").unwrap();
    let form = FormController::new();
    let files = create_file_input_controller();
    let data = Rc::new(RefCell::new(None));
    let mut view =
        crate::testing::mount(cx, |_, _| Upload(form.clone(), files.clone(), data.clone()));
    let position = view.part("file-input-dropzone").unwrap();
    view.context().simulate_event(gpui::FileDropEvent::Entered {
        position,
        paths: gpui::ExternalPaths([docs].into_iter().collect()),
    });
    view.context()
        .simulate_event(gpui::FileDropEvent::Submit { position });
    view.settle();
    view.context().update(|window, cx| form.submit(window, cx));
    let selected = files.get_value().unwrap();
    let submitted = data.take().expect("submitted the folder");
    let entries = submitted.get_all("documents");
    assert_eq!(entries.len(), 2);
    assert_eq!(selected.len(), 2);
    let mut paths = Vec::new();
    for (entry, file) in entries.into_iter().zip(selected) {
        assert_eq!(entry, &FormValue::File(file.clone()));
        assert_eq!(file.path, root.join(relative_path(&file)));
        paths.push((relative_path(&file).to_owned(), file.size));
    }
    // The OS supplies the enumeration order.
    paths.sort_unstable();
    assert_eq!(
        paths,
        [
            (PathBuf::from("docs/a.md"), 1),
            (PathBuf::from("docs/sub/b.md"), 2)
        ]
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn dropped_folder_caps_collected_files_without_counting_system_files() {
    let folder = drop_fixture_dir();
    for index in 0..1001 {
        std::fs::File::create(folder.join(index.to_string())).unwrap();
    }
    std::fs::File::create(folder.join(".DS_Store")).unwrap();
    let files = crate::forms::collect_paths(vec![folder.clone()], true, true);
    assert_eq!(files.len(), 1000);
    assert!(
        files
            .into_iter()
            .all(|file| file.unwrap().name() != ".DS_Store")
    );
    std::fs::remove_dir_all(folder).unwrap();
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
                events.borrow_mut().push(details.clone())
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
fn omitted_multiple_is_single_file_unless_directory_is_enabled(cx: &mut TestAppContext) {
    struct MultipleFixture {
        controller: FileInputController,
        multiple: Option<bool>,
        directory: bool,
        proposals: Rc<RefCell<Vec<FileInputValueChangeDetails>>>,
    }

    impl Render for MultipleFixture {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let proposals = self.proposals.clone();
            let input = FileInput::new()
                .controller(self.controller.clone())
                .directory(self.directory)
                .default_value(vec![text("original")])
                .on_value_change(move |_, details| proposals.borrow_mut().push(details.clone()));
            let input = match self.multiple {
                Some(multiple) => input.multiple(multiple),
                None => input,
            };
            input.child(FileInputTrigger::new())
        }
    }

    for (multiple, directory, accepts_both) in [
        (None, false, false),
        (Some(false), false, false),
        (Some(true), false, true),
        (Some(false), true, true),
    ] {
        let controller = create_file_input_controller();
        let proposals = Rc::new(RefCell::new(Vec::new()));
        let mut page = crate::testing::mount(cx, |_, _| MultipleFixture {
            controller: controller.clone(),
            multiple,
            directory,
            proposals: proposals.clone(),
        });
        page.context().update(|_, cx| {
            assert!(controller.add_files(
                vec![text("first"), text("second")],
                Default::default(),
                cx,
            ));
        });
        let proposals = proposals.borrow();
        assert_eq!(proposals.len(), 1);
        let details = &proposals[0];
        assert_eq!(details.reason, FileInputValueChangeReason::Imperative);
        if accepts_both {
            assert_eq!(details.added, [text("first"), text("second")]);
            assert!(details.removed.is_empty());
            assert!(details.rejected.is_empty());
            assert_eq!(
                controller.get_value().unwrap(),
                [text("original"), text("first"), text("second")]
            );
        } else {
            assert_eq!(details.added, [text("first")]);
            assert_eq!(details.removed, [text("original")]);
            assert_eq!(details.rejected.len(), 1);
            assert_eq!(details.rejected[0].file, text("second"));
            assert_eq!(
                details.rejected[0].reasons,
                [FileRejectionReason::TooManyFiles]
            );
            assert_eq!(controller.get_value().unwrap(), [text("first")]);
        }
    }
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
    assert_ne!(
        parts.get("item-remove", "first").unwrap().focus(),
        parts.get("item-remove", "second").unwrap().focus()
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
fn a_prompt_open_before_disable_cannot_apply_after_enabling_again(cx: &mut TestAppContext) {
    let controller = create_file_input_controller();
    let mut view = crate::testing::mount(cx, |_, _| {
        Fixture(FileInputOptions {
            controller: Some(controller.clone()),
            default_value: Some(vec![text("prior.txt")]),
            ..Default::default()
        })
    });
    view.keys("tab enter");
    assert!(cx.did_prompt_for_paths());
    let root = view.root().clone();
    for disabled in [true, false] {
        view.context().update(|_, cx| {
            root.update(cx, |root, cx| {
                root.0.disabled = disabled;
                cx.notify();
            });
        });
        view.settle();
    }
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    cx.simulate_path_prompt_response(|_| Some(vec![path.clone()]));
    view.settle();
    assert_eq!(controller.get_value(), Some(vec![text("prior.txt")]));

    view.context().update(|_, cx| assert!(controller.open(cx)));
    cx.simulate_path_prompt_response(|_| Some(vec![path.clone()]));
    view.settle();
    assert_eq!(controller.get_value().unwrap()[0].path, path);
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
fn mounted_file_input_disabling_guards_picker_drop_and_agent(cx: &mut TestAppContext) {
    use crate::{
        agent::{Access, Agent},
        field::FieldSet,
        page::AgentStep,
    };
    use gpui::{AppContext, Styled, div, px};
    use serde_json::json;

    struct Attachments {
        options: FileInputOptions,
        inherited: bool,
    }

    impl Render for Attachments {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let disabled = self.options.disabled || self.inherited;
            FieldSet::new().disabled(self.inherited).child(
                FileInput::with_options(self.options.clone())
                    .child(FileInputControl::new())
                    .child(
                        FileInputTrigger::new().render(move |mut props, state, _, _| {
                            assert_eq!(state.disabled, disabled);
                            assert_eq!(props.attrs_mut().disabled, disabled);
                            props.apply(div().w(px(100.)).h(px(26.)).child("Choose"))
                        }),
                    )
                    .child(FileInputDropzone::new().with_state(move |dropzone, state| {
                        assert_eq!(state.disabled, disabled);
                        dropzone.w(px(100.)).h(px(40.)).child("Drop files")
                    })),
            )
        }
    }

    let controller = create_file_input_controller();
    let proposals = Rc::new(Cell::new(0));
    let mut view = crate::testing::mount(cx, |_, _| Attachments {
        options: FileInputOptions {
            controller: Some(controller.clone()),
            default_value: Some(vec![text("/private/prior.txt")]),
            on_value_change: Some(Rc::new({
                let proposals = proposals.clone();
                move |_, _| proposals.set(proposals.get() + 1)
            })),
            ..Default::default()
        },
        inherited: true,
    });
    let root = view.root().clone();
    let (binding, agent) = view.context().update(|_, cx| {
        let binding = cx.new(|_| FileInputBinding::new("Attachments", &controller));
        let agent = cx.new(|cx| {
            let mut agent = Agent::default();
            agent.track(&binding, Access::Interactive, cx);
            agent
        });
        (binding, agent)
    });
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");

    for (direct, inherited) in [(true, false), (false, false), (false, true), (false, false)] {
        let disabled = direct || inherited;
        root.update(view.context(), |root, cx| {
            root.options.disabled = direct;
            root.inherited = inherited;
            cx.notify();
        });
        view.settle();
        let api = controller.0.instance().unwrap();
        let at = |slot| {
            api.context()
                .parts()
                .first(slot)
                .unwrap()
                .bounds()
                .unwrap()
                .center()
        };
        let before = api.get_value();
        let count = proposals.get();
        view.click(at("trigger"), gpui::Modifiers::none());
        assert_eq!(cx.did_prompt_for_paths(), !disabled);
        if !disabled {
            cx.simulate_path_prompt_response(|_| None);
            view.settle();
        }
        assert_eq!(api.get_value(), before);
        assert_eq!(proposals.get(), count);

        agent.update(view.context(), |agent, cx| {
            let snapshot = agent.call("snapshot", &json!({}), cx);
            assert_eq!(snapshot.as_array().unwrap().len(), 1);
            let state = &snapshot[0];
            assert_eq!(state["disabled"].as_bool().unwrap_or_default(), disabled);
            assert_eq!(state["items"][0]["label"], before[0].name());
            assert!(
                !snapshot
                    .to_string()
                    .contains(before[0].path.to_string_lossy().as_ref())
            );
            assert_eq!(
                state["actions"],
                if disabled {
                    json!([])
                } else {
                    json!(["removeFile", "clear"])
                }
            );
            let result = agent.act(
                &[AgentStep {
                    r#ref: "Attachments".into(),
                    action: "clear".into(),
                    args: vec![],
                }],
                cx,
            );
            assert_eq!(result.is_err(), disabled);
        });
        let position = at("dropzone");
        let visual = view.context();
        visual.simulate_event(gpui::FileDropEvent::Entered {
            position,
            paths: gpui::ExternalPaths([path.clone()].into_iter().collect()),
        });
        visual.simulate_event(gpui::FileDropEvent::Submit { position });
        view.settle();

        if disabled {
            assert_eq!(api.get_value(), before);
            assert_eq!(proposals.get(), count);
        } else {
            let files = api.get_value();
            assert_eq!(files.len(), 1);
            assert_eq!(files[0].path, path);
            assert_eq!(proposals.get(), count + 2);
        }
    }
    drop(binding);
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
        data.get("attachment"),
        Some(&crate::forms::FormValue::File(state.get_value()[0].clone()))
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
                .name("photos")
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
    let mut data = FormData::default();
    Control::entries(instance.as_ref(), &mut data);
    view.context()
        .update(|window, cx| Control::reset(instance.as_ref(), window, cx));
    assert_eq!(controller.get_value(), Some(vec![text("default")]));
    let entries = data.get_all("photos");
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0], &crate::forms::FormValue::File(text("default")));
    let crate::forms::FormValue::FileBytes(image) = entries[1] else {
        panic!("lost pasted image")
    };
    assert_eq!(&*image.bytes, &[4, 5, 6]);
    assert_eq!(image.mime_type.as_ref(), "image/png");
}

#[gpui::test]
fn clipboard_mixes_local_paths_and_url_backed_images_in_one_ordered_batch(cx: &mut TestAppContext) {
    let root = drop_fixture_dir();
    let image_path = root.join("photo.png");
    let text_path = root.join("notes.txt");
    let missing = root.join("missing.png");
    std::fs::write(&image_path, "local image bytes").unwrap();
    std::fs::write(&text_path, "text").unwrap();
    let controller = create_file_input_controller();
    let changes = Rc::new(RefCell::new(Vec::new()));
    let reports = Rc::new(RefCell::new(Vec::new()));
    let mut view = crate::testing::mount(cx, |_, _| {
        Fixture(FileInputOptions {
            controller: Some(controller.clone()),
            name: Some("attachments".into()),
            multiple: true,
            accept: Some("image/*".into()),
            max_files: Some(2),
            on_value_change: Some(Rc::new({
                let changes = changes.clone();
                move |_, details| changes.borrow_mut().push(details.clone())
            })),
            on_reject: Some(Rc::new({
                let reports = reports.clone();
                move |rejected, _| reports.borrow_mut().push(rejected.to_vec())
            })),
            ..Default::default()
        })
    });
    view.keys("tab");
    view.context().update(|_, cx| {
        use gpui::{
            ClipboardEntry, ClipboardItem, ClipboardString, ExternalPaths, Image, ImageFormat,
        };
        cx.write_to_clipboard(ClipboardItem {
            entries: vec![
                ClipboardEntry::String(ClipboardString::new(
                    "https://example.com/photo.png".into(),
                )),
                ClipboardEntry::Image(Image::from_bytes(ImageFormat::Png, vec![4, 5, 6])),
                ClipboardEntry::ExternalPaths(ExternalPaths(
                    [missing.clone(), image_path.clone(), text_path.clone()]
                        .into_iter()
                        .collect(),
                )),
                ClipboardEntry::Image(Image::from_bytes(ImageFormat::Png, vec![7, 8, 9])),
            ],
        });
    });
    view.keys("ctrl-v");
    view.settle();

    let submitted = controller.get_value().unwrap();
    assert_eq!(submitted.len(), 2);
    let instance = controller.0.instance().unwrap();
    assert_eq!(
        &*instance.in_memory_file(&submitted[0]).unwrap().bytes,
        &[4, 5, 6]
    );
    assert_eq!(submitted[1].path, image_path);
    let changes = changes.borrow();
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].reason, FileInputValueChangeReason::Paste);
    assert_eq!(changes[0].added, submitted);
    let rejected = &changes[0].rejected;
    assert_eq!(rejected.len(), 3);
    assert_eq!(rejected[0].file.path, missing);
    assert_eq!(
        rejected[0].reasons,
        [FileRejectionReason::Other("file-unreadable".into())]
    );
    assert_eq!(rejected[1].file.path, text_path);
    assert_eq!(rejected[1].reasons, [FileRejectionReason::FileType]);
    assert_eq!(rejected[2].reasons, [FileRejectionReason::TooManyFiles]);
    assert_eq!(reports.borrow().as_slice(), std::slice::from_ref(rejected));
    assert!(instance.in_memory_file(&rejected[2].file).is_none());

    let mut data = FormData::default();
    Control::entries(instance.as_ref(), &mut data);
    let entries = data.get_all("attachments");
    assert!(matches!(entries[0], crate::forms::FormValue::FileBytes(_)));
    assert_eq!(
        entries[1],
        &crate::forms::FormValue::File(submitted[1].clone())
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[gpui::test]
fn file_input_live_rules_match_a_fresh_mount_and_retained_files_use_capacity(
    cx: &mut TestAppContext,
) {
    for live in [true, false] {
        let controller = create_file_input_controller();
        let reports = Rc::new(RefCell::new(Vec::new()));
        let (view, cx) = cx.add_window_view(|_, _| {
            let reports = reports.clone();
            Fixture(FileInputOptions {
                controller: Some(controller.clone()),
                default_value: Some(vec![text("kept.txt")]),
                multiple: true,
                accept: Some(if live { ".txt" } else { "image/png" }.into()),
                max_files: Some(if live { 4 } else { 2 }),
                on_reject: Some(Rc::new(move |files, _| {
                    reports.borrow_mut().extend(files.iter().cloned());
                })),
                ..Default::default()
            })
        });
        if live {
            cx.update(|_, cx| {
                assert!(!controller.add_files(
                    vec![file("first.png", "image/png", 10)],
                    Default::default(),
                    cx
                ));
            });
            assert_eq!(reports.take()[0].reasons, [FileRejectionReason::FileType]);
            view.update(cx, |view, cx| {
                view.0.accept = Some("image/png".into());
                view.0.max_files = Some(2);
                cx.notify();
            });
            crate::testing::settle(cx);
        }
        let first = file("first.png", "Image/PNG; charset=utf-8", 10);
        cx.update(|_, cx| {
            assert!(controller.add_files(
                vec![first.clone(), file("second.png", "image/png", 10)],
                Default::default(),
                cx
            ));
        });
        assert_eq!(controller.get_value(), Some(vec![text("kept.txt"), first]));
        let rejected = reports.borrow();
        assert_eq!(rejected.len(), 1);
        assert_eq!(rejected[0].file.name(), "second.png");
        assert_eq!(rejected[0].reasons, [FileRejectionReason::TooManyFiles]);
    }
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
            max_files: Some(2),
            accept: Some("image/*".into()),
            ..FileInputOptions::default()
        })
    });
    let position = view.part("file-input-dropzone").expect("drop target");
    let instance = controller.0.instance().unwrap();
    let drag = |view: &mut crate::testing::Mounted<Fixture>, paths: &[&str]| {
        view.context().simulate_event(gpui::FileDropEvent::Entered {
            position,
            paths: gpui::ExternalPaths(paths.iter().map(PathBuf::from).collect()),
        });
        view.settle();
        let state = instance.get();
        assert_eq!(state.drags.len(), 1);
        state.drags.values().next().copied().unwrap()
    };
    for (paths, expected) in [
        (&["photo.png"][..], true),
        (&["wrong.pdf"], false),
        (&["photo.png", "wrong.pdf"], false),
        (&["photo.png", "other.png"], true),
        (&["undetermined", "unknown.kind"], true),
    ] {
        assert_eq!(drag(&mut view, paths), expected, "{paths:?}");
        view.context().simulate_event(gpui::FileDropEvent::Exited);
        view.settle();
        assert!(!controller.is_dragging());
    }
    view.context().update(|_, cx| {
        assert!(controller.add_files(
            vec![file("existing.png", "image/png", 1)],
            FileInputChangeOptions::default(),
            cx
        ));
    });
    assert!(!drag(&mut view, &["photo.png", "other.png"]));
    view.context().simulate_event(gpui::FileDropEvent::Exited);
    view.settle();
    assert!(drag(&mut view, &["photo.png"]));
    view.context().simulate_event(gpui::FileDropEvent::Exited);
    view.settle();

    let root = view.root().clone();
    root.update(view.context(), |fixture, cx| {
        fixture.0.max_files = Some(1);
        cx.notify();
    });
    view.settle();
    assert!(!drag(&mut view, &["photo.png"]));
    view.context().simulate_event(gpui::FileDropEvent::Exited);
    view.settle();

    root.update(view.context(), |fixture, cx| {
        fixture.0.max_files = Some(2);
        fixture.0.multiple = false;
        cx.notify();
    });
    view.settle();
    assert!(drag(&mut view, &["photo.png"]));
    view.context().simulate_event(gpui::FileDropEvent::Exited);
    view.settle();
    assert!(!drag(&mut view, &["photo.png", "other.png"]));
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
        data.get("attachment"),
        Some(&crate::forms::FormValue::File(selected.clone()))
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
    use crate::{
        agent::{Access, Agent},
        page::AgentStep,
    };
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
                    && details.removed.len() > 1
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
        let run = |action: &str, args| AgentStep {
            r#ref: "Attachments".into(),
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

#[gpui::test]
fn agent_keys_stay_distinct_for_controlled_duplicates_and_removal_retires_only_its_key(
    cx: &mut TestAppContext,
) {
    use crate::{
        agent::{Access, Agent},
        page::AgentStep,
    };
    use gpui::AppContext as _;
    use serde_json::{Value, json};

    struct RootFixture(FileInputOptions);

    impl Render for RootFixture {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            FileInput::with_options(self.0.clone())
                .id("duplicates")
                .child(FileInputTrigger::new().child("Choose files"))
        }
    }

    fn ids(snapshot: &Value) -> Vec<Value> {
        snapshot[0]["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["value"].clone())
            .collect()
    }

    let controller = create_file_input_controller();
    let original = text("/private/shared.txt");
    let revision = file("/private/shared.txt", "text/plain", 20);
    let initial = vec![original.clone(), original.clone(), revision.clone()];
    let requests = Rc::new(RefCell::new(Vec::new()));
    let (view, cx) = cx.add_window_view(|_, _| {
        RootFixture(FileInputOptions {
            controller: Some(controller.clone()),
            value: Some(initial.clone()),
            multiple: true,
            on_value_change: Some(Rc::new({
                let requests = requests.clone();
                move |next, details| {
                    requests
                        .borrow_mut()
                        .push((next.to_vec(), details.removed.clone()));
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
    let remove = |id: Value| AgentStep {
        r#ref: "Attachments".into(),
        action: "removeFile".into(),
        args: vec![id],
    };

    let keys = agent.update(cx, |agent, cx| {
        let snapshot = agent.call("snapshot", &json!({}), cx);
        assert!(!snapshot.to_string().contains("private"));
        let keys = ids(&snapshot);
        assert_eq!(keys.len(), 3);
        assert!(keys.iter().all(Value::is_u64));
        assert_ne!(keys[0], keys[1]);
        assert_ne!(keys[1], keys[2]);
        assert_ne!(keys[0], keys[2]);
        assert_eq!(ids(&agent.call("snapshot", &json!({}), cx)), keys);
        let failure = agent.act(&[remove(keys[1].clone())], cx).unwrap_err();
        assert!(failure.message.contains("owner did not apply"));
        assert_eq!(ids(&agent.call("snapshot", &json!({}), cx)), keys);
        keys
    });
    assert_eq!(controller.get_value(), Some(initial));
    let next = vec![original.clone(), revision];
    assert_eq!(
        requests.borrow().as_slice(),
        &[(next.clone(), vec![original])]
    );
    view.update(cx, |view, cx| {
        view.0.value = Some(next);
        cx.notify();
    });
    crate::testing::settle(cx);
    agent.update(cx, |agent, cx| {
        assert_eq!(
            ids(&agent.call("snapshot", &json!({}), cx)),
            [keys[0].clone(), keys[2].clone()]
        );
        assert!(agent.act(&[remove(keys[1].clone())], cx).is_err());
    });
}
