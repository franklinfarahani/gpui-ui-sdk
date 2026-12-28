use super::{Listbox, ListboxGroup, ListboxGroupLabel, ListboxGroupLabelProps, ListboxItem};
use crate::testing::{Mounted, mount};
use gpui::{Context, IntoElement, ParentElement, Render, TestAppContext, Window};
use std::{cell::Cell, rc::Rc};

#[derive(Clone, Copy, Default)]
enum Heading {
    #[default]
    Absent,
    Text(&'static str),
    FromState(&'static str),
    Named(&'static str),
}

impl Heading {
    fn part(self, id: &'static str) -> Option<ListboxGroupLabel> {
        let label = || ListboxGroupLabel::with_props(ListboxGroupLabelProps::default()).id(id);
        match self {
            Self::Absent => None,
            Self::Text(text) => Some(label().child(text)),
            Self::FromState(text) => Some(label().with_state(move |part, _| part.child(text))),
            Self::Named(name) => {
                Some(label().with_state(move |part, _| part.aria_label(name).child("F")))
            }
        }
    }
}

#[derive(Default)]
struct Groups {
    controller: super::ListboxController,
    headings: [Heading; 3],
    replacement: Heading,
    external: Option<&'static str>,
}

impl Render for Groups {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Listbox::with_options(Default::default())
            .id("group-labels")
            .controller(self.controller.clone())
            .aria_label("Produce")
            .children(self.external.map(|group| {
                ListboxGroupLabel::with_props(ListboxGroupLabelProps {
                    group: Some(group.into()),
                })
                .id("external")
                .child("In season")
            }))
            .child(
                ListboxGroup::with_props(())
                    .id("fruit-group")
                    .children(self.headings[0].part("fruit-heading"))
                    .children(self.replacement.part("fruit-replacement"))
                    .child(ListboxItem::new("apple").child("Apple")),
            )
            .child(
                ListboxGroup::with_props(())
                    .id("herb-group")
                    .children(self.headings[1].part("herb-heading"))
                    .child(ListboxItem::new("basil").child("Basil")),
            )
            .child(
                ListboxGroup::with_props(())
                    .id("nut-group")
                    .children(self.headings[2].part("nut-heading"))
                    .child(ListboxItem::new("almond").child("Almond")),
            )
    }
}

fn group_names(view: &mut Mounted<Groups>) -> [Option<String>; 3] {
    let tree = view.accessibility_tree().unwrap();
    let nodes = tree["nodes"].as_object().unwrap();
    ["Apple", "Basil", "Almond"].map(|option| {
        let group = nodes
            .values()
            .find(|node| {
                node["aria"]["role"] == "Group"
                    && node["children"].as_array().is_some_and(|children| {
                        children.iter().any(|id| {
                            let child = &nodes[id.as_str().unwrap()];
                            child["aria"]["role"] == "ListBoxOption"
                                && child["aria"]["label"] == option
                        })
                    })
            })
            .unwrap_or_else(|| panic!("missing group for {option}: {tree}"));
        group["aria"]["label"].as_str().map(str::to_owned)
    })
}

fn assert_names(view: &mut Mounted<Groups>, expected: [Option<&str>; 3]) {
    assert_eq!(
        group_names(view),
        expected.map(|name| name.map(str::to_owned))
    );
}

fn change(view: &mut Mounted<Groups>, change: impl FnOnce(&mut Groups)) {
    let root = view.root().clone();
    root.update(view.context(), |groups, cx| {
        change(groups);
        cx.notify();
    });
    view.settle();
}

#[gpui::test]
fn retained_listbox_groups_follow_replaced_empty_and_removed_headings(cx: &mut TestAppContext) {
    use Heading::{Absent, Text};

    let mut view = mount(cx, |_, _| Groups {
        headings: [Text("Fruit"), Text("Herbs"), Absent],
        ..Default::default()
    });
    assert_names(&mut view, [Some("Fruit"), Some("Herbs"), None]);

    // Mount the replacement while the previous heading is still attached.
    change(&mut view, |groups| groups.replacement = Text("Fresh fruit"));
    let names = group_names(&mut view);
    assert!(names[0].is_some());
    assert_eq!(names[1].as_deref(), Some("Herbs"));
    change(&mut view, |groups| groups.headings[0] = Absent);
    assert_names(&mut view, [Some("Fresh fruit"), Some("Herbs"), None]);

    change(&mut view, |groups| groups.replacement = Text(""));
    assert_names(&mut view, [None, Some("Herbs"), None]);
    change(&mut view, |groups| groups.replacement = Text("Orchard"));
    assert_names(&mut view, [Some("Orchard"), Some("Herbs"), None]);
    change(&mut view, |groups| groups.replacement = Absent);
    assert_names(&mut view, [None, Some("Herbs"), None]);
}

#[gpui::test]
fn listbox_groups_take_labels_from_state_built_heading_text(cx: &mut TestAppContext) {
    use Heading::{Absent, FromState, Text};

    let mut view = mount(cx, |_, _| Groups {
        headings: [Absent, Text("Herbs"), Absent],
        ..Default::default()
    });
    assert_names(&mut view, [None, Some("Herbs"), None]);
    change(&mut view, |groups| groups.headings[0] = FromState("Fruit"));
    assert_names(&mut view, [Some("Fruit"), Some("Herbs"), None]);
    change(&mut view, |groups| {
        groups.headings[0] = FromState("Orchard")
    });
    assert_names(&mut view, [Some("Orchard"), Some("Herbs"), None]);
    change(&mut view, |groups| groups.headings[0] = FromState(""));
    assert_names(&mut view, [None, Some("Herbs"), None]);
    change(&mut view, |groups| {
        groups.headings[0] = Heading::Named("Fresh")
    });
    assert_names(&mut view, [Some("Fresh"), Some("Herbs"), None]);
}

#[gpui::test]
fn listbox_groups_all_gain_names_when_three_headings_mount_together(cx: &mut TestAppContext) {
    use Heading::Text;

    let mut view = mount(cx, |_, _| Groups::default());
    assert_names(&mut view, [None, None, None]);
    let changes = Rc::new(Cell::new(0));
    let count = changes.clone();
    let instance = view.read(|host, _, _| host.controller.0.instance().unwrap());
    let _watch = instance.subscribe(move || count.set(count.get() + 1));
    change(&mut view, |groups| {
        groups.headings = [Text("Fruit"), Text("Herbs"), Text("Nuts")];
    });
    assert_names(&mut view, [Some("Fruit"), Some("Herbs"), Some("Nuts")]);
    assert_eq!(changes.get(), 1);
}

#[gpui::test]
fn listbox_heading_moves_between_explicit_group_ids(cx: &mut TestAppContext) {
    let mut view = mount(cx, |_, _| Groups {
        external: Some("fruit-group"),
        ..Default::default()
    });
    assert_names(&mut view, [Some("In season"), None, None]);
    change(&mut view, |groups| groups.external = Some("nut-group"));
    assert_names(&mut view, [None, None, Some("In season")]);
    change(&mut view, |groups| groups.external = None);
    assert_names(&mut view, [None, None, None]);
}

#[gpui::test]
fn listbox_item_icon_hides_authored_children_and_exposes_mirror(cx: &mut TestAppContext) {
    use super::{ListboxItemIcon, ListboxItemIconProps};
    use gpui::{Role, div, prelude::*, px};

    struct RowIcon(ListboxItemIconProps, Rc<Cell<bool>>);

    impl Render for RowIcon {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let expected = self.0.mirror;
            let rendered = self.1.clone();
            Listbox::with_options(Default::default())
                .aria_label("Fruit")
                .child(
                    ListboxItem::new("apple").child("Apple").child(
                        ListboxItemIcon::with_props(self.0)
                            .child(
                                div()
                                    .size(px(8.))
                                    .id("glyph")
                                    .role(Role::Image)
                                    .aria_label("Decorative fruit"),
                            )
                            .render(move |mut props, state, _, _| {
                                let attrs = props.attrs_mut();
                                assert_eq!(attrs.slot.as_deref(), Some("listbox-item-icon"));
                                assert!(attrs.hidden);
                                assert_eq!(attrs.role, Some(Role::Group));
                                assert_eq!(state.mirror, expected);
                                rendered.set(true);
                                props.apply(div())
                            }),
                    ),
                )
        }
    }

    for props in [
        ListboxItemIconProps::default(),
        ListboxItemIconProps { mirror: true },
    ] {
        let rendered = Rc::new(Cell::new(false));
        let mut view = mount(cx, |_, _| RowIcon(props, rendered.clone()));
        view.settle();
        assert!(rendered.get());
    }
}
