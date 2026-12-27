// Adapted from UI SDK's roving-focus-reactions example (Apache-2.0).
use super::spatial_examples;
use crate::shared::styles;
use gpui::{
    App, Context, FocusHandle, FontWeight, IntoElement, KeyDownEvent, Render, Role, Subscription,
    Toggled, Window, div, prelude::*, px,
};
use gpui_ui_sdk::{
    focus::{Orientation, RovingFocus, create_roving_focus},
    kernel::{Parts, commit},
};
use std::{collections::HashMap, rc::Rc};

const ADD: &str = "Add Reaction";
const EMOJI: [(&str, &str); 6] = [
    ("Thumbs Up", "👍"),
    ("Heart", "❤️"),
    ("Laugh", "😄"),
    ("Party", "🎉"),
    ("Eyes", "👀"),
    ("Rocket", "🚀"),
];

// Four of these emoji have no glyph in the bundled GPUI fonts.
// Draw the same six choices on hosts without an emoji fallback font.
fn symbol(emoji: &'static str) -> impl IntoElement {
    let path = match emoji {
        "👍" => "M3 10h4v11H3zM7 11l4-5 1-4q4 0 2 7h5q3 0 2 4l-2 7q0 1-3 1H7",
        "❤️" => "M12 21 4 13C-2 6 6 0 12 7 18 0 26 6 20 13Z",
        "😄" => {
            "M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0M6 10q2-4 4 0m4 0q2-4 4 0M7 13h10q-5 10-10 0Z"
        }
        "🎉" => "M3 21 7 8l9 9ZM6 12l6 6M11 7q4-2 2-5M17 13q2-4 5-2M16 8l4-4M6 3h1M20 17h1",
        "👀" => {
            "M10 12a4 8 0 1 1-8 0 4 8 0 1 1 8 0M22 12a4 8 0 1 1-8 0 4 8 0 1 1 8 0M5 11v3M17 11v3"
        }
        "🚀" => {
            "M7 13Q11 3 21 3q0 10-10 14zM8 10H4L2 14l5-1M14 16v4l-4 2 1-5M6 17l-3 4M17 9a2 2 0 1 1-4 0 2 2 0 1 1 4 0"
        }
        _ => return emoji.into_any_element(),
    };
    styles::Icon(path, 17.).into_any_element()
}

struct Reaction {
    name: &'static str,
    count: usize,
    mine: bool,
}

struct ReactionBar {
    shown: Vec<Reaction>,
    adding: bool,
    root: FocusHandle,
    _blur: Subscription,
    group: RovingFocus<&'static str>,
    parts: Parts,
    bindings: HashMap<&'static str, Subscription>,
}

impl ReactionBar {
    fn unused(&self) -> impl Iterator<Item = &'static str> + '_ {
        EMOJI
            .iter()
            .map(|&(name, _)| name)
            .filter(|name| !self.shown.iter().any(|item| item.name == *name))
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.group.focus(Some(ADD.into()), window, cx);
        self.adding = false;
        cx.notify();
    }

    fn press(&mut self, key: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        if key == ADD {
            if self.adding {
                return self.close(window, cx);
            }
            self.adding = true;
            self.group
                .focus(self.unused().next().map(Into::into), window, cx);
        } else if let Some(index) = self.shown.iter().position(|item| item.name == key) {
            let item = &mut self.shown[index];
            if !item.mine {
                item.count += 1;
                item.mine = true;
            } else if item.count > 1 {
                item.count -= 1;
                item.mine = false;
            } else {
                let items = self.group.items();
                let next = items
                    .get(index + 1)
                    .or_else(|| index.checked_sub(1).and_then(|i| items.get(i)));
                self.group
                    .focus(next.map(|item| item.key.clone()), window, cx);
                self.shown.remove(index);
            }
        } else {
            self.shown.push(Reaction {
                name: key,
                count: 1,
                mine: true,
            });
            self.adding = false;
            self.group.focus(Some(key.into()), window, cx);
        }
        cx.notify();
    }

