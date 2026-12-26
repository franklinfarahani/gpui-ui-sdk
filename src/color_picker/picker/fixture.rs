//! Mounted test layout for native interactions.
use super::*;
impl gpui::Render for ColorPicker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.prepare(window, cx);
        let [first, second, primary] = self.space.axes();
        let slider = self
            .slider
            .and_then(|name| Channel::get(self.space, name))
            .map_or(primary, |spec| spec.name);
        let area = self
            .surface(Surface::Area, self.focus[0].clone(), window, cx)
            .h(px(152.))
            .w_full();
        let slider_surface = Surface::Primary(slider);
        let vertical_slider = self.track_is_vertical(slider_surface);
        let slider = self
            .surface(slider_surface, self.focus[1].clone(), window, cx)
            .w(if vertical_slider { px(22.) } else { px(300.) })
            .h(if vertical_slider { px(152.) } else { px(22.) });
        let alpha = self
            .surface(Surface::AlphaTrack, self.focus[2].clone(), window, cx)
            .w(if self.track_orientations[1] == Orientation::Vertical {
                px(22.)
            } else {
                px(300.)
            })
            .h(if self.track_orientations[1] == Orientation::Vertical {
                px(152.)
            } else {
                px(22.)
            });
        let value = self.field(Field::Css, 0, window, cx);
        let shown = self.preview_color();
        let preview = div()
            .id("color-preview")
            .debug_selector(|| "color-preview".to_string())
            .role(Role::Image)
            .aria_label(describe_color(shown))
            .size(px(28.));
        let mut buttons = div()
            .id("color-swatches")
            .role(Role::ListBox)
            .flex()
            .gap_1();
        for index in 0..self.swatches.len() {
            buttons = buttons.child(self.swatch_item(index, cx).size(px(26.)));
        }
        let vertical_alpha = self.track_is_vertical(Surface::AlphaTrack);
        let mut area_row = div()
            .flex()
            .when(self.rtl, |row| row.flex_row_reverse())
            .gap_2()
            .child(div().flex_1().min_w_0().child(area));
        let slider = if vertical_slider {
            area_row = area_row.child(slider);
            None
        } else {
            Some(slider)
        };
        let alpha = if vertical_alpha {
            area_row = area_row.child(alpha);
            None
        } else {
            Some(alpha)
        };
        div()
            .id("color-picker")
            .role(Role::Group)
            .aria_label("Color picker")
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .max_w(px(420.0))
            .p_2()
            .text_sm()
            .child(area_row)
            .children(slider)
            .children(alpha)
            .child(
                div()
                    .flex()
                    .gap_2()
                    .items_center()
                    .child(preview)
                    .child(value)
                    .child(
                        div()
                            .id("copy-color")
                            .role(Role::Button)
                            .px_2()
                            .py_1()
                            .child("Copy")
                            .when(!self.is_disabled(), |button| {
                                button
                                    .track_focus(&self.button_focus[0])
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        if !this.is_disabled() {
                                            this.copy(cx);
                                        }
                                    }))
                            }),
                    )
                    .child(
                        div()
                            .id("paste-color")
                            .role(Role::Button)
                            .px_2()
                            .py_1()
                            .child("Paste")
                            .when(!self.locked(), |button| {
                                button
                                    .track_focus(&self.button_focus[1])
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.paste(cx);
                                    }))
                            }),
                    ),
            )
            .child(
                div().flex().gap_2().flex_wrap().children(
                    [first, second, primary, Alpha]
                        .into_iter()
                        .enumerate()
                        .map(|(index, name)| {
                            div()
                                .flex()
                                .flex_col()
                                .child(self.channel(name).label)
                                .child(self.field(Field::Channel(name), index + 1, window, cx))
                        }),
                ),
            )
            .when(self.eyedropper.is_some(), |root| {
                let pending = self.sampling.is_some();
                root.child(
                    div()
                        .id("pick-screen-color")
                        .role(Role::Button)
                        .aria_label("Pick screen color")
                        .px_2()
                        .py_1()
                        .child(if pending {
                            "Picking…"
                        } else {
                            "Pick screen color"
                        })
                        .when(!self.locked() && !pending, |button| {
                            button
                                .track_focus(&self.button_focus[2])
                                .cursor_pointer()
                                .on_click(cx.listener(|this, event: &gpui::ClickEvent, _, cx| {
                                    this.pick_screen_color(
                                        Some(InputEvent::Click(event.clone())),
                                        cx,
                                    );
                                }))
                        }),
                )
            })
            .child(buttons)
    }
}
