// Adapted from UI SDK's Create Selection examples (Apache-2.0).
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use gpui::{App, SharedString, Window, accesskit::Role, div, prelude::*, px, rgb};
use gpui_ui_sdk::{
    kernel::{
        Attrs, ChangeOptions, ChangeReason, Focusable, InputEvent, PartContext, Primitive,
        PrimitiveContext, Scope, SlotDefinition, SlotFactory, StatePatch,
    },
    parts::{PartElement, PartSpec},
    selection::{SelectionModel, SelectionOptions, create_selection},
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Scene {
    Files,
    Single,
    Multiple,
    Selectable,
    Gallery,
    Members,
}

const FILES: [(&str, &str); 8] = [
    ("Trip photos", "24 items"),
    ("Receipts", "9 items"),
    ("Budget.xlsx", "48 KB"),
    ("Meeting notes.md", "6 KB"),
    ("Pitch deck.key", "12 MB"),
    ("Cover.png", "2.1 MB"),
    ("Teaser.mp4", "86 MB"),
    ("Jingle.mp3", "3.4 MB"),
];
const PLANS: [(&str, &str); 3] = [
    ("Free", "$0"),
    ("Pro", "$12 / month"),
    ("Team", "$30 / month"),
];
const TOPPINGS: [(&str, &str); 5] = [
    ("Cheese", ""),
    ("Basil", ""),
    ("Olives", ""),
    ("Mushrooms", ""),
    ("Peppers", ""),
];
const SELECTABLE: [(&str, &str); 5] = [
    ("Hollis Grant", "Owner"),
    ("Inès Moreau", ""),
    ("Kofi Mensah", ""),
    ("Wren Takahashi", ""),
    ("Tomasz Wójcik", ""),
];
const PHOTOS: [(&str, &str); 12] = [
    ("Dunes at noon", ""),
    ("Harbor at dawn", ""),
    ("Spring meadow", ""),
    ("Pine ridge", ""),
    ("Red canyon", ""),
    ("Glacier lake", ""),
    ("City at dusk", ""),
    ("Orchard in fall", ""),
    ("Quiet shore", ""),
    ("Misty moor", ""),
    ("Sea cliffs", ""),
    ("Lavender field", ""),
];
const PALETTES: [(u32, u32); 12] = [
    (0xf4d9a8, 0xc98d4e),
    (0xf7c9b6, 0x56708c),
    (0xbfe3f2, 0x6fae5c),
    (0xcfe0d6, 0x2f5d50),
    (0xf9d7a0, 0xb5533c),
    (0xd7ecf7, 0x7fb2c9),
    (0xc9b6e4, 0x47406b),
    (0xf2e3b3, 0xc7702f),
    (0xbfe9e4, 0xd8c39a),
    (0xd9dde0, 0x7c8a72),
    (0xa9d3f0, 0x8d8f98),
    (0xf3cfdc, 0x8566b0),
];
const ROSTER: [(&str, &str); 5] = [
    ("Noor", "noor@example.com"),
    ("Mateo", "mateo@example.com"),
    ("Yuki", "yuki@example.com"),
    ("Amara", "amara@example.com"),
    ("Jonas", "jonas@example.com"),
];

impl Scene {
    fn items(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Self::Files => &FILES,
            Self::Single => &PLANS,
            Self::Multiple => &TOPPINGS,
            Self::Selectable => &SELECTABLE,
            Self::Gallery => &PHOTOS,
            Self::Members => &ROSTER,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Files => "Files",
            Self::Single => "Plan",
            Self::Multiple => "Toppings",
            Self::Selectable => "Members",
            Self::Gallery => "Photos to share",
            Self::Members => "Team members",
        }
    }

    fn permits(self, name: &str) -> bool {
        !matches!(
            (self, name),
            (Self::Selectable, "Hollis Grant") | (Self::Members, "Noor")
        )
    }
}

