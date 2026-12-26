use crate::shared::{log, styles};
use gpui::{App, Context, Entity, FocusHandle, Render, Subscription, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    field::{Field, FieldLabel},
    input::{Input, Textarea},
    platform::{ViewportState, bind_avoid_keyboard, bind_viewport},
    preferences::{PointerHover, PointerKind, PointerKindOptions, create_pointer_kind},
};
use std::{cell::Cell, rc::Rc};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Example {
    Bind,
    Avoid,
    Pointer,
}

struct Mobile {
    kind: Example,
    viewport: Rc<Cell<Option<ViewportState>>>,
    _bounds: Subscription,
    pointer: Entity<PointerKind>,
    focus: FocusHandle,
    open: bool,
    #[cfg(target_family = "wasm")]
    visual: gpui_ui_sdk::platform::VisualViewport,
    #[cfg(target_family = "wasm")]
    _host: Option<host::Listener>,
}

impl Render for Mobile {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let shell = styles::stack()
            .id("mobile-example")
            .debug_selector(|| "mobile-example".to_owned());
        if self.kind == Example::Pointer {
            let hover = self.pointer.read(cx).get().hover;
            let surface = div()
                .id("pointer-details")
                .role(gpui::Role::Button)
                .track_focus(&self.focus)
                .tab_stop(true)
                .aria_expanded(self.open)
                .aria_label(if hover == PointerHover::Hover {
                    "Hover for details"
                } else {
                    "Tap for details"
                })
                .rounded_md()
                .border_1()
                .border_color(colors.line)
                .p_2()
                .child(if hover == PointerHover::Hover {
                    "Hover for details"
                } else {
                    "Tap for details"
                })
                .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                    if this.pointer.read(cx).get().hover == PointerHover::Hover {
                        this.open = *hovered;
                        cx.notify();
                    }
                }))
                .on_click(cx.listener(|this, event: &gpui::ClickEvent, _, cx| {
                    if !matches!(event, gpui::ClickEvent::Mouse(_))
                        || this.pointer.read(cx).get().hover != PointerHover::Hover
                    {
                        this.open = !this.open;
                        cx.notify();
                    }
                }));
            return shell
                .child(PointerKind::bind(surface, self.pointer.clone()))
                .when(self.open, |view| {
                    view.child(
                        div()
                            .id("mobile-details")
                            .role(gpui::Role::Status)
                            .aria_label("Package details")
                            .child("Package details · Track your delivery"),
                    )
                });
        }
        let viewport = self.viewport.get();
        if self.kind == Example::Bind {
            let value = viewport.map_or_else(
                || "Waiting for viewport".to_owned(),
                |state| {
                    format!(
                        "Keyboard {:.0}px · Offset {:.0}px · Scale {:.2}",
                        f32::from(state.keyboard),
                        f32::from(state.offset_top),
                        state.scale
                    )
                },
            );
            shell
                .child(
                    Field::new()
                        .child(FieldLabel::new().child("Try the keyboard"))
                        .child(Input::new().placeholder("Tap to type")),
                )
                .child(
                    div()
                        .id("mobile-measurement")
                        .role(gpui::Role::Status)
                        .aria_label(value.clone())
                        .child(value),
                )
        } else {
            let bar = div()
                .rounded_full()
                .border_1()
                .border_color(colors.line)
                .bg(colors.paper)
                .px_2()
                .py_1()
                .child("Keep typing · Your list is saved here");
            shell.child(
                div()
                    .id("mobile-list")
                    .max_h(px(240.))
                    .overflow_y_scroll()
                    .child(
                        Field::new()
                            .child(FieldLabel::new().child("Groceries"))
                            .child(
                                Textarea::new()
                                    .default_value("Apples\nBread\nMilk\nEggs")
                                    .min_h(px(170.)),
                            ),
                    )
                    .child(div().h(px(88.)))
                    .child(if let Some(viewport) = viewport {
                        bind_avoid_keyboard(bar, viewport).into_any_element()
                    } else {
                        bar.into_any_element()
                    }),
            )
        }
    }
}

pub(crate) fn open(kind: Example, window: &mut Window, cx: &mut App) -> Entity<impl Render> {
    window.use_state(cx, |window, cx| {
        let viewport = Rc::new(Cell::new(None));
        let bounds = viewport.clone();
        let watch = bind_viewport(window, cx, move |state, window, _| {
            if bounds
                .get()
                .is_none_or(|seen: ViewportState| !seen.keyboard_open())
            {
                bounds.set(Some(state));
            }
            if kind == Example::Bind {
                log(format!(
                    "Viewport {:.0} × {:.0}",
                    f32::from(state.width),
                    f32::from(state.height)
                ));
            }
            window.refresh();
        });
        let pointer = create_pointer_kind(PointerKindOptions::default(), cx);
        cx.observe(&pointer, |_, _, cx| cx.notify()).detach();
        #[cfg(target_family = "wasm")]
        let host = (kind != Example::Pointer).then(|| host::Listener::new(window, cx));
        Mobile {
            kind,
            viewport,
            _bounds: watch,
            pointer,
            focus: cx.focus_handle().tab_stop(true),
            open: false,
            #[cfg(target_family = "wasm")]
            visual: Default::default(),
            #[cfg(target_family = "wasm")]
            _host: host,
        }
    })
}

