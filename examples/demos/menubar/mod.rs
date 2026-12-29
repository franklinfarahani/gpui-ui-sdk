use crate::shared::{log, styles};
use gpui::{App, Context, Entity, Render, Window, div, prelude::*};
use gpui_ui_sdk::{
    menu::{Menu, MenuEntry, MenuItem, MenuItemKind, MenuParts, MenuSelection},
    menubar::{Menubar, MenubarOptions, MenubarOrientation},
    platform::ShortcutPlatform,
    shortcuts::{SHORTCUTS, Shortcuts, bind_shortcuts},
};
use std::rc::Rc;

demos!(demo, submenu, vertical);

type Shortcut = (&'static str, &'static str);

struct MenuSpec(&'static str, Vec<MenuEntry>, Vec<Shortcut>);

fn menu(label: &'static str, entries: Vec<MenuEntry>) -> MenuSpec {
    MenuSpec(label, entries, Vec::new())
}

fn entries<const N: usize>(items: [&str; N]) -> Vec<MenuEntry> {
    items
        .into_iter()
        .map(|item| MenuItem::action(item.to_owned(), item.to_owned()).into())
        .collect()
}

struct Preview {
    label: &'static str,
    options: MenubarOptions,
    menus: Vec<Entity<Menu>>,
    shortcuts: Entity<Shortcuts>,
}

impl Render for Preview {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let options = self.options.clone();
        let bar = Menubar::from_options(options.clone())
            .aria_label(self.label)
            .flex()
            .when(options.orientation == MenubarOrientation::Vertical, |bar| {
                bar.flex_col().items_start()
            })
            .when(options.rtl, |bar| bar.flex_row_reverse())
            .border_1()
            .border_color(colors.line)
            .rounded_md()
            .children(self.menus.iter().cloned());
        bind_shortcuts(div().child(bar), self.shortcuts.clone(), |_, _| {
            Default::default()
        })
    }
}

fn menu_parts() -> MenuParts {
    MenuParts {
        trigger: Rc::new(|state| {
            let colors = styles::colors();
            div()
                .px_3()
                .py_2()
                .rounded_md()
                .child(state.label)
                .when(state.open || state.focused, |d| d.bg(colors.surface_2))
                .when(state.disabled, |d| d.opacity(0.45))
        }),
        content: Rc::new(|_| {
            let colors = styles::colors();
            div()
                .p_1()
                .rounded_md()
                .border_1()
                .border_color(colors.line)
                .bg(colors.paper)
                .shadow_lg()
        }),
        item: Rc::new(|state| {
            let colors = styles::colors();
            div()
                .flex()
                .items_center()
                .justify_between()
                .min_w(gpui::px(160.))
                .h(gpui::px(30.))
                .px_2()
                .rounded_sm()
                .child(state.item.label)
                .when(state.highlighted || state.expanded, |d| {
                    d.bg(colors.surface_2)
                })
                .when(state.item.disabled, |d| d.opacity(0.45))
                .when(matches!(state.item.kind, MenuItemKind::Submenu(_)), |d| {
                    d.child("›")
                })
                .when(state.checked == Some(true), |d| d.child("✓"))
        }),
        group_label: Rc::new(|label| (label.clone(), div().px_2().py_1().text_xs().child(label))),
        separator: Rc::new(|| div().h(gpui::px(1.)).my_1().bg(styles::colors().line)),
    }
}

fn preview(
    label: &'static str,
    options: MenubarOptions,
    specs: impl FnOnce() -> Vec<MenuSpec>,
    window: &mut Window,
    cx: &mut App,
) -> Entity<Preview> {
    window.use_keyed_state("menubar-demo", cx, |window, cx| {
        let platform = if cx.platform_info().os == gpui::OperatingSystem::Mac {
            ShortcutPlatform::Apple
        } else {
            ShortcutPlatform::Other
        };
        let shortcuts = SHORTCUTS(window, cx);
        let menus = specs()
            .into_iter()
            .map(|MenuSpec(name, entries, keys)| {
                let menu = cx.new(|cx| Menu::new(name, entries, window, cx).parts(menu_parts()));
                menu.update(cx, |menu, cx| {
                    for (item, keys) in keys {
                        menu.register_shortcut(
                            &[name, item],
                            keys,
                            platform,
                            &shortcuts,
                            Default::default(),
                            cx,
                        );
                    }
                });
                cx.subscribe(&menu, |_, _, event: &MenuSelection, _| {
                    if let Some(value) = event.path.last() {
                        if let Some(checked) = event.checked {
                            log(format!("{value} {}", if checked { "on" } else { "off" }));
                        } else {
                            log(format!("Chose {value}"));
                        }
                    }
                })
                .detach();
                menu
            })
            .collect();
        Preview {
            label,
            options,
            menus,
            shortcuts,
        }
    })
}

#[cfg(test)]
mod tests {
    use crate::tests::{mount, nodes, press};
    use gpui::TestAppContext;

    #[gpui::test]
    fn menubar_demo_switches_menus_with_the_keyboard(cx: &mut TestAppContext) {
        let cx = mount("menubar/demo", cx);
        assert!(
            nodes("MenuBar", cx)
                .iter()
                .any(|aria| aria["label"] == "Application")
        );
        press("tab down", cx);
        assert!(nodes("Menu", cx).iter().any(|aria| aria["label"] == "File"));
        press("right", cx);
        assert!(nodes("Menu", cx).iter().any(|aria| aria["label"] == "Edit"));
    }

    #[gpui::test]
    fn vertical_menubar_demo_opens_sideways_and_closes_back(cx: &mut TestAppContext) {
        let cx = mount("menubar/vertical", cx);
        assert!(
            nodes("MenuBar", cx)
                .iter()
                .any(|aria| aria["orientation"] == "Vertical")
        );
        press("tab down right", cx);
        assert!(
            nodes("Menu", cx)
                .iter()
                .any(|aria| aria["label"] == "Drafts")
        );
        press("left", cx);
        assert!(nodes("Menu", cx).is_empty());
    }
}
