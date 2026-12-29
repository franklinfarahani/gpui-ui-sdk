// Adapted from UI SDK's Create Selection example (Apache-2.0).
use std::{cell::Cell, rc::Rc};

use gpui::{App, Toggled, Window, accesskit::Role, div, prelude::*, px};
use gpui_ui_sdk::{
    kernel::{
        Attrs, ChangeOptions, Focusable, PartContext, Primitive, PrimitiveContext, SlotDefinition,
        SlotFactory, StatePatch,
    },
    parts::{PartElement, PartSpec},
    selection::{SelectionModel, SelectionOptions, create_selection},
};

const FILES: [&str; 6] = [
    "notes.md",
    "budget.xlsx",
    "photo.jpg",
    "slides.key",
    "draft.docx",
    "logo.svg",
];

struct FileSelection {
    context: PrimitiveContext<Self>,
    model: SelectionModel<gpui_ui_sdk::kernel::ChangeReason>,
    replace_ranges: Cell<bool>,
}

impl Primitive for FileSelection {
    const NAME: &'static str = "demo-file-selection";
    type Options = ();
    type State = Vec<String>;
    type Key = &'static str;

    fn state(_: &()) -> Self::State {
        Vec::new()
    }

    fn setup(context: &PrimitiveContext<Self>) -> Self {
        let store = context.store().clone();
        let model = create_selection(
            context,
            SelectionOptions {
                key: |files| files,
                set: Rc::new(move |files, _| {
                    let mut patch = StatePatch::default();
                    patch.set("files", |selected| selected, files);
                    store.set(patch, false);
                    true
                }),
                order: Rc::new(|| FILES.into_iter().map(str::to_owned).collect()),
                multiple: Some(Rc::new(|| true)),
                selectable: None,
            },
        );
        Self {
            context: context.clone(),
            model,
            replace_ranges: Cell::new(false),
        }
    }

    fn slots() -> SlotFactory<Self> {
        SlotFactory::default()
            .slot(Root::slot())
            .slot(File::slot())
            .slot(ReplaceRanges::slot())
    }
}

struct Root;

impl PartSpec for Root {
    type Primitive = FileSelection;
    type Props = ();
    type State = usize;

    fn standalone() -> Option<()> {
        Some(())
    }

    fn slot() -> SlotDefinition<FileSelection, (), usize> {
        SlotDefinition::new("root", |files: &Vec<String>, _| files.len()).role(Role::Group)
    }
}

struct File;

impl PartSpec for File {
    type Primitive = FileSelection;
    type Props = &'static str;
    type State = bool;

    fn key(file: &&'static str, _: &gpui_ui_sdk::kernel::Scope) -> gpui::SharedString {
        (*file).into()
    }

    fn slot() -> SlotDefinition<FileSelection, Self::Props, bool> {
        SlotDefinition::new(
            "file",
            |files: &Vec<String>, part: &PartContext<FileSelection, Self::Props>| {
                files.iter().any(|file| file == *part.props)
            },
        )
        .role(Role::Button)
        .focusable(|_, _| Focusable::Tab)
        .attrs(|files, part| Attrs {
            toggled: Some(Toggled::from(files.iter().any(|file| file == *part.props))),
            ..Attrs::default()
        })
        .press(|part, press, _, cx| {
            let modifiers = press
                .event
                .map(gpui::ClickEvent::modifiers)
                .unwrap_or_default();
            let api = &part.instance;
            let options = ChangeOptions::default();
            if modifiers.shift {
                api.model
                    .extend(&part.props, None, Some(!api.replace_ranges.get()), options);
            } else if modifiers.control || modifiers.platform {
                api.model.toggle(&part.props, options);
            } else {
                api.model.choose(&part.props, options);
            }
            api.context.notify(cx);
        })
    }
}

struct ReplaceRanges;

impl PartSpec for ReplaceRanges {
    type Primitive = FileSelection;
    type Props = ();
    type State = bool;

    fn slot() -> SlotDefinition<FileSelection, (), bool> {
        SlotDefinition::new(
            "replace-ranges",
            |_, part: &PartContext<FileSelection, ()>| part.instance.replace_ranges.get(),
        )
        .role(Role::CheckBox)
        .focusable(|_, _| Focusable::Tab)
        .attrs(|_, part| Attrs {
            toggled: Some(Toggled::from(part.instance.replace_ranges.get())),
            ..Attrs::default()
        })
        .press(|part, _, _, cx| {
            let api = &part.instance;
            api.replace_ranges.set(!api.replace_ranges.get());
            api.context.notify(cx);
        })
    }
}

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    let colors = crate::shared::styles::colors();
    PartElement::<Root>::with_props(())
        .aria_label("File selection")
        .render(move |props, count, _, _| {
            props.apply(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .w_full()
                    .max_w(px(384.))
                    .child(format!("{count} selected")),
            )
        })
        .child(
            PartElement::<ReplaceRanges>::with_props(()).render(move |props, checked, _, _| {
                props.apply(div().cursor_pointer().text_sm().child(if *checked {
                    "☑ Ranges replace the selection"
                } else {
                    "☐ Ranges replace the selection"
                }))
            }),
        )
        .children(FILES.into_iter().map(move |file| {
            PartElement::<File>::with_props(file).render(move |props, selected, _, _| {
                let (paper, ink) = if *selected {
                    (colors.ink, colors.paper)
                } else {
                    (colors.paper, colors.ink)
                };
                props.apply(
                    div()
                        .cursor_pointer()
                        .border_1()
                        .border_color(colors.line)
                        .rounded_md()
                        .bg(paper)
                        .text_color(ink)
                        .px_3()
                        .py_1()
                        .child(file),
                )
            })
        }))
}