#[cfg(target_family = "wasm")]
mod host {
    use super::*;
    use gpui::{Bounds, Edges, point, size};
    use gpui_ui_sdk::platform::{ViewportEvent, VisualViewportSample};
    use serde_json::Value;
    use wasm_bindgen::{JsValue, closure::Closure, prelude::wasm_bindgen};

    #[wasm_bindgen(inline_js = r#"
export function startMobileViewport(callback) {
  let host = window;
  let frame = null;
  try {
    const candidate = window.frameElement;
    if (candidate && window.parent.visualViewport) {
      frame = candidate;
      host = window.parent;
    }
  } catch {}
  const visual = host.visualViewport;
  const probe = host.document.createElement('div');
  probe.style.cssText = 'position:fixed;opacity:0;pointer-events:none;padding:env(safe-area-inset-top) env(safe-area-inset-right) env(safe-area-inset-bottom) env(safe-area-inset-left)';
  host.document.body.append(probe);
  const read = (event) => {
    const frameBounds = frame?.getBoundingClientRect();
    const x = visual?.offsetLeft ?? 0;
    const y = visual?.offsetTop ?? 0;
    const scale = visual?.scale ?? 1;
    const frameX = frameBounds?.left ?? 0;
    const frameY = frameBounds?.top ?? 0;
    const layoutWidth = window.innerWidth;
    const layoutHeight = window.innerHeight;
    const width = Math.max(0, Math.min(layoutWidth, (visual?.width ?? host.innerWidth) + x - frameX));
    const height = Math.max(0, Math.min(layoutHeight, (visual?.height ?? host.innerHeight) + y - frameY));
    const styles = host.getComputedStyle(probe);
    const edge = (value) => parseFloat(value) || 0;
    const active = window.document.activeElement;
    const editing = !!active?.matches('input, textarea, [contenteditable="true"]');
    callback(JSON.stringify({
      width, height, x: Math.max(0, x - frameX), y: Math.max(0, y - frameY),
      layoutHeight, scale, outerHeight: host.outerHeight || host.innerHeight,
      touch: host.navigator.maxTouchPoints > 0,
      fine: host.matchMedia('(pointer: fine)').matches,
      editing, focus: event?.type === 'focusin' || event?.type === 'focusout',
      top: edge(styles.paddingTop), right: edge(styles.paddingRight),
      bottom: edge(styles.paddingBottom), left: edge(styles.paddingLeft)
    }));
  };
  const listeners = [[host, 'resize'], [host, 'scroll'], [window.document, 'focusin'], [window.document, 'focusout']];
  if (visual) listeners.push([visual, 'resize'], [visual, 'scroll']);
  for (const [target, event] of listeners) target.addEventListener(event, read);
  read();
  return () => {
    for (const [target, event] of listeners) target.removeEventListener(event, read);
    probe.remove();
  };
}

export function stopMobileViewport(stop) {
  stop();
}
"#)]
    extern "C" {
        #[wasm_bindgen(js_name = startMobileViewport)]
        fn start(callback: &JsValue) -> JsValue;

        #[wasm_bindgen(js_name = stopMobileViewport)]
        fn stop(callback: &JsValue);
    }

    pub(super) struct Listener {
        stop: JsValue,
        _callback: Closure<dyn Fn(String)>,
    }

    impl Listener {
        pub(super) fn new(window: &Window, cx: &mut Context<Mobile>) -> Self {
            let app = window.to_async(cx);
            let owner = cx.weak_entity();
            let callback = Closure::wrap(Box::new(move |input: String| {
                let Ok(json) = serde_json::from_str::<Value>(&input) else {
                    return;
                };
                let coord = |key: &str| px(json[key].as_f64().unwrap_or_default() as f32);
                let flag = |key: &str| json[key].as_bool().unwrap_or_default();
                let sample = VisualViewportSample {
                    visible: Bounds::new(
                        point(coord("x"), coord("y")),
                        size(coord("width"), coord("height")),
                    ),
                    layout_height: coord("layoutHeight"),
                    scale: json["scale"].as_f64().unwrap_or(1.) as f32,
                    outer_height: coord("outerHeight"),
                    touch: flag("touch"),
                    fine_pointer: flag("fine"),
                    editing: flag("editing"),
                    safe_area: Edges {
                        top: coord("top"),
                        right: coord("right"),
                        bottom: coord("bottom"),
                        left: coord("left"),
                    },
                };
                let event = if flag("focus") {
                    ViewportEvent::Focus
                } else {
                    ViewportEvent::Geometry
                };
                let owner = owner.clone();
                app.spawn(async move |cx| {
                    let _ = cx.update(|_, cx| {
                        let _ = owner.update(cx, |this, cx| {
                            if let Some(state) = this.visual.update(sample, event) {
                                this.viewport.set(Some(state));
                                if this.kind == Example::Bind {
                                    log(format!(
                                        "Keyboard {:.0}px, offset {:.0}px, scale {:.2}",
                                        f32::from(state.keyboard),
                                        f32::from(state.offset_top),
                                        state.scale
                                    ));
                                }
                                cx.notify();
                            }
                        });
                    });
                })
                .detach();
            }) as Box<dyn Fn(String)>);
            let stop = start(callback.as_ref());
            Self {
                stop,
                _callback: callback,
            }
        }
    }

    impl Drop for Listener {
        fn drop(&mut self) {
            stop(&self.stop);
        }
    }
}
