use crate::{
    autocomplete::{Autocomplete, AutocompleteOptions},
    combobox::{Combobox, ComboboxInputPlacement, ComboboxOptions, ComboboxParts},
    lists::{ListData, ListItem},
    testing::{Mounted, mount},
};
use gpui::{Render, TestAppContext, div, prelude::*, px};
use std::rc::Rc;

fn frameworks() -> ListData {
    Rc::from([
        ListItem::new("astro", "Astro").into(),
        ListItem::new("next", "Next.js").into(),
    ])
}

fn named_editor(
    label: &'static str,
    placement: ComboboxInputPlacement,
    virtualized: bool,
) -> ComboboxParts {
    let mut parts = ComboboxParts {
        input_placement: placement,
        virtualized_height: virtualized.then_some(px(64.)),
        input: Rc::new(move |editor| div().w(px(180.)).child(editor.aria_label(label).h(px(28.)))),
        item: Rc::new(|item| div().h(px(32.)).child(item.label)),
        ..Default::default()
    };
    if placement == ComboboxInputPlacement::Popup {
        parts.trigger = Some(Rc::new(|_, trigger| {
            div().child(trigger.child("Choose framework"))
        }));
    }
    parts
}

fn assert_results_named_by_editor<V: Render + 'static>(
    view: &mut Mounted<V>,
    label: &str,
    query: &str,
) {
    let tree = view
        .accessibility_tree()
        .expect("mounted native accessibility tree");
    let nodes = tree["nodes"].as_object().unwrap();
    let editor = nodes
        .values()
        .find(|node| node["aria"]["role"] == "TextInput" && node["aria"]["label"] == label)
        .unwrap_or_else(|| panic!("missing native editor named {label}: {tree}"));
    assert_eq!(editor["aria"]["value"].as_str().unwrap_or(""), query);
    let names: Vec<_> = nodes
        .values()
        .filter(|node| node["aria"]["role"] == "ListBox")
        .map(|node| node["aria"]["label"].as_str())
        .collect();
    assert_eq!(names, [Some(label)], "{tree}");
    assert!(nodes.values().any(|node| node["aria"]["role"] == "ListBoxOption"
        && node["aria"]["label"] == "Astro"), "{tree}");
}

#[gpui::test]
fn combobox_results_use_the_live_editor_name_in_anchor_and_popup(cx: &mut TestAppContext) {
    for (placement, virtualized) in [
        (ComboboxInputPlacement::Anchor, false),
        (ComboboxInputPlacement::Popup, true),
    ] {
        let mut view = mount(cx, |_, cx| {
            let mut options = ComboboxOptions::default()
                .items(frameworks())
                .default_open(true);
            options.label = Some("Root fallback".into());
            let mut combo = Combobox::new(options, cx);
            combo.set_parts(named_editor("Framework", placement, virtualized), cx);
            combo
        });
        assert_results_named_by_editor(&mut view, "Framework", "");

        let root = view.root().clone();
        root.update_in(view.context(), |combo, window, cx| {
            assert!(combo.set_query("Ast", Default::default(), window, cx));
        });
        assert_results_named_by_editor(&mut view, "Framework", "Ast");
        root.update(view.context(), |combo, cx| {
            combo.set_parts(named_editor("Stack", placement, virtualized), cx);
        });
        assert_results_named_by_editor(&mut view, "Stack", "Ast");
    }
}

#[gpui::test]
fn autocomplete_results_use_the_live_editor_name_for_regular_and_virtual_lists(
    cx: &mut TestAppContext,
) {
    let placement = ComboboxInputPlacement::Anchor;
    for virtualized in [false, true] {
        let mut view = mount(cx, |_, cx| {
            let mut autocomplete = Autocomplete::new(
                AutocompleteOptions {
                    items: frameworks(),
                    default_open: true,
                    label: Some("Root fallback".into()),
                    ..Default::default()
                },
                cx,
            );
            autocomplete.set_parts(named_editor("Framework", placement, virtualized), cx);
            autocomplete
        });
        assert_results_named_by_editor(&mut view, "Framework", "");

        let root = view.root().clone();
        root.update_in(view.context(), |autocomplete, window, cx| {
            assert!(autocomplete.set_value("Ast", Default::default(), window, cx));
        });
        assert_results_named_by_editor(&mut view, "Framework", "Ast");
        root.update(view.context(), |autocomplete, cx| {
            autocomplete.set_parts(named_editor("Stack", placement, virtualized), cx);
        });
        assert_results_named_by_editor(&mut view, "Stack", "Ast");
    }
}

#[gpui::test]
fn command_results_follow_the_live_field_name_instead_of_the_query(cx: &mut TestAppContext) {
    use crate::command::{Command, CommandDataItem, CommandEntry, CommandOptions};

    let mut view = mount(cx, |window, cx| {
        Command::new(
            "Framework",
            CommandOptions {
                items: vec![CommandEntry::Item(CommandDataItem::new("Astro"))],
                default_query: "Ast".into(),
                ..Default::default()
            },
            window,
            cx,
        )
    });
    assert_results_named_by_editor(&mut view, "Framework", "Ast");
    let root = view.root().clone();
    root.update(view.context(), |command, cx| command.set_label("Stack", cx));
    assert_results_named_by_editor(&mut view, "Stack", "Ast");
}

#[gpui::test]
fn a_changed_field_label_names_the_same_results_as_a_fresh_mount(cx: &mut TestAppContext) {
    use crate::field::{Field, FieldLabel};

    struct Form(gpui::Entity<Combobox>, &'static str);
    impl Render for Form {
        fn render(
            &mut self,
            _: &mut gpui::Window,
            _: &mut gpui::Context<Self>,
        ) -> impl IntoElement {
            Field::new()
                .child(FieldLabel::new().child(self.1))
                .child(Combobox::bind(&self.0))
        }
    }

    for initial in ["Framework", "Stack"] {
        let mut view = mount(cx, |_, cx| {
            Form(
                cx.new(|cx| {
                    Combobox::new(
                        ComboboxOptions::default()
                            .items(frameworks())
                            .default_open(true),
                        cx,
                    )
                }),
                initial,
            )
        });
        assert_results_named_by_editor(&mut view, initial, "");
        if initial != "Stack" {
            view.root().clone().update(view.context(), |form, cx| {
                form.1 = "Stack";
                cx.notify();
            });
            assert_results_named_by_editor(&mut view, "Stack", "");
        }
    }
}