#[derive(Clone, PartialEq)]
struct State {
    selected: Vec<String>,
    starred: Vec<String>,
    roles: Vec<&'static str>,
    shared: usize,
}

struct Picker {
    context: PrimitiveContext<Self>,
    selection: SelectionModel<ChangeReason>,
    kept: Rc<RefCell<Vec<&'static str>>>,
    focused: Cell<Option<&'static str>>,
    scene: Scene,
}

impl Primitive for Picker {
    const NAME: &'static str = "selection-example";
    type Options = Scene;
    type State = State;
    type Key = &'static str;

    fn state(scene: &Scene) -> State {
        let initial = match scene {
            Scene::Multiple => Some("Cheese"),
            Scene::Selectable => Some("Hollis Grant"),
            _ => None,
        };
        State {
            selected: initial.into_iter().map(str::to_owned).collect(),
            starred: vec!["Budget.xlsx".to_owned()],
            roles: vec!["Owner", "Admin", "Member", "Member", "Member"],
            shared: 0,
        }
    }

    fn setup(context: &PrimitiveContext<Self>) -> Self {
        let scene = *context.options();
        let store = context.store().clone();
        let kept = Rc::new(RefCell::new(
            scene
                .items()
                .iter()
                .map(|(name, _)| *name)
                .collect::<Vec<_>>(),
        ));
        let order = kept.clone();
        let selection = create_selection(
            context,
            SelectionOptions {
                key: |state| &state.selected,
                set: Rc::new(move |selected, _| {
                    if scene == Scene::Gallery && selected.len() > 4 {
                        return false;
                    }
                    if scene == Scene::Single {
                        crate::shared::log(selected.first().map_or_else(
                            || "Cleared the plan".to_owned(),
                            |name| format!("Chose {name}"),
                        ));
                    }
                    let mut patch = StatePatch::<State, _>::default();
                    patch.set("selected", |s| &mut s.selected, selected);
                    store.set(patch, false);
                    true
                }),
                order: Rc::new(move || {
                    order
                        .borrow()
                        .iter()
                        .map(|name| (*name).to_owned())
                        .collect()
                }),
                multiple: Some(Rc::new(move || scene != Scene::Single)),
                selectable: Some(Rc::new(move |key| scene.permits(key))),
            },
        );
        Self {
            context: context.clone(),
            selection,
            kept,
            focused: Cell::default(),
            scene,
        }
    }

    fn slots() -> SlotFactory<Self> {
        SlotFactory::default()
            .slot(Row::slot())
            .slot(Action::slot())
    }
}

impl Picker {
    fn clear(&self) {
        let mut patch = StatePatch::<State, _>::default();
        patch.set("selected", |s| &mut s.selected, Vec::new());
        self.context.store().set(patch, false);
    }

    fn apply_to_selection(&self, action: &str) {
        let store = self.context.store();
        let State {
            selected,
            mut starred,
            mut roles,
            ..
        } = store.get();
        if selected.is_empty() {
            return;
        }
        let mut patch = StatePatch::<State, _>::default();
        match action {
            "Star" => {
                if selected.iter().all(|name| starred.contains(name)) {
                    starred.retain(|name| !selected.contains(name));
                } else {
                    for name in selected {
                        if !starred.contains(&name) {
                            starred.push(name);
                        }
                    }
                }
                patch.set("starred", |s| &mut s.starred, starred);
            }
            "Share Photos" => {
                patch.set("shared", |s| &mut s.shared, selected.len());
                patch.set("selected", |s| &mut s.selected, Vec::new());
            }
            "Make Admin" | "Make Member" => {
                let role = if action == "Make Admin" {
                    "Admin"
                } else {
                    "Member"
                };
                for (index, (name, _)) in ROSTER.iter().enumerate() {
                    if selected.iter().any(|key| key == *name) {
                        roles[index] = role;
                    }
                }
                patch.set("roles", |s| &mut s.roles, roles);
            }
            _ => return,
        }
        store.set(patch, false);
    }

