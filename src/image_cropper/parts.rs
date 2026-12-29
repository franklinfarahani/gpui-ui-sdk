use super::*;
use gpui::{Div, prelude::FluentBuilder, relative};

/// Render state shared by the root and most cropper parts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ImageCropperState {
    /// Current crop in transformed image coordinates.
    pub crop: Option<ImageCrop>,
    /// Magnification relative to the largest crop of this ratio.
    pub zoom: f64,
    /// The source is being decoded.
    pub loading: bool,
    /// The source could not be decoded.
    pub error: bool,
    /// A crop gesture is underway.
    pub dragging: bool,
    /// How the image and selection move.
    pub mode: ImageCropperMode,
    /// Shape of the selection.
    pub shape: ImageCropperShape,
    /// Interaction is disabled.
    pub disabled: bool,
}

/// State of the measured image viewport.
pub type ImageCropperViewportState = ImageCropperState;
/// State of the displayed source image.
pub type ImageCropperImageState = ImageCropperState;
/// State of the crop selection.
pub type ImageCropperSelectionState = ImageCropperState;
/// State of the rule-of-thirds grid.
pub type ImageCropperGridState = ImageCropperState;
/// State of the rotation control.
pub type ImageCropperRotateState = ImageCropperState;
/// State of the mirror control.
pub type ImageCropperFlipState = ImageCropperState;
/// State of the native zoom control binding.
pub type ImageCropperZoomState = ImageCropperState;

/// Properties for a mirror control.
#[derive(Clone, Copy, Debug, Default)]
pub struct ImageCropperFlipProps {
    /// Axis the control mirrors.
    pub direction: ImageCropperFlipDirection,
}

/// Properties for a resize handle.
#[derive(Clone, Copy, Debug)]
pub struct ImageCropperHandleProps {
    /// Edge or corner resized by the handle.
    pub position: ImageCropperHandlePosition,
}

/// Cropper state with the handle's position.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ImageCropperHandleState {
    /// Edge or corner resized by the handle.
    pub position: ImageCropperHandlePosition,
    /// Current crop in transformed image coordinates.
    pub crop: Option<ImageCrop>,
    /// Magnification relative to the largest crop of this ratio.
    pub zoom: f64,
    /// The source is being decoded.
    pub loading: bool,
    /// The source could not be decoded.
    pub error: bool,
    /// A crop gesture is underway.
    pub dragging: bool,
    /// How the image and selection move.
    pub mode: ImageCropperMode,
    /// Shape of the selection.
    pub shape: ImageCropperShape,
    /// Interaction is disabled.
    pub disabled: bool,
}

/// Native description of the cropper's options and slots.
#[derive(Clone, Debug, Default)]
pub struct ImageCropperPrimitive {
    /// Options for the cropper root.
    pub options: ImageCropperOptions,
}

impl ImageCropperPrimitive {
    /// Slot names accepted by the native adapter.
    #[must_use]
    pub fn slots(&self) -> &[&'static str] {
        &[
            "root",
            "viewport",
            "image",
            "selection",
            "grid",
            "handle",
            "zoom",
            "rotate",
            "flip",
        ]
    }
}

/// Native render bindings for the current cropper.
#[derive(Clone, Debug)]
pub struct ImageCropperParts {
    owner: gpui::WeakEntity<ImageCropper>,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    handle_bounds: Rc<Cell<[Option<Bounds<Pixels>>; 8]>>,
    state: ImageCropperState,
    current: Option<(ImageCrop, (u32, u32))>,
    options: ImageCropperOptions,
    display: Option<Arc<RenderImage>>,
    label: SharedString,
    focus: FocusHandle,
    handles: [FocusHandle; 8],
}

impl ImageCropperParts {
    pub(super) fn new(owner: &ImageCropper, cx: &Context<ImageCropper>) -> Self {
        Self {
            owner: cx.entity().downgrade(),
            bounds: Rc::new(Cell::new(Bounds::default())),
            handle_bounds: Default::default(),
            state: owner.state(),
            current: owner.current(),
            options: owner.options.clone(),
            display: owner.display.clone(),
            label: owner.label.clone(),
            focus: owner.focus.clone(),
            handles: owner.handles.clone(),
        }
    }

