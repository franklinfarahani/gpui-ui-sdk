use crate::shared::{dialog::button, styles};
use gpui::{AnyElement, App, Div, FontWeight, Window, div, prelude::*, px};
use gpui_ui_sdk::{button::Button, toast::*};
use std::{cell::Cell, rc::Rc, time::Duration};

demos!(
    action,
    async_action,
    custom,
    demo,
    description,
    duration,
    link,
    overlay_host,
    position,
    progress,
    promise,
    rtl,
    shortcut,
    stacking,
    types,
    update,
);

fn queue(window: &mut Window, cx: &mut App) -> Toaster {
    window
        .use_state(cx, |_, _| create_toaster(ToasterOptions::default()))
        .read(cx)
        .clone()
}

fn push(
    label: &'static str,
    queue: &Toaster,
    show: impl Fn(&Toaster, &mut Window, &mut App) + 'static,
) -> Button {
    let queue = queue.clone();
    styles::button(
        Button::new().id(label).aria_label(label).child(label),
        false,
    )
    .on_click(move |_, window, cx| show(&queue, window, cx))
}

fn after<T: 'static>(
    duration: Duration,
    result: T,
    window: &mut Window,
    cx: &mut App,
) -> gpui::Task<T> {
    let timer = cx.background_executor().timer(duration);
    window.spawn(cx, async move |_| {
        timer.await;
        result
    })
}

#[derive(Clone, Copy, Default)]
struct Look {
    icons: bool,
    progress: bool,
    custom: bool,
    rtl: bool,
    pending_label: Option<&'static str>,
}