    fn delete(&self, cx: &mut App) {
        let selected = self.context.store().get().selected;
        self.kept
            .borrow_mut()
            .retain(|name| !selected.iter().any(|key| key == *name));
        self.clear();
        self.focused.set(None);
        self.context.notify(cx);
    }

    fn focused(&self) -> Option<&'static str> {
        self.focused
            .get()
            .filter(|name| self.kept.borrow().contains(name))
            .or_else(|| self.kept.borrow().first().copied())
    }

    fn keydown(
        &self,
        key: &'static str,
        event: &gpui::KeyDownEvent,
        window: &mut Window,
        cx: &mut App,
    ) {
        let stroke = &event.keystroke;
        let details = ChangeOptions {
            event: Some(InputEvent::Key(event.clone())),
            ..Default::default()
        };
        let command = stroke.modifiers.control || stroke.modifiers.platform;
        match stroke.key.as_str() {
            "enter" if self.scene == Scene::Single && self.selection.is_selected(key) => {
                crate::shared::log(format!("Continuing with {key}"));
            }
            "space" if !event.is_held => self.selection.toggle(key, details),
            "a" | "A" if command => self.selection.toggle_all(details),
            "delete" | "backspace" if self.scene == Scene::Files => self.delete(cx),
            stroke => {
                let delta: isize = match (self.scene, stroke) {
                    (Scene::Gallery, "up") => -4,
                    (Scene::Gallery, "down") => 4,
                    (Scene::Gallery | Scene::Multiple, "left") => -1,
                    (Scene::Gallery | Scene::Multiple, "right") => 1,
                    (scene, "up") if scene != Scene::Multiple => -1,
                    (scene, "down") if scene != Scene::Multiple => 1,
                    _ => return,
                };
                let items = self.kept.borrow();
                let Some(index) = items.iter().position(|item| *item == key) else {
                    return;
                };
                let name = items[index.saturating_add_signed(delta).min(items.len() - 1)];
                if event.keystroke.modifiers.shift {
                    self.selection.extend(name, Some(key), None, details);
                } else {
                    self.selection.set_anchor(Some(name));
                }
                if let Some(part) = self.context.parts().get("file", name) {
                    part.focus().focus(window, cx);
                    self.focused.set(Some(name));
                }
            }
        }
        window.prevent_default();
        cx.stop_propagation();
        self.context.notify(cx);
    }
}

struct Root<const KIND: u8>;

impl<const KIND: u8> PartSpec for Root<KIND> {
    type Primitive = Picker;
    type Props = ();
    type State = String;
    fn standalone() -> Option<Scene> {
        Some(match KIND {
            0 => Scene::Files,
            1 => Scene::Single,
            2 => Scene::Multiple,
            3 => Scene::Selectable,
            4 => Scene::Gallery,
            _ => Scene::Members,
        })
    }
    fn slot() -> SlotDefinition<Picker, (), String> {
        SlotDefinition::new("root", |state: &State, part: &PartContext<Picker, ()>| {
            let selected = state.selected.len();
            match part.instance.scene {
                Scene::Files if part.instance.kept.borrow().is_empty() => {
                    "Nothing left in this folder.".to_owned()
                }
                Scene::Files if selected == 0 => {
                    format!("{} files", part.instance.kept.borrow().len())
                }
                Scene::Members if selected == 0 => format!("{} people", ROSTER.len()),
                Scene::Gallery if selected > 0 => format!("{selected} of 4 picked"),
                Scene::Gallery if state.shared > 0 => format!("Shared {} photos.", state.shared),
                Scene::Gallery => "Pick up to 4 photos.".to_owned(),
                Scene::Files | Scene::Members => format!("{selected} selected"),
                _ => String::new(),
            }
        })
        .role(Role::ListBox)
        // Each row handles navigation while it has focus.
        .keys(&[])
    }
}

struct Row;