    /// Current state supplied to the app's part renderer.
    #[must_use]
    pub fn state(&self) -> ImageCropperState {
        self.state
    }

    fn enabled(&self) -> bool {
        self.current.is_some() && !self.state.disabled
    }
}

/// The measured and clipped viewport. Put the image and selection inside it.
#[derive(Debug)]
pub struct ImageCropperViewport;

impl ImageCropperViewport {
    /// Applies behavior to the supplied viewport element.
    #[must_use]
    pub fn bind(parts: &ImageCropperParts, element: Div) -> impl IntoElement {
        let bounds = parts.bounds.clone();
        let owner = parts.owner.clone();
        let release_owner = owner.clone();
        let handles = parts.handle_bounds.clone();
        let pinch = owner.clone();
        let move_owner = owner.clone();
        let measure = canvas(
            move |viewport, window, _| {
                bounds.set(viewport);
                window.insert_hitbox(viewport, gpui::HitboxBehavior::Normal)
            },
            move |viewport, hitbox, window, _| {
                let pinch_hitbox = hitbox.clone();
                window.on_mouse_event(move |event: &PinchEvent, phase, window, cx| {
                    if phase.capture() && event.phase != TouchPhase::Started {
                        let _ = pinch.update(cx, |owner, cx| {
                            if owner.pinch_change.is_some() {
                                owner.pinch(event, viewport, cx);
                            }
                        });
                    } else if phase.bubble() && pinch_hitbox.is_hovered_at(event.position, window) {
                        let _ = pinch.update(cx, |owner, cx| owner.pinch(event, viewport, cx));
                    }
                });
                window.on_mouse_event(move |event: &TouchDragEvent, phase, window, cx| {
                    let start = event.phase == TouchPhase::Started;
                    if (start
                        && phase.bubble()
                        && hitbox.is_hovered_at(event.start_position, window))
                        || (!start && phase.capture())
                    {
                        let _ = owner.update(cx, |owner, cx| {
                            owner.touch_drag(event, viewport, &handles.get(), window, cx)
                        });
                    }
                });
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if phase.capture() {
                        let _ = move_owner.update(cx, |owner, cx| owner.move_drag(event, cx));
                    }
                });
                window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                    if phase.capture() && event.button == MouseButton::Left {
                        let _ = release_owner.update(cx, |owner, cx| {
                            if owner.drag.as_ref().is_none_or(|d| d.touch) {
                                return;
                            }
                            owner.with_event(Some(InputEvent::MouseUp(event.clone())), |owner| {
                                owner.end_drag(cx)
                            });
                        });
                    }
                });
            },
        )
        .absolute()
        .size_full();
        let start = parts.clone();
        let wheel = parts.clone();
        let mut viewport = element
            .id("image-cropper-viewport")
            .relative()
            .overflow_hidden()
            .debug_selector(|| "image-cropper-viewport".to_owned())
            .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                let _ = start.owner.update(cx, |owner, cx| {
                    if owner.options.mode == ImageCropperMode::Frame {
                        owner.begin_drag(event.position, start.bounds.get(), None, window, cx);
                    }
                });
            })
            .on_scroll(move |event: &ScrollEvent, _, cx| {
                let _ = wheel
                    .owner
                    .update(cx, |owner, cx| owner.wheel(event, wheel.bounds.get(), cx));
            });
        viewport = viewport.child(measure);
        viewport
    }
}

/// Paints source pixels at the current crop viewport's transformed image bounds.
#[derive(Debug)]
pub struct ImageCropperImage;

impl ImageCropperImage {
    /// Builds the source image part with no background or border.
    #[must_use]
    pub fn render(parts: &ImageCropperParts) -> impl IntoElement {
        let current = parts.current.zip(parts.display.clone());
        let options = parts.options.clone();
        canvas(
            |_, _, _| (),
            move |viewport, (), window, _| {
                if let Some(((crop, natural), display)) = current {
                    let Layout { image, scale, .. } =
                        geometry::layout(crop, natural, &options, viewport);
                    if scale > 0.0 {
                        let _ = window.paint_image(
                            viewport,
                            image,
                            Corners::default(),
                            display,
                            0,
                            false,
                        );
                    }
                }
            },
        )
        .absolute()
        .size_full()
    }
}

