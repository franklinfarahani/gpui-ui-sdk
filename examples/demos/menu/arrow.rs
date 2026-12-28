use crate::shared::{log, styles};
use gpui::{App, Window, canvas, div, point, prelude::*, px};
use gpui_ui_sdk::menu::{
    Menu, MenuArrow, MenuContent, MenuContentProps, MenuItem, MenuOptions, MenuParts,
};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let colors = styles::colors();
    window.use_state(cx, |window, cx| {
        Menu::from_options(
            "Share",
            MenuOptions {
                items: vec![
                    MenuItem::action("copy", "Copy link").into(),
                    MenuItem::action("email", "Send by email").into(),
                    MenuItem::action("embed", "Embed").into(),
                ],
                on_action: Some(std::rc::Rc::new(|value, _| {
                    log(format!("Chose {value}"));
                    None
                })),
                ..Default::default()
            },
            window,
            cx,
        )
        .parts(MenuParts {
            trigger: std::rc::Rc::new(move |state| {
                div()
                    .border_1()
                    .border_color(colors.line)
                    .rounded_md()
                    .px_3()
                    .py_2()
                    .child(state.label)
            }),
            item: std::rc::Rc::new(move |state| {
                div()
                    .min_w(px(138.))
                    .px_2()
                    .py_1()
                    .rounded_sm()
                    .child(state.item.label)
                    .map(|row| styles::search_option(row, state.highlighted))
            }),
            ..Default::default()
        })
        .content(
            MenuContent::new(
                MenuContentProps {
                    side_offset: Some(px(10.)),
                    ..Default::default()
                },
                move |_| {
                    div()
                        .p_1()
                        .bg(colors.paper)
                        .border_1()
                        .border_color(colors.line)
                        .rounded_md()
                        .shadow_lg()
                },
            )
            .arrow(MenuArrow::new(move |state| {
                use gpui_ui_sdk::platform::PhysicalSide;
                canvas(
                    |_, _, _| (),
                    move |bounds, (), window, _| {
                        let at = |x: f32, y: f32| bounds.origin + point(px(x), px(y));
                        let (start, peak, end) = match state.side {
                            PhysicalSide::Top => (at(0., 4.), at(6., 12.), at(12., 4.)),
                            PhysicalSide::Bottom => (at(0., 8.), at(6., 0.), at(12., 8.)),
                            PhysicalSide::Left => (at(4., 0.), at(12., 6.), at(4., 12.)),
                            PhysicalSide::Right => (at(8., 0.), at(0., 6.), at(8., 12.)),
                        };
                        let mut fill = gpui::PathBuilder::fill();
                        fill.move_to(start);
                        fill.line_to(peak);
                        fill.line_to(end);
                        fill.close();
                        if let Ok(path) = fill.build() {
                            window.paint_path(path, colors.paper);
                        }
                        let mut stroke = gpui::PathBuilder::stroke(px(1.));
                        stroke.move_to(start);
                        stroke.line_to(peak);
                        stroke.line_to(end);
                        if let Ok(path) = stroke.build() {
                            window.paint_path(path, colors.line);
                        }
                    },
                )
                .size(px(12.))
                .into_any_element()
            })),
        )
    })
}
