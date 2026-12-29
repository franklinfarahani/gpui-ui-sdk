// Adapted from UI SDK’s reactions guide (Apache-2.0).
use std::rc::Rc;

use crate::shared::styles;
use gpui::{App, BoxShadow, Role, SharedString, Toggled, Window, prelude::*, px};
use gpui_ui_sdk::{
    focus::{
        Orientation, RovingFocus, RovingFocusItem, RovingFocusKey, RovingFocusOptions,
        create_roving_focus,
    },
    kernel::{
        Attrs, Focusable, PartContext, Primitive, PrimitiveContext, PropKind, PropSchema,
        SlotDefinition, SlotFactory, StatePatch,
    },
    parts::{PartElement, PartSpec},
};

demos!(reactions, reactions_state, reactions_keyboard, dark_mode);

#[derive(Clone, Default, PartialEq)]
struct ReactionsState {
    picked: Vec<SharedString>,
    focused: Option<SharedString>,
}

#[derive(Clone, Copy, PartialEq)]
enum Presentation {
    State,
    Keyboard,
    Toolbar,
}

struct Reactions {
    context: PrimitiveContext<Self>,
    roving: Option<RovingFocus<SharedString>>,
}

impl Reactions {
    fn toggle(&self, key: &SharedString, cx: &mut App) {
        let store = self.context.store();
        let mut picked = store.get().picked;
        if let Some(index) = picked.iter().position(|item| item == key) {
            picked.remove(index);
        } else {
            picked.push(key.clone());
        }
        let mut patch = StatePatch::<ReactionsState, _>::default();
        patch.set("picked", |s| &mut s.picked, picked);
        store.set(patch, false);
        self.context.notify(cx);
    }
}

impl Primitive for Reactions {
    const NAME: &'static str = "reactions";
    type Options = Presentation;
    type State = ReactionsState;
    type Key = &'static str;

    fn state(_: &Presentation) -> ReactionsState {
        ReactionsState::default()
    }

    fn setup(context: &PrimitiveContext<Self>) -> Self {
        let roving = (*context.options() != Presentation::State).then(|| {
            let read = context.store().clone();
            let write = read.clone();
            let mut options = RovingFocusOptions::new(
                "reaction",
                RovingFocusKey {
                    get: Rc::new(move || read.get().focused),
                    set: Rc::new(move |focused| {
                        let mut patch = StatePatch::<ReactionsState, _>::default();
                        patch.set("focused", |s| &mut s.focused, focused);
                        write.set(patch, false);
                    }),
                },
            );
            options.orientation = Some(Rc::new(|| Orientation::Horizontal));
            create_roving_focus(options)
        });
        Self {
            context: context.clone(),
            roving,
        }
    }

    fn slots() -> SlotFactory<Self> {
        SlotFactory::default()
            .slot(ReactionsRoot::<STATE>::slot())
            .slot(Reaction::slot())
    }
}

pub(crate) const STATE: u8 = 0;
pub(crate) const KEYBOARD: u8 = 1;
pub(crate) const TOOLBAR: u8 = 2;

struct ReactionsRoot<const STEP: u8>;

impl<const STEP: u8> PartSpec for ReactionsRoot<STEP> {
    type Primitive = Reactions;
    type Props = ();
    type State = ();

    fn standalone() -> Option<Presentation> {
        Some(match STEP {
            STATE => Presentation::State,
            KEYBOARD => Presentation::Keyboard,
            _ => Presentation::Toolbar,
        })
    }

    fn slot() -> SlotDefinition<Reactions, (), ()> {
        SlotDefinition::new("root", |_, _| ())
            .roles(&[Role::Toolbar])
            .keys(&[])
            .attrs(|_, root| Attrs {
                role: (*root.instance.context().options() == Presentation::Toolbar)
                    .then_some(Role::Toolbar),
                ..Attrs::default()
            })
    }
}

struct Reaction;

impl PartSpec for Reaction {
    type Primitive = Reactions;
    type Props = SharedString;
    type State = bool;

