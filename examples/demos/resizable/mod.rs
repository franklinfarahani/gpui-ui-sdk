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

#[derive(Clone, Copy)]
enum SplitStyle {
    Plain,
    Grip,
    Reversed,
    PanelSize,
}

fn styled_split(options: ResizableOptions, first: ResizablePanelProps, style: SplitStyle) -> Div {
    named_split(options, first, ["Details", "Preview"], style)
}

fn named_split(
    options: ResizableOptions,
    first: ResizablePanelProps,
    labels: [&'static str; 2],
    style: SplitStyle,
) -> Div {
    let colors = styles::colors();
    let vertical = options.orientation == ResizableOrientation::Vertical;
    let handle = ResizableHandle::with_props(ResizableHandleProps { disabled: false })
        .bg(colors.line)
        .hover(move |s| s.bg(colors.ink))
        .focus_visible(move |s| s.bg(colors.ink));
    let handle = handle.when(matches!(style, SplitStyle::Grip), |handle| {
        handle.child(div().child("⋮"))
    });
    let handle = if vertical {
        handle.h_2().w_full()
    } else {
        handle.w_2().h_full()
    };
    let group = Resizable::with_options(options)
        .flex()
        .w_full()
        .h(px(136.))
        .overflow_hidden();
    let group = if vertical {
        group.flex_col()
    } else if matches!(style, SplitStyle::Reversed) {
        group.flex_row_reverse()
    } else {
        group
    };
    div()
        .w_full()
        .max_w(px(420.))
        .border_1()
        .border_color(colors.line)
        .child(
            group
                .child(
                    ResizablePanel::with_props(first)
                        .overflow_hidden()
                        .with_state(move |panel, state| {
                            let text = if matches!(style, SplitStyle::PanelSize) {
                                if state.collapsed {
                                    "Collapsed".into()
                                } else {
                                    format!("{} · {:.0}%", labels[0], state.size)
                                }
                            } else {
                                labels[0].into()
                            };
                            panel.child(div().p_3().child(text))
                        }),
                )
                .child(handle)
                .child(
                    ResizablePanel::new("preview")
                        .bg(colors.surface_2)
                        .with_state(move |panel, state| {
                            let text = if matches!(style, SplitStyle::PanelSize) {
                                format!("{} · {:.0}%", labels[1], state.size)
                            } else {
                                labels[1].into()
                            };
                            panel.child(div().p_3().child(text))
                        }),
                ),
        )
}

fn details() -> ResizablePanelProps {
    ResizablePanelProps {
        id: "details".into(),
        ..Default::default()
    }
}
