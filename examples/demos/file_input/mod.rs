// Adapted from UI SDK's File Input examples (Apache-2.0).
use crate::shared::styles;
use gpui::prelude::*;
use gpui_ui_sdk::file_input::*;

demos!(basic, page);

fn files(label: &'static str) -> FileInputList {
    FileInputList::new()
        .aria_label(label)
        .w_full()
        .flex()
        .flex_col()
        .with_state(|list, s| {
            list.children(s.value.iter().cloned().map(|file| {
                let name = file.name().to_owned();
                let size = format_file_size(file.size, None);
                FileInputItem::new()
                    .file(file)
                    .flex()
                    .gap_2()
                    .items_center()
                    .py_1()
                    .child(name)
                    .child(
                        gpui::div()
                            .flex_1()
                            .text_xs()
                            .text_color(styles::colors().muted)
                            .child(size),
                    )
                    .child(FileInputItemRemove::new().cursor_pointer().child("×"))
            }))
        })
}

fn trigger(label: &'static str) -> FileInputTrigger {
    let colors = styles::colors();
    FileInputTrigger::new()
        .aria_label(label)
        .bg(colors.ink)
        .text_color(colors.paper)
        .cursor_pointer()
        .px_3()
        .py_2()
        .rounded_md()
        .child(label)
}

#[cfg(test)]
#[gpui::test]
fn file_demos_expose_the_named_chooser_and_list(cx: &mut gpui::TestAppContext) {
    for (id, name, label) in [
        ("file-input/basic", "Browse Files", "Files"),
        ("file-input/page", "Upload Files", "Attachments"),
    ] {
        let view = crate::tests::mount(id, cx);
        let tree = view.update(|window, _| window.debug_a11y_tree_json().unwrap());
        assert!(tree.contains(name), "{id} trigger {tree}");
        assert!(tree.contains(label), "{id} list {tree}");
    }
}
