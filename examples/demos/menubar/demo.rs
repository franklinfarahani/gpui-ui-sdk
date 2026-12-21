use super::{MenuSpec, entries, menu, preview};
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::menu::{MenuEntry, MenuItem};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    preview(
        "Application",
        Default::default(),
        || {
            let mut undo = MenuItem::action("Undo", "Undo");
            undo.disabled = true;
            vec![
                MenuSpec(
                    "File",
                    vec![
                        MenuItem::action("New document", "New Document").into(),
                        MenuItem::action("Open", "Open…").into(),
                        MenuItem::submenu(
                            "Recent",
                            "Open Recent",
                            entries(["Q3 roadmap", "Launch checklist", "Offsite notes"]),
                        )
                        .into(),
                        MenuEntry::Separator,
                        MenuItem::submenu("Export", "Export", entries(["PDF", "Markdown", "HTML"]))
                            .into(),
                        MenuItem::action("Print", "Print…").into(),
                    ],
                    vec![
                        ("New document", "mod+n"),
                        ("Open", "mod+o"),
                        ("Print", "mod+p"),
                    ],
                ),
                MenuSpec(
                    "Edit",
                    vec![
                        undo.into(),
                        MenuItem::action("Redo", "Redo").into(),
                        MenuEntry::Separator,
                        MenuItem::action("Cut", "Cut").into(),
                        MenuItem::action("Copy", "Copy").into(),
                        MenuItem::action("Paste", "Paste").into(),
                        MenuEntry::Separator,
                        MenuItem::action("Find", "Find…").into(),
                    ],
                    vec![
                        ("Redo", "mod+shift+z"),
                        ("Cut", "mod+x"),
                        ("Copy", "mod+c"),
                        ("Paste", "mod+v"),
                        ("Find", "mod+f"),
                    ],
                ),
                menu(
                    "View",
                    vec![
                        MenuItem::checkbox("Ruler", "Show Ruler", false).into(),
                        MenuItem::checkbox("Word count", "Show Word Count", true).into(),
                        MenuEntry::Group(
                            Some("Appearance".into()),
                            ["Light", "Dark", "System"]
                                .map(|theme| {
                                    MenuItem::radio("appearance", theme, theme, theme == "System")
                                        .into()
                                })
                                .into(),
                        ),
                    ],
                ),
            ]
        },
        window,
        cx,
    )
}
