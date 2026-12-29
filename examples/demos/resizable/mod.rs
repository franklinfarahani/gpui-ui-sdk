use crate::shared::styles;
use gpui::{Div, Styled, div, prelude::*, px};
use gpui_ui_sdk::resizable::{
    Resizable, ResizableHandle, ResizableHandleProps, ResizableOptions, ResizableOrientation,
    ResizablePanel, ResizablePanelProps,
};

demos!(
    basic,
    collapsible,
    complete,
    controlled,
    controller,
    default_layout,
    disabled,
    handle,
    keyboard,
    persistence,
    render,
    rtl,
    sizes,
    storage,
    vertical
);

const EDITOR_FILES: &[&str] = &["Files", "page.tsx", "layout.tsx", "globals.css"];
const EDITOR_PAGE: &[&str] = &["page.tsx", "Saved just now"];

fn panel_props(id: &'static str, default: Option<f32>, min: f32) -> ResizablePanelProps {
    ResizablePanelProps {
        id: id.into(),
        default_size: default.map(Into::into),
        min_size: Some(min.into()),
        ..Default::default()
    }
}

fn panel_content(lines: &'static [&'static str]) -> Div {
    let colors = styles::colors();
    div()
        .flex()
        .flex_col()
        .gap_1()
        .p_3()
        .children(lines.iter().enumerate().map(move |(index, line)| {
            div()
                .truncate()
                .when(index > 0, |line| line.text_color(colors.muted))
                .child(*line)
        }))
}

fn panel(props: ResizablePanelProps, lines: &'static [&'static str]) -> ResizablePanel {
    ResizablePanel::with_props(props)
        .overflow_hidden()
        .child(panel_content(lines))
}

fn handle(label: &'static str, vertical: bool, grip: bool, disabled: bool) -> ResizableHandle {
    let colors = styles::colors();
    ResizableHandle::with_props(ResizableHandleProps { disabled })
        .aria_label(label)
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .bg(colors.line)
        .with_state(move |handle, state| {
            handle
                .when(state.hovering || state.dragging, |handle| {
                    handle.bg(colors.ink)
                })
                .when(!state.disabled, |handle| {
                    handle.focus_visible(move |style| style.bg(colors.ink))
                })
        })
        .when(vertical, |handle| handle.h_2().w_full())
        .when(!vertical, |handle| handle.w_2().h_full())
        .when(grip, |handle| {
            handle.child(
                div()
                    .w(px(8.))
                    .h(px(20.))
                    .rounded_full()
                    .border_1()
                    .border_color(colors.line)
                    .bg(colors.surface_2),
            )
        })
}

fn group(options: ResizableOptions) -> Resizable {
    let vertical = options.orientation == ResizableOrientation::Vertical;
    Resizable::with_options(options)
        .flex()
        .size_full()
        .overflow_hidden()
        .when(vertical, |group| group.flex_col())
}

fn frame(group: Resizable) -> Div {
    let colors = styles::colors();
    div()
        .w_full()
        .max_w(px(448.))
        .h(px(208.))
        .rounded_md()
        .border_1()
        .border_color(colors.line)
        .overflow_hidden()
        .child(group)
}

fn split(
    options: ResizableOptions,
    first: ResizablePanel,
    second: ResizablePanel,
    label: &'static str,
    grip: bool,
) -> Div {
    let vertical = options.orientation == ResizableOrientation::Vertical;
    frame(
        group(options)
            .child(first)
            .child(handle(label, vertical, grip, false))
            .child(second.bg(styles::colors().surface_2)),
    )
}

fn format_layout(layout: &[f32]) -> String {
    layout
        .iter()
        .map(|size| format!("{:.0}", size.round()))
        .collect::<Vec<_>>()
        .join(" / ")
}

#[cfg(target_arch = "wasm32")]
fn browser_storage(
    storage: impl Fn(web_sys::Window) -> Option<web_sys::Storage> + Copy + 'static,
) -> gpui_ui_sdk::resizable::ResizableStorage {
    gpui_ui_sdk::resizable::ResizableStorage::new(
        move |key, _| {
            storage(web_sys::window()?)?
                .get_item(key)
                .ok()
                .flatten()
                .map(Into::into)
        },
        move |key, value, _| {
            web_sys::window()
                .and_then(storage)
                .is_some_and(|storage| storage.set_item(key, &value).is_ok())
        },
    )
}