/// The positioned crop selection and its keyboard target.
#[derive(Debug)]
pub struct ImageCropperSelection;

impl ImageCropperSelection {
    /// Positions and binds a selection with app-supplied children and styles.
    #[must_use]
    pub fn bind(parts: &ImageCropperParts, element: Div) -> impl IntoElement {
        let current = parts.current;
        let options = parts.options.clone();
        let key = parts.clone();
        let start = parts.clone();
        let selection = element
            .id("image-cropper-selection")
            .track_focus(&parts.focus.clone().tab_stop(parts.enabled()))
            .role(Role::Slider)
            .aria_label(parts.label.clone())
            .when_some(current, |element, (crop, natural)| {
                element
                    .aria_min_numeric_value(0.)
                    .aria_numeric_value(crop.x)
                    .aria_max_numeric_value(geometry::shown(crop.rotation, natural).0 - crop.width)
            })
            .aria_description("Arrow keys move the crop. Plus and minus zoom. R rotates.")
            .aria_value(parts.state.crop.map_or_else(String::new, |crop| {
                format!(
                    "{} by {} pixels, at {}, {}",
                    crop.width, crop.height, crop.x, crop.y
                )
            }))
            .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                let _ = start.owner.update(cx, |owner, cx| {
                    if owner.options.mode == ImageCropperMode::r#box {
                        owner.begin_drag(event.position, start.bounds.get(), None, window, cx);
                    }
                });
            })
            .on_key_down(move |event, window, cx| {
                if key.focus.is_focused(window) {
                    let _ = key.owner.update(cx, |owner, cx| {
                        owner.with_event(Some(InputEvent::Key(event.clone())), |owner| {
                            owner.key(event, None, key.bounds.get(), cx)
                        });
                    });
                }
            });
        container_query(move |size, _, _| {
            let viewport = Bounds::new(point(px(0.), px(0.)), size);
            let mut element = div().relative().size_full();
            if let Some((crop, natural)) = current {
                let selected = geometry::layout(crop, natural, &options, viewport).selection;
                element = element.child(
                    selection
                        .absolute()
                        .left(selected.left())
                        .top(selected.top())
                        .w(selected.size.width)
                        .h(selected.size.height),
                );
            }
            element
        })
        .absolute()
        .top(px(0.))
        .left(px(0.))
    }
}

/// App-supplied visual guide inside the crop selection.
#[derive(Debug)]
pub struct ImageCropperGrid;

impl ImageCropperGrid {
    /// Positions a guide inside the selection for the active image.
    #[must_use]
    pub fn bind(_parts: &ImageCropperParts, element: Div) -> impl IntoElement {
        element.absolute().size_full()
    }
}

/// Keyboard and pointer interaction for one resize handle.
#[derive(Debug)]
pub struct ImageCropperHandle;

