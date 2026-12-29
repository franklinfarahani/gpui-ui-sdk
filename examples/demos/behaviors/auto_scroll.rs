// Adapted from UI SDK's auto-scroll book example (Apache-2.0).
use super::drag_preview_examples::preview_label;
use crate::shared::{log, styles};
use gpui::{
    App, Bounds, Context, FocusHandle, Pixels, Point, Render, ScrollHandle, Subscription, Window,
    canvas, div, prelude::*, px,
};
use gpui_ui_sdk::drag_and_drop::{
    AutoScroll, AutoScrollOptions, BindDragOptions, DRAG_THRESHOLD, DragBinding, DragEnd,
    DragPreview, ScrollTarget, bind_drag_preview, create_auto_scroll,
};
use std::{cell::Cell, rc::Rc};

const CHAPTERS: usize = 24;

// Child layout bounds exclude scrolling. The current offset includes this tick's
// displacement even before the next prepaint updates the painted positions.
pub(super) fn visible_slot(
    scroll: &ScrollHandle,
    count: usize,
    pointer: Point<Pixels>,
) -> Option<usize> {
    if !scroll.bounds().contains(&pointer) {
        return None;
    }
    let local = pointer - scroll.offset();
    (0..count).find(|&i| {
        scroll
            .bounds_for_item(i)
            .is_some_and(|row| row.contains(&local))
    })
}

struct Book {
    bookmark: Option<usize>,
    over: Option<usize>,
    pointer: Point<Pixels>,
    scroll: ScrollHandle,
    auto: AutoScroll,
    focus: FocusHandle,
    button: Rc<Cell<Bounds<Pixels>>>,
    preview: Option<DragPreview>,
    drag: DragBinding,
    _activation: Subscription,
}

impl Book {
    fn update_target(&mut self, cx: &mut Context<Self>) {
        let over = visible_slot(&self.scroll, CHAPTERS, self.pointer);
        if self.over != over {
            self.over = over;
            cx.notify();
        }
    }
}

impl Render for Book {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let measure = self.button.clone();
        let button = div()
            .id("bookmark")
            .debug_selector(|| "preview-source-0".to_owned())
            .role(gpui::Role::Button)
            .aria_label("Bookmark")
            .track_focus(&self.focus)
            .tab_stop(true)
            .focus_visible(styles::search_focus)
            .relative()
            .cursor_grab()
            .rounded_md()
            .border_1()
            .border_color(colors.line)
            .px_3()
            .py_1()
            .text_sm()
            .flex()
            .items_center()
            .gap_1()
            .child(
                canvas(
                    |_, _, _| (),
                    move |area, (), window, _| {
                        let mut path = gpui::PathBuilder::stroke(px(1.4));
                        let at = |x, y| area.origin + gpui::point(px(x), px(y));
                        path.move_to(at(3., 1.));
                        path.line_to(at(11., 1.));
                        path.line_to(at(11., 13.));
                        path.line_to(at(7., 10.));
                        path.line_to(at(3., 13.));
                        path.close();
                        if let Ok(path) = path.build() {
                            window.paint_path(path, colors.ink);
                        }
                    },
                )
                .size(px(14.)),
            )
            .child("Bookmark")
            .child(
                canvas(move |bounds, _, _| measure.set(bounds), |_, (), _, _| {})
                    .absolute()
                    .inset_0(),
            )
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(|this, event, window, cx| {
                    if !window.default_prevented() && this.drag.press(event) {
                        this.focus.focus(window, cx);
                    }
                }),
            );
        let chapters = div()
            .id("chapters")
            .debug_selector(|| "chapters".to_owned())
            .role(gpui::Role::List)
            .aria_label("Chapters")
            .flex()
            .flex_col()
            .w_full()
            .h(px(176.))
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .p_1()
            .rounded_lg()
            .bg(colors.surface_1)
            .children((0..CHAPTERS).map(|index| {
                let label = format!("Chapter {}", index + 1);
                div()
                    .id(("chapter", index))
                    .debug_selector(move || format!("preview-target-{index}"))
                    .role(gpui::Role::ListItem)
                    .aria_label(label.clone())
                    .flex_none()
                    .rounded_md()
                    .text_sm()
                    .px(px(10.))
                    .py(px(6.))
                    .when(self.over == Some(index), |row| {
                        row.bg(colors.tint)
                            .debug_selector(|| "chapter-over".to_owned())
                    })
                    .when(self.bookmark == Some(index), |row| {
                        row.bg(colors.ink)
                            .text_color(colors.paper)
                            .aria_description("Bookmarked")
                    })
                    .child(label)
            }));
        let mut demo = styles::stack()
            .debug_selector(|| "drag-movement".to_owned())
            .items_start()
            .child(button)
            .child(chapters)
            .child(self.drag.listener());
        if let Some(preview) = self.preview {
            demo = demo.child(preview.layer(|bounds, window, cx| {
                preview_label("Bookmark".to_owned(), bounds, window, cx);
            }));
        }
        self.drag.keyboard(demo)
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| {
        let view: gpui::WeakEntity<Book> = cx.weak_entity();
        let auto = create_auto_scroll(AutoScrollOptions {
            edge: px(48.),
            speed: px(16.),
            on_scroll: Some(Rc::new(move |_, _, cx| {
                let _ = view.update(cx, |this, cx| this.update_target(cx));
            })),
            ..Default::default()
        });
        let (drag, activation) = DragBinding::for_view(
            BindDragOptions {
                threshold: DRAG_THRESHOLD,
                cancel_on_escape: true,
                ..Default::default()
            },
            window,
            cx,
            |_: &mut Book, _, _, _| true,
            |this, sample, window, cx| {
                this.pointer = gpui::point(sample.x, sample.y);
                let preview = this
                    .preview
                    .get_or_insert_with(|| bind_drag_preview(this.button.get(), sample.origin));
                preview.r#move(this.pointer);
                this.auto.update(
                    this.pointer,
                    Some(vec![ScrollTarget {
                        id: 0,
                        handle: this.scroll.clone(),
                        inset: Default::default(),
                    }]),
                    window,
                );
                this.update_target(cx);
                cx.notify();
            },
            |this, end, _, cx| {
                this.auto.stop();
                let over = this.over.take();
                if this.preview.take().is_some()
                    && matches!(end, DragEnd::Released(..))
                    && let Some(index) = over
                    && this.bookmark != over
                {
                    this.bookmark = over;
                    log(format!("Bookmarked Chapter {}", index + 1));
                }
                cx.notify();
            },
        );
        Book {
            bookmark: None,
            over: None,
            pointer: Point::default(),
            scroll: ScrollHandle::new(),
            auto,
            focus: cx.focus_handle().tab_stop(true),
            button: Rc::default(),
            preview: None,
            drag,
            _activation: activation,
        }
    })
}