    fn toolbar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = styles::colors();
        let mut keys = self.shown.iter().map(|item| item.name).collect::<Vec<_>>();
        if self.shown.len() < EMOJI.len() {
            keys.push(ADD);
        }
        if self.adding {
            keys.extend(self.unused());
        }
        // A chosen emoji moves from the popup to the bar without losing
        // its focus handle. Publish the new order before deciding Tab stops.
        self.parts.begin_frame();
        self.bindings.retain(|key, _| keys.contains(key));
        for key in keys {
            let part = self.parts.join("reaction", &key.into(), cx.entity_id(), cx);
            self.bindings.entry(key).or_insert_with(|| {
                commit(&part, Rc::new(key));
                self.group.bind(part, window, cx)
            });
        }
        self.group.check();
        let mut bar = div()
            .id("reactions")
            .track_focus(&self.root)
            .role(Role::Toolbar)
            .aria_label("Reactions")
            .relative()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_1()
            .mt_2()
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if this.adding && event.keystroke.key == "escape" {
                    window.prevent_default();
                    cx.stop_propagation();
                    this.close(window, cx);
                }
            }));
        let mut choices = div()
            .id("choices")
            .role(Role::Group)
            .aria_label("Pick a reaction")
            .absolute()
            .left_0()
            .bottom(gpui::relative(1.))
            .mb_1()
            .flex()
            .gap(px(2.))
            .p_1()
            .rounded_lg()
            .bg(colors.surface_1)
            .shadow_md();
        for item in self.group.items() {
            let key = *item.props;
            let button = spatial_examples::button(
                &self.group,
                &item,
                cx,
                |_, _| {},
                move |this, window, cx| this.press(key, window, cx),
            )
            .h(px(28.))
            .min_w(px(28.))
            .flex()
            .items_center()
            .justify_center()
            .gap_1()
            .rounded_full()
            .border_1()
            .border_color(colors.line)
            .bg(colors.surface_1)
            .hover(move |s| s.bg(colors.surface_2))
            .focus_visible(styles::search_focus);
            if key == ADD {
                bar = bar.child(
                    button
                        .aria_label(ADD)
                        .aria_expanded(self.adding)
                        .when(self.adding, |b| b.bg(colors.tint))
                        .child(styles::Icon(
                            "M21 12a9 9 0 1 1-9-9M8 14q4 5 8 0M9 9v1M15 9v1M19 2v6M16 5h6",
                            16.,
                        )),
                );
                continue;
            }
            let glyph = symbol(EMOJI.iter().find(|(name, _)| *name == key).unwrap().1);
            if let Some(reaction) = self.shown.iter().find(|item| item.name == key) {
                let count = reaction.count;
                let noun = if count == 1 { "reaction" } else { "reactions" };
                bar = bar.child(
                    button
                        .aria_label(format!("{key}, {count} {noun}"))
                        .aria_toggled(Toggled::from(reaction.mine))
                        .px_2()
                        .bg(colors.tint)
                        .when(reaction.mine, |b| {
                            b.bg(colors.surface_2).border_color(colors.ink)
                        })
                        .child(glyph)
                        .child(count.to_string()),
                );
            } else {
                choices = choices.child(button.aria_label(key).child(glyph));
            }
        }
        bar.when(self.adding, |bar| bar.child(choices))
    }
}

impl Render for ReactionBar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        div().w_full().p_4().flex().items_start().gap_3()
            .rounded_lg().bg(colors.surface_1).border_1().border_color(colors.line)
            .child(div().flex_none().size(px(32.)).flex().items_center().justify_center()
                .rounded_full().bg(colors.tint).text_sm().child("PR"))
            .child(div().flex_1().min_w_0().flex().flex_col().gap_1()
                .child(div().flex().gap_2().items_center()
                    .child(div().font_weight(FontWeight::SEMIBOLD).child("Priya"))
                    .child(styles::hint().child("10:24")))
                .child("The new onboarding went live this morning. Thank you all for the late reviews and the last minute fixes!")
                .child(self.toolbar(window, cx)))
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| {
        let root = cx.focus_handle().tab_stop(false);
        let blur = cx.on_focus_out(&root, window, |bar: &mut ReactionBar, _, _, cx| {
            if bar.adding {
                bar.adding = false;
                cx.notify();
            }
        });
        let mut options = spatial_examples::options("reaction");
        options.orientation = Some(Rc::new(|| Orientation::Horizontal));
        options.r#loop = Some(Rc::new(|| true));
        ReactionBar {
            shown: vec![
                Reaction {
                    name: "Party",
                    count: 4,
                    mine: false,
                },
                Reaction {
                    name: "Heart",
                    count: 2,
                    mine: true,
                },
            ],
            adding: false,
            root,
            _blur: blur,
            group: create_roving_focus(options),
            parts: Parts::default(),
            bindings: HashMap::new(),
        }
    })
}