    fn slot() -> SlotDefinition<Reactions, SharedString, bool> {
        SlotDefinition::<Reactions, SharedString, _>::new("reaction", |state, part| {
            state.picked.contains(part.handle.key())
        })
        .key(SharedString::clone)
        .props(PropSchema::default().with("value", PropKind::String))
        .role(Role::Button)
        .attrs(|state, part| Attrs {
            toggled: Some(Toggled::from(state.picked.contains(part.handle.key()))),
            ..Attrs::default()
        })
        .focusable(|_, part| {
            if let Some(roving) = &part.instance.roving {
                let item = RovingFocusItem {
                    key: part.handle.key().clone(),
                    props: part.props.clone(),
                    el: part.handle.clone(),
                };
                if roving.tab_index(&item) != 0 {
                    return Focusable::Programmatic;
                }
            }
            Focusable::Tab
        })
        .press(|part, _, window, cx| {
            part.handle.focus().focus(window, cx);
            part.instance.toggle(part.handle.key(), cx);
        })
        .on_key_down(|part, event, window, cx| {
            if let Some(roving) = &part.instance.roving {
                roving.keydown(event, part.handle.focus(), false, window, cx);
            }
        })
    }

    fn bind(
        part: &PartContext<Reactions, SharedString>,
        _: SharedString,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(roving) = &part.instance.roving {
            let id: SharedString =
                format!("{}:{}:roving", part.instance.id(), part.handle.key()).into();
            window.use_keyed_state(id, cx, |window, cx| {
                roving.bind(part.handle.clone(), window, cx)
            });
        }
    }
}

fn reactions<const STEP: u8>() -> PartElement<ReactionsRoot<STEP>> {
    let colors = styles::colors();
    let root = PartElement::with_props(()).id("reactions").flex().gap_1();
    let root = if STEP == TOOLBAR {
        root.aria_label("Reactions")
    } else {
        root
    };
    root.children(
        [
            ("thumbs-up", "Thumbs up", "👍"),
            ("heart", "Heart", "❤️"),
            ("laugh", "Laugh", "😂"),
            ("celebrate", "Celebrate", "🎉"),
        ]
        .map(|(key, label, symbol)| {
            PartElement::<Reaction>::with_props(key.into())
                .id(key)
                .aria_label(label)
                .child(symbol)
                .cursor_pointer()
                .rounded_md()
                .p_2()
                .border_1()
                .border_color(colors.line)
                .text_lg()
                .with_state(move |button, picked| {
                    button.when(*picked, |button| {
                        button.bg(colors.surface_2).border_color(colors.ink)
                    })
                })
                .focus_visible(move |style| {
                    let halo = BoxShadow::new(px(0.), px(0.), colors.ink.opacity(0.22).into())
                        .spread_radius(px(2.));
                    style.shadow(vec![halo])
                })
        }),
    )
}

#[cfg(test)]
#[gpui::test]
fn reaction_arrows_move_focus_without_changing_the_pressed_item(cx: &mut gpui::TestAppContext) {
    use crate::tests::{complete_key, focused, mount, nodes, press};

    let view = mount("guides/reactions", cx);
    assert_eq!(nodes("Toolbar", view)[0]["label"], "Reactions");
    press("tab enter right", view);
    assert_eq!(focused(view)["label"], "Heart");
    assert_eq!(focused(view)["toggled"], "False");
    press("end", view);
    assert_eq!(focused(view)["label"], "Celebrate");
    complete_key("space", view);
    assert_eq!(focused(view)["toggled"], "True");
    press("home", view);
    assert_eq!(focused(view)["label"], "Thumbs up");
    assert_eq!(focused(view)["toggled"], "True");
    press("end", view);
    assert_eq!(focused(view)["toggled"], "True");
}

#[cfg(test)]
#[gpui::test]
fn reaction_state_keeps_independent_picks_and_tab_stops(cx: &mut gpui::TestAppContext) {
    use crate::tests::{focused, mount, press};

    let view = mount("guides/reactions-state", cx);
    press("tab enter", view);
    assert_eq!(focused(view)["label"], "Thumbs up");
    assert_eq!(focused(view)["toggled"], "True");
    press("tab enter", view);
    assert_eq!(focused(view)["label"], "Heart");
    assert_eq!(focused(view)["toggled"], "True");
    press("shift-tab", view);
    assert_eq!(focused(view)["label"], "Thumbs up");
    assert_eq!(focused(view)["toggled"], "True");
    press("enter tab", view);
    assert_eq!(focused(view)["label"], "Heart");
    assert_eq!(focused(view)["toggled"], "True");
}