impl ImageCropperHandle {
    /// Positions and binds the supplied handle within the selection.
    #[must_use]
    pub fn bind(
        parts: &ImageCropperParts,
        props: ImageCropperHandleProps,
        element: Div,
    ) -> Option<impl IntoElement> {
        if parts.state.mode != ImageCropperMode::r#box {
            return None;
        }
        let position = props.position;
        let index = ImageCropperHandlePosition::ALL
            .iter()
            .position(|p| *p == position)?;
        let label = [
            "Top edge",
            "Right edge",
            "Bottom edge",
            "Left edge",
            "Top right corner",
            "Top left corner",
            "Bottom right corner",
            "Bottom left corner",
        ][index];
        let (x, y) = position.axes();
        let handle_bounds = parts.handle_bounds.clone();
        let (crop, natural) = parts.current?;
        let shown = geometry::shown(crop.rotation, natural);
        let least = geometry::least(shown, &parts.options, parts.options.aspect());
        let keys = parts.clone();
        let start = parts.clone();
        Some(
            element
                .id(("crop-handle", index))
                .absolute()
                .left(relative((1.0 + x as f32) / 2.0))
                .top(relative((1.0 + y as f32) / 2.0))
                .track_focus(&parts.handles[index].clone().tab_stop(parts.enabled()))
                .role(Role::Slider)
                .child(
                    canvas(
                        move |bounds, _, _| {
                            let mut handles = handle_bounds.get();
                            handles[index] = Some(bounds);
                            handle_bounds.set(handles);
                        },
                        |_, (), _, _| {},
                    )
                    .absolute()
                    .size_full(),
                )
                .aria_label(label)
                .aria_numeric_value(if x == 0. { crop.height } else { crop.width })
                .aria_value(format!("{} by {} pixels", crop.width, crop.height))
                .aria_min_numeric_value(if x == 0. { least.1 } else { least.0 }.ceil())
                .aria_max_numeric_value(if x == 0. { shown.1 } else { shown.0 })
                .when(x == 0., |element| {
                    element.aria_orientation(gpui::accesskit::Orientation::Vertical)
                })
                .when(y == 0., |element| {
                    element.aria_orientation(gpui::accesskit::Orientation::Horizontal)
                })
                .aria_description("Use the arrow keys to resize. Hold Shift for a larger step.")
                .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                    let _ = start.owner.update(cx, |owner, cx| {
                        owner.begin_drag(
                            event.position,
                            start.bounds.get(),
                            Some(position),
                            window,
                            cx,
                        );
                    });
                })
                .on_key_down(move |event, _, cx| {
                    let _ = keys.owner.update(cx, |owner, cx| {
                        owner.with_event(Some(InputEvent::Key(event.clone())), |owner| {
                            owner.key(event, Some(position), keys.bounds.get(), cx);
                        });
                    });
                }),
        )
    }
}

/// Crop zoom binding for a native range control.
#[derive(Clone, Debug)]
pub struct ImageCropperZoom(gpui::WeakEntity<ImageCropper>);

impl ImageCropperZoom {
    /// Gets the zoom binding for this render. Use `state().zoom` for readback.
    #[must_use]
    pub fn bind(parts: &ImageCropperParts) -> Self {
        Self(parts.owner.clone())
    }

    /// Proposes a zoom change during adjustment.
    pub fn input(&self, value: f64, event: Option<InputEvent>, cx: &mut App) -> bool {
        self.0
            .update(cx, |owner, cx| {
                owner.with_event(event, |owner| owner.zoom_input(value, cx))
            })
            .unwrap_or(false)
    }

    /// Commits the adjustment.
    pub fn commit(&self, event: Option<InputEvent>, cx: &mut App) {
        let _ = self.0.update(cx, |owner, cx| {
            owner.with_event(event, |owner| owner.zoom_commit(cx))
        });
    }
}

/// A control that rotates the image clockwise.
#[derive(Debug)]
pub struct ImageCropperRotate;

impl ImageCropperRotate {
    /// Adds native button semantics and rotation to the app's element.
    #[must_use]
    pub fn bind(parts: &ImageCropperParts, element: Div) -> impl IntoElement {
        let owner = parts.owner.clone();
        element
            .id("image-cropper-rotate")
            .role(Role::Button)
            .when(parts.enabled(), |button| button.focusable().tab_stop(true))
            .on_click(move |event, _, cx| {
                let _ = owner.update(cx, |owner, cx| {
                    owner.with_event(Some(InputEvent::Click(event.clone())), |owner| {
                        owner.rotate(true, cx)
                    });
                });
            })
    }
}

/// A control that mirrors the image.
#[derive(Debug)]
pub struct ImageCropperFlip;

impl ImageCropperFlip {
    /// Adds native button semantics and mirroring to the app's element.
    #[must_use]
    pub fn bind(
        parts: &ImageCropperParts,
        props: ImageCropperFlipProps,
        element: Div,
    ) -> impl IntoElement {
        let owner = parts.owner.clone();
        element
            .id((
                "image-cropper-flip",
                usize::from(props.direction == ImageCropperFlipDirection::Vertical),
            ))
            .role(Role::Button)
            .when(parts.enabled(), |button| button.focusable().tab_stop(true))
            .on_click(move |event, _, cx| {
                let _ = owner.update(cx, |owner, cx| {
                    owner.with_event(Some(InputEvent::Click(event.clone())), |owner| {
                        owner.flip(props.direction, cx)
                    });
                });
            })
    }
}
