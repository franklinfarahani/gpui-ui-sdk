//! Native GPUI editors for verification codes and atomic inline tokens.

use gpui::{
    AccessibleAction, AnyElement, App, Bounds, ClipboardItem, Context, ElementInputHandler, Entity,
    EntityInputHandler, EventEmitter, FocusHandle, Focusable, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, Pixels, Point, Render, Role, SharedString, UTF16Selection,
    Window, canvas, div, prelude::*, px, rgb,
};
use std::ops::Range;

fn utf16_offset(text: &str, scalar: usize) -> usize {
    text.chars().take(scalar).map(char::len_utf16).sum()
}

fn scalar_offset(text: &str, utf16: usize, round_up: bool) -> usize {
    let mut offset = 0;
    for (index, ch) in text.chars().enumerate() {
        if utf16 <= offset {
            return index;
        }
        offset += ch.len_utf16();
        if utf16 < offset {
            return index + usize::from(round_up);
        }
    }
    text.chars().count()
}

fn scalar_range(text: &str, range: Range<usize>) -> Range<usize> {
    let start = scalar_offset(text, range.start, false);
    let end = if range.is_empty() {
        start
    } else {
        scalar_offset(text, range.end, true)
    };
    start..end
}

fn input_surface<T: EntityInputHandler>(entity: Entity<T>, focus: FocusHandle) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, cx| {
            window.handle_input(&focus, ElementInputHandler::new(bounds, entity), cx);
        },
    )
    .absolute()
    .size_full()
}

macro_rules! native_input {
    ($view:ty) => {
        impl EntityInputHandler for $view {
            fn text_for_range(
                &mut self,
                range: Range<usize>,
                adjusted: &mut Option<Range<usize>>,
                _: &mut Window,
                _: &mut Context<Self>,
            ) -> Option<String> {
                let text = self.offset_text();
                let range = scalar_range(&text, range);
                *adjusted = Some(utf16_offset(&text, range.start)..utf16_offset(&text, range.end));
                Some(text.chars().skip(range.start).take(range.len()).collect())
            }

            fn selected_text_range(
                &mut self,
                ignore_disabled: bool,
                _: &mut Window,
                _: &mut Context<Self>,
            ) -> Option<UTF16Selection> {
                if !ignore_disabled && self.disabled {
                    return None;
                }
                let text = self.offset_text();
                let range = self.selection();
                Some(UTF16Selection {
                    range: utf16_offset(&text, range.start)..utf16_offset(&text, range.end),
                    reversed: self.selection_reversed(),
                })
            }

            fn marked_text_range(
                &self,
                _: &mut Window,
                _: &mut Context<Self>,
            ) -> Option<Range<usize>> {
                let text = self.offset_text();
                self.marked_range()
                    .map(|range| utf16_offset(&text, range.start)..utf16_offset(&text, range.end))
            }

            fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
                self.commit_mark(cx);
            }

            fn replace_text_in_range(
                &mut self,
                range: Option<Range<usize>>,
                text: &str,
                _: &mut Window,
                cx: &mut Context<Self>,
            ) {
                let range = range.map(|range| scalar_range(&self.offset_text(), range));
                self.replace_native(range, text, None, cx);
            }

            fn replace_and_mark_text_in_range(
                &mut self,
                range: Option<Range<usize>>,
                text: &str,
                selected: Option<Range<usize>>,
                _: &mut Window,
                cx: &mut Context<Self>,
            ) {
                let range = range.map(|range| scalar_range(&self.offset_text(), range));
                self.replace_native(
                    range,
                    text,
                    Some(
                        selected
                            .map(|range| scalar_range(text, range))
                            .unwrap_or_else(|| {
                                let end = text.chars().count();
                                end..end
                            }),
                    ),
                    cx,
                );
            }

            fn paste(&mut self, item: ClipboardItem, _: &mut Window, cx: &mut Context<Self>) {
                self.paste_clipboard(item, cx);
            }

            fn bounds_for_range(
                &mut self,
                range: Range<usize>,
                bounds: Bounds<Pixels>,
                _: &mut Window,
                _: &mut Context<Self>,
            ) -> Option<Bounds<Pixels>> {
                let index = scalar_offset(&self.offset_text(), range.start, false);
                Some(self.geometry.borrow().get(index).copied().unwrap_or(bounds))
            }

            fn character_index_for_point(
                &mut self,
                point: Point<Pixels>,
                _: &mut Window,
                _: &mut Context<Self>,
            ) -> Option<usize> {
                let bounds = self.geometry.borrow();
                let index = bounds.iter().position(|rect| rect.contains(&point))?;
                Some(utf16_offset(&self.offset_text(), index))
            }

            fn set_selected_text_range(
                &mut self,
                range: Range<usize>,
                _: &mut Window,
                cx: &mut Context<Self>,
            ) {
                self.select(scalar_range(&self.offset_text(), range), cx);
            }

            fn text_length_utf16(
                &mut self,
                _: &mut Window,
                _: &mut Context<Self>,
            ) -> Option<usize> {
                Some(self.offset_text().encode_utf16().count())
            }

            fn accepts_text_input(&self, _: &mut Window, _: &mut Context<Self>) -> bool {
                !self.disabled && !self.read_only
            }
        }
    };
}

mod codec;
pub use codec::TokenCodec;
mod otp;
mod token;
pub use otp::*;
pub use token::*;