impl PartSpec for Row {
    type Primitive = Picker;
    type Props = &'static str;
    type State = (bool, bool, &'static str);
    fn key(name: &&'static str, _: &Scope) -> SharedString {
        (*name).into()
    }
    fn slot() -> SlotDefinition<Picker, Self::Props, Self::State> {
        SlotDefinition::new(
            "file",
            |state: &State, part: &PartContext<Picker, Self::Props>| {
                let name = *part.props;
                let role = ROSTER
                    .iter()
                    .position(|(key, _)| *key == name)
                    .map_or("", |index| state.roles[index]);
                (
                    state.selected.iter().any(|key| key == name),
                    state.starred.iter().any(|key| key == name),
                    role,
                )
            },
        )
        .role(Role::ListBoxOption)
        .focusable(|_, part| {
            if part.instance.focused() == Some(*part.props) {
                Focusable::Tab
            } else {
                Focusable::Programmatic
            }
        })
        .attrs(|state, part| Attrs {
            selected: Some(state.selected.iter().any(|key| key == *part.props)),
            disabled: !part.instance.scene.permits(&part.props),
            ..Attrs::default()
        })
        .present(|_, part| part.instance.kept.borrow().contains(&part.props))
        .on_key_down(|part, event, window, cx| {
            part.instance.keydown(*part.props, event, window, cx)
        })
        .press(|part, press, window, cx| {
            let api = &part.instance;
            let name = *part.props;
            api.focused.set(Some(name));
            part.handle.focus().focus(window, cx);
            let modifiers = press
                .event
                .map(gpui::ClickEvent::modifiers)
                .unwrap_or_default();
            let details = ChangeOptions {
                event: press.event.cloned().map(InputEvent::Click),
                ..Default::default()
            };
            if modifiers.shift {
                api.selection.extend(name, None, None, details);
            } else if modifiers.control
                || modifiers.platform
                || !matches!(api.scene, Scene::Files | Scene::Single)
            {
                api.selection.toggle(name, details);
            } else {
                api.selection.choose(name, details);
            }
            api.context.notify(cx);
        })
    }
}

struct Action;

impl PartSpec for Action {
    type Primitive = Picker;
    type Props = &'static str;
    type State = (String, bool);
    fn key(name: &&'static str, _: &Scope) -> SharedString {
        (*name).into()
    }
    fn slot() -> SlotDefinition<Picker, Self::Props, Self::State> {
        SlotDefinition::new(
            "action",
            |state: &State, part: &PartContext<Picker, Self::Props>| {
                let label = if *part.props == "Star"
                    && !state.selected.is_empty()
                    && state
                        .selected
                        .iter()
                        .all(|name| state.starred.contains(name))
                {
                    "Unstar"
                } else {
                    *part.props
                };
                (label.to_owned(), !state.selected.is_empty())
            },
        )
        .role(Role::Button)
        .focusable(|_, _| Focusable::Tab)
        .present(|_, part| *part.props != "Restore Files" || part.instance.kept.borrow().is_empty())
        .press(|part, _, _, cx| {
            let api = &part.instance;
            match *part.props {
                "Select all" => api.selection.toggle_all(ChangeOptions::default()),
                "Delete" => api.delete(cx),
                "Restore Files" => {
                    *api.kept.borrow_mut() = FILES.iter().map(|(name, _)| *name).collect()
                }
                other => api.apply_to_selection(other),
            }
            api.context.notify(cx);
        })
    }
}

pub(super) fn example<const KIND: u8>(scene: Scene) -> impl IntoElement {
    let colors = crate::shared::styles::colors();
    let actions: &[&str] = match scene {
        Scene::Files => &["Star", "Delete", "Restore Files"],
        Scene::Gallery => &["Share Photos"],
        Scene::Members => &["Select all", "Make Admin", "Make Member"],
        _ => &[],
    };
    PartElement::<Root<KIND>>::with_props(())
        .aria_label(scene.label())
        .render(move |props, status, _, _| {
            props.apply(div().when(!status.is_empty(), |root| {
                root.child(
                    div()
                        .id("selection-status")
                        .role(Role::Status)
                        .text_sm()
                        .child(status.clone()),
                )
            }))
        })
        .flex()
        .gap_2()
        .w_full()
        .max_w(px(500.))
        .when(matches!(scene, Scene::Gallery | Scene::Multiple), |root| {
            root.flex_wrap()
        })
        .when(!matches!(scene, Scene::Gallery | Scene::Multiple), |root| {
            root.flex_col()
        })
        .children(
            scene
                .items()
                .iter()
                .enumerate()
                .map(move |(index, &(name, detail))| {
                    PartElement::<Row>::with_props(name)
                        .aria_label(name)
                        .render(move |props, (selected, starred, role), _, _| {
                            let row = div()
                                .flex()
                                .justify_between()
                                .gap_2()
                                .px_3()
                                .py_1()
                                .cursor_pointer()
                                .border_1()
                                .border_color(if *selected { colors.ink } else { colors.line })
                                .rounded_md()
                                .bg(if *selected {
                                    colors.surface_2
                                } else {
                                    colors.paper
                                })
                                .child(name)
                                .when(!detail.is_empty(), |row| {
                                    row.child(div().text_sm().child(detail))
                                })
                                .when(!role.is_empty(), |row| row.child(*role))
                                .when(scene == Scene::Files && *starred, |row| row.child("★"));
                            props.apply(if scene == Scene::Gallery {
                                let (sky, land) = PALETTES[index];
                                row.flex_col().w(px(116.)).child(
                                    div()
                                        .h(px(44.))
                                        .bg(rgb(sky))
                                        .flex()
                                        .items_end()
                                        .child(div().h(px(15.)).w_full().bg(rgb(land))),
                                )
                            } else {
                                row
                            })
                        })
                }),
        )
        .children(actions.iter().map(move |&action| {
            PartElement::<Action>::with_props(action).render(
                move |props, (label, selected), _, _| {
                    props.apply(
                        div()
                            .px_3()
                            .py_1()
                            .rounded_md()
                            .border_1()
                            .border_color(colors.line)
                            .bg(if *selected {
                                colors.surface_2
                            } else {
                                colors.paper
                            })
                            .child(label.clone()),
                    )
                },
            )
        }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::TestAppContext;
    use gpui_ui_sdk::kernel::define_primitive;

    #[test]
    fn selection_actions_report_the_fields_they_write_in_one_patch() {
        for (scene, action, keys) in [
            (Scene::Files, "Star", vec!["starred"]),
            (Scene::Members, "Make Admin", vec!["roles"]),
            (Scene::Gallery, "Share Photos", vec!["shared", "selected"]),
        ] {
            let picker = define_primitive::<Picker>().create("picker", scene);
            let store = picker.context().store();
            let mut patch = StatePatch::<State, _>::default();
            patch.set(
                "selected",
                |s| &mut s.selected,
                vec![scene.items()[2].0.to_owned()],
            );
            store.set(patch, false);
            let writes = Rc::new(RefCell::new(Vec::new()));
            let _listener = store.subscribe({
                let writes = writes.clone();
                move |update| writes.borrow_mut().push(update.changed.clone())
            });
            picker.apply_to_selection(action);
            assert_eq!(*writes.borrow(), [keys]);
        }
    }

    #[gpui::test]
    fn selection_space_toggles_a_plan_and_enter_continues(cx: &mut TestAppContext) {
        let view = crate::tests::mount("behaviors/selection-single", cx);
        crate::tests::press("tab down space enter", view);
        assert_eq!(
            crate::shared::LOGGED.take(),
            ["Chose Pro", "Continuing with Pro"]
        );
        let options = crate::tests::nodes("ListBoxOption", view);
        assert!(
            options
                .iter()
                .any(|option| option["label"] == "Pro" && option["selected"] == true)
        );
        crate::tests::press("space", view);
        assert_eq!(crate::shared::LOGGED.take(), ["Cleared the plan"]);
    }
}