fn region(
    queue: Toaster,
    options: ToastRegionOptions,
    look: Look,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement {
    let settings = (
        options.side,
        options.align,
        options.expanded,
        options.max_visible,
    );
    let current = window
        .use_state(cx, |_, _| Rc::new(Cell::new(settings)))
        .read(cx)
        .clone();
    let region = window.use_state(cx, |window, cx| {
        let mut region = ToastRegion::new(
            ToastRegionOptions {
                toaster: Some(queue),
                ..options
            },
            window,
            cx,
        )
        .render_with(move |parts, window, _| render_region(parts, look, window));
        region.set_rtl(look.rtl);
        region
    });
    if current.replace(settings) != settings {
        region.update(cx, |region, cx| {
            region.update_options(
                |options| {
                    (
                        options.side,
                        options.align,
                        options.expanded,
                        options.max_visible,
                    ) = settings;
                },
                cx,
            );
        });
    }
    region
}

fn button_label(label: gpui::SharedString) -> impl IntoElement {
    div()
        .id("label")
        .role(gpui::Role::Label)
        .aria_label(label.clone())
        .child(label)
}

fn render_region(parts: &ToastRegionParts, look: Look, window: &Window) -> AnyElement {
    let colors = styles::colors();
    let state = parts.state();
    if state.toasts.is_empty() {
        return parts.region(div().size_0()).into_any_element();
    }
    let width = px(304.)
        .min(window.viewport_size().width - px(32.))
        .max(px(80.));
    let mut list = div().relative().flex().flex_col().gap_2().w(width);
    let order: Vec<_> = if state.side == ToastSide::Bottom || !state.expanded {
        state.toasts.iter().rev().collect()
    } else {
        state.toasts.iter().collect()
    };
    for item in order {
        let toast = &item.toast;
        let id = toast.id.as_ref();
        let item_state = parts.root_state(id);
        let mut row = div()
            .w_full()
            .flex()
            .gap_2()
            .items_center()
            .p_3()
            .rounded_md()
            .border_1()
            .border_color(colors.line)
            .bg(colors.paper)
            .text_color(colors.ink)
            .text_sm()
            .when(look.rtl, |card| card.flex_row_reverse().text_right())
            .when(item_state.leaving, |card| card.opacity(0.4));
        if look.icons {
            row = row.child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(match toast.r#type {
                        ToastType::Default => "•",
                        ToastType::Success => "✓",
                        ToastType::Info => "ⓘ",
                        ToastType::Warning => "⚠",
                        ToastType::Error => "×",
                        ToastType::Loading => "◌",
                    }),
            );
        }
        if look.custom
            && let Some(initials) = toast
                .data
                .as_ref()
                .and_then(|data| data.downcast_ref::<&str>())
        {
            row = row.child(
                div()
                    .size(px(28.))
                    .rounded_full()
                    .bg(colors.surface_2)
                    .flex()
                    .justify_center()
                    .items_center()
                    .child(*initials),
            );
        }
        let message =
            div()
                .flex()
                .flex_1()
                .flex_col()
                .min_w_0()
                .children(toast.title.clone().map(|text| {
                    parts.title(id, div().font_weight(FontWeight::SEMIBOLD).child(text))
                }))
                .children(
                    toast.description.clone().map(|text| {
                        parts.description(id, div().text_color(colors.muted).child(text))
                    }),
                );
        row = row.child(message);
        if toast.cancel.is_some() || look.custom {
            let cancel = toast
                .cancel
                .as_ref()
                .map_or_else(|| "Close".into(), |cancel| cancel.label.clone());
            row = row.child(parts.close(
                id,
                ToastCloseProps::default(),
                button(button_label(cancel), false),
            ));
        }
        if let Some(action) = &toast.action {
            let state = parts.action_state(id);
            let label = match look.pending_label {
                Some(pending) if state.pending => pending.into(),
                Some(_) if state.error.is_some() => "Retry".into(),
                _ => action.label.clone(),
            };
            row = row.child(parts.action(
                id,
                ToastActionProps::default(),
                button(button_label(label), true),
            ));
        }
        if look.progress {
            let progress = TOAST_PROGRESS.bind(parts, id, move |fraction, _| {
                div()
                    .absolute()
                    .bottom_0()
                    .left_0()
                    .h(px(3.))
                    .w(gpui::relative(fraction))
                    .bg(colors.ink)
            });
            row = row.child(progress);
        }
        let card = parts.root(id, row);
        let item = if state.expanded || item_state.front {
            card
        } else {
            let offset = px(5. * item_state.index as f32);
            let inset = px(4. * item_state.index as f32);
            div()
                .absolute()
                .left(inset)
                .right(inset)
                .when(state.side == ToastSide::Top, |el| el.top(offset))
                .when(state.side == ToastSide::Bottom, |el| el.bottom(offset))
                .child(card)
                .into_any_element()
        };
        list = list.child(item);
    }
    let region = parts.region(div().child(parts.list(list)));
    let viewport = window.viewport_size();
    let x = match state.align {
        ToastAlign::Start if look.rtl => viewport.width - width - px(16.),
        ToastAlign::End if look.rtl => px(16.),
        ToastAlign::Start => px(16.),
        ToastAlign::Center => (viewport.width - width) / 2.,
        ToastAlign::End => viewport.width - width - px(16.),
    };
    let placement = match state.side {
        ToastSide::Top => gpui::anchored()
            .anchor(gpui::Anchor::TopLeft)
            .position(gpui::point(x, px(16.))),
        ToastSide::Bottom => gpui::anchored()
            .anchor(gpui::Anchor::BottomLeft)
            .position(gpui::point(x, viewport.height - px(16.))),
    };
    gpui::deferred(placement.child(region)).into_any_element()
}

fn layout() -> Div {
    div().flex().flex_col().items_start().gap_2()
}

pub(crate) fn hosted(
    entry: &gpui_ui_sdk::overlays::OverlayEntry,
    window: &mut Window,
    cx: &mut App,
) -> Option<AnyElement> {
    let queue = entry.data.downcast_ref::<HostedToaster>()?.toaster()?;
    let mounted = window.use_keyed_state(
        gpui::SharedString::from(entry.id.as_str()),
        cx,
        |window, cx| {
            ToastRegion::hosted(
                ToastRegionOptions {
                    toaster: Some(queue),
                    ..Default::default()
                },
                window,
                cx,
            )
            .render_with(|parts, window, _| {
                render_region(
                    parts,
                    Look {
                        icons: true,
                        ..Default::default()
                    },
                    window,
                )
            })
        },
    );
    Some(mounted.into_any_element())
}
