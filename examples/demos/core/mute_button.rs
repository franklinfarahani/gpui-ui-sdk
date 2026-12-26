// Adapted from UI SDK's Build a Component guide (Apache-2.0).
use gpui::{App, BoxShadow, Toggled, Window, accesskit::Role, div, prelude::*, px};
use gpui_ui_sdk::{
    kernel::{
        Attrs, Focusable, PartContext, Primitive, PrimitiveContext, SlotDefinition, SlotFactory,
    },
    parts::{PartElement, PartSpec},
};

struct MuteButton(PrimitiveContext<Self>);

impl MuteButton {
    fn toggle(&self, cx: &mut App) {
        self.0
            .store()
            .update(vec!["muted"], false, |muted| *muted = !*muted);
        self.0.notify(cx);
    }
}

impl Primitive for MuteButton {
    const NAME: &'static str = "mute-button";
    type Options = ();
    type State = bool;
    type Key = &'static str;

    fn state(_: &()) -> bool {
        false
    }

    fn setup(context: &PrimitiveContext<Self>) -> Self {
        Self(context.clone())
    }

    fn slots() -> SlotFactory<Self> {
        SlotFactory::default().slot(MuteRoot::slot())
    }
}

struct MuteRoot;

impl PartSpec for MuteRoot {
    type Primitive = MuteButton;
    type Props = ();
    type State = bool;

    fn standalone() -> Option<()> {
        Some(())
    }

    fn slot() -> SlotDefinition<MuteButton, (), bool> {
        SlotDefinition::new("root", |muted, _: &PartContext<MuteButton, ()>| *muted)
            .role(Role::Button)
            .focusable(|_, _| Focusable::Tab)
            .attrs(|muted, _| Attrs {
                toggled: Some(Toggled::from(*muted)),
                ..Attrs::default()
            })
            .on_key_down(|part, event, window, cx| {
                let key = &event.keystroke;
                if key.key == "enter" && !key.modifiers.modified() {
                    window.prevent_default();
                    // Stop the browser from sending a second Enter via beforeinput.
                    cx.stop_propagation();
                    if !event.is_held {
                        part.instance.toggle(cx);
                    }
                }
            })
            .press(|part, press, _, cx| {
                // Enter already fired on key down. GPUI activates Space on release.
                if !matches!(press.event, Some(gpui::ClickEvent::Keyboard(key)) if key.button == gpui::KeyboardButton::Enter) {
                    part.instance.toggle(cx);
                }
            })
    }
}

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    let colors = crate::shared::styles::colors();
    let button = PartElement::<MuteRoot>::with_props(())
        .aria_label("Mute")
        .render(move |props, muted, _, _| {
            let (paper, ink) = if *muted {
                (colors.ink, colors.paper)
            } else {
                (colors.surface_1, colors.ink)
            };
            props
                .apply(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .min_w(px(96.))
                        .h(px(34.))
                        .px(px(14.))
                        .rounded(px(8.))
                        .border_1()
                        .border_color(colors.ink)
                        .bg(paper)
                        .text_color(ink)
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .when(!*muted, |button| {
                            button.hover(move |style| style.bg(colors.tint))
                        })
                        .child("Mute"),
                )
                .focus_visible(move |style| {
                    let halo = BoxShadow::new(px(0.), px(0.), colors.ink.opacity(0.22).into())
                        .spread_radius(px(2.));
                    style.shadow(vec![halo])
                })
        });
    div().flex().justify_center().child(button)
}
