use super::*;
use crate::dialog::{
    DialogBackdrop, DialogContent, DialogContentProps, DialogViewport, DialogViewportProps,
};
use gpui::{AnyElement, Div, FocusHandle, IntoElement, RenderOnce, Role, canvas, prelude::*, px};

/// Focus destinations and native labels for the sheet.
#[derive(Clone, Debug, Default)]
pub struct DrawerContentProps {
    /// Focus on opening.
    #[doc(alias = "initialFocus")]
    pub initial_focus: popups::PopupFocusTarget,
    /// Focus on closing.
    #[doc(alias = "finalFocus")]
    pub final_focus: popups::PopupFocusTarget,
    /// Keep the hidden sheet and its backdrop between openings.
    #[doc(alias = "keepMounted")]
    pub keep_mounted: bool,
    /// Accessible name for application-owned text.
    pub label: Option<SharedString>,
    /// Accessible description for application-owned text.
    pub description: Option<SharedString>,
}

/// The dialog and sheet state delivered to the panel.
#[derive(Clone, Debug)]
pub struct DrawerContentState<P = ()> {
    /// Whether the sheet is open.
    pub open: bool,
    /// Current modality at rest.
    pub modal: Modal,
    /// Opened inside another dialog or drawer.
    pub nested: bool,
    /// A descendant is open.
    #[doc(alias = "nestedOpen")]
    pub nested_open: bool,
    /// Depth of open descendants.
    pub stack: usize,
    /// Data from the active trigger.
    pub payload: Option<P>,
    /// A Close action is in flight.
    pub pending: bool,
    /// Destination, including while moving.
    #[doc(alias = "snapPoint")]
    pub snap_point: Option<SnapPoint>,
    /// At the largest resolved point.
    pub expanded: bool,
    /// The pointer owns the sheet.
    pub dragging: bool,
    /// Physical edge after resolving writing direction.
    pub side: PhysicalSide,
    /// The page behind the sheet remains usable at this point.
    pub interactive: bool,
}

/// The sheet's dialog panel.
#[derive(Debug)]
pub struct DrawerContent;
impl DrawerContent {
    /// Bind the application panel to the window layer and its native gestures.
    pub fn bind<P: Clone + PartialEq + 'static, R: Clone + 'static>(
        root: &Drawer<P, R>,
        focus: FocusHandle,
        props: DrawerContentProps,
        window: &mut Window,
        cx: &mut App,
        render: impl FnOnce(DrawerContentState<P>, &mut Window, &mut App) -> Div,
    ) -> Option<AnyElement> {
        let model = &root.api.model;
        // Only a handle mounted in this frame may claim touches.
        model.handle.set(None);
        model.keep.set(props.keep_mounted);
        if model.asleep.get() && !props.keep_mounted {
            return None;
        }
        model.sample(window, cx);
        root.api.sync_drawer_modal();
        let props = DialogContentProps {
            initial_focus: props.initial_focus,
            final_focus: props.final_focus,
            keep_mounted: props.keep_mounted,
            label: props.label,
            description: props.description,
            inline: false,
        };
        DialogContent::bind(root, focus, props, window, cx, |s, window, cx| {
            let state = DrawerContentState {
                open: s.open,
                modal: s.modal,
                nested: s.nested,
                nested_open: s.nested_open,
                stack: s.stack,
                payload: s.payload,
                pending: s.pending,
                side: model.options.borrow().side,
                interactive: model.interactive.get(),
                snap_point: model.point.get(),
                expanded: model
                    .index()
                    .is_some_and(|index| index + 1 == model.points.borrow().len()),
                dragging: model.dragging.get(),
            };
            render(state, window, cx)
        })
    }
}

/// State of the layer behind the sheet.
#[derive(Debug, Clone, Copy)]
pub struct DrawerBackdropState {
    /// Whether the drawer is open.
    pub open: bool,
    /// Opened inside another dialog or sheet.
    pub nested: bool,
    /// A descendant is open.
    #[doc(alias = "nestedOpen")]
    pub nested_open: bool,
    /// Presses pass through the backdrop.
    pub interactive: bool,
}
/// The application-supplied dimming layer.
#[derive(Debug)]
pub struct DrawerBackdrop;
impl DrawerBackdrop {
    /// Follow the sheet's dim curve while moving.
    pub fn bind<P: Clone + PartialEq + 'static, R: Clone + 'static>(
        root: &Drawer<P, R>,
        render: impl FnOnce(DrawerBackdropState) -> Div,
    ) -> Option<AnyElement> {
        let model = &root.api.model;
        DialogBackdrop::bind(root, |s| {
            let interactive = model.interactive.get();
            render(DrawerBackdropState {
                open: s.open,
                nested: s.nested,
                nested_open: s.nested_open,
                interactive,
            })
            .opacity(model.dim())
            .when(interactive, |el| el.hidden())
        })
    }
}
/// Optional explicit window viewport surrounding the sheet.
#[derive(Debug)]
pub struct DrawerViewport;
impl DrawerViewport {
    /// Keep the viewport present with its content.
    pub fn bind<P: Clone + PartialEq + 'static, R: Clone + 'static>(
        root: &Drawer<P, R>,
        el: Div,
    ) -> Option<AnyElement> {
        DialogViewport::bind(
            root,
            DialogViewportProps {
                placed: true,
                keep_mounted: root.api.model.keep.get(),
            },
            |_| el,
        )
    }
}

/// Current position and directions available to the handle.
#[derive(Clone, Copy, Debug)]
pub struct DrawerHandleState {
    /// Resting destination.
    #[doc(alias = "snapPoint")]
    pub snap_point: Option<SnapPoint>,
    /// Another larger point exists.
    #[doc(alias = "canExpand")]
    pub can_expand: bool,
    /// Another smaller point exists.
    #[doc(alias = "canCollapse")]
    pub can_collapse: bool,
}
/// Native button that steps through the resolved snap points.
#[derive(Debug)]
pub struct DrawerHandle;
impl DrawerHandle {
    /// Give the application button a name, focus, drag and key bindings.
    pub fn bind<P, R>(
        root: &Drawer<P, R>,
        label: impl Into<SharedString>,
        render: impl FnOnce(DrawerHandleState) -> Div,
    ) -> AnyElement {
        let model = &root.api.model;
        let index = model.index();
        let state = DrawerHandleState {
            snap_point: model.point.get(),
            can_expand: index.is_some_and(|i| i + 1 < model.points.borrow().len()),
            can_collapse: index.is_some_and(|i| i > 0),
        };
        Handle {
            model: model.clone(),
            label: label.into(),
            el: render(state),
        }
        .into_any_element()
    }
}

#[derive(IntoElement)]
struct Handle {
    model: Rc<Model>,
    label: SharedString,
    el: Div,
}
impl RenderOnce for Handle {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let model = self.model;
        let id = SharedString::from(format!("drawer-handle-{:p}", Rc::as_ptr(&model)));
        let focus = window
            .use_keyed_state(id.clone(), cx, |_, cx| cx.focus_handle().tab_stop(true))
            .read(cx)
            .clone();
        let measure = model.clone();
        let click = model.clone();
        self.el
            .id(id)
            .track_focus(&focus)
            .role(Role::Button)
            .aria_label(self.label)
            .child(
                canvas(
                    move |bounds, _, _| measure.handle.set(Some(bounds)),
                    |_, (), _, _| {},
                )
                .absolute()
                .inset_0(),
            )
            .on_click(move |event, window, cx| {
                if !click.suppress_click.replace(false)
                    && let Some(event) = popups::popup_click(event, &focus, window)
                {
                    click.cycle(event, window, cx);
                }
            })
            .on_key_down(move |event, window, cx| {
                if window.default_prevented() || event.keystroke.modifiers.modified() {
                    return;
                }
                let key = event.keystroke.key.as_str();
                let input = InputEvent::Key(event.clone());
                if matches!(key, "enter" | "space") {
                    if !event.is_held {
                        model.cycle(input, window, cx);
                    }
                } else {
                    let side = model.options.borrow().side;
                    let Some(target) =
                        handle_key(side, key, model.index(), model.points.borrow().len())
                    else {
                        return;
                    };
                    model.step(
                        target,
                        DrawerSnapPointChangeReason::HandleKey,
                        Some(input),
                        window,
                        cx,
                    );
                }
                window.prevent_default();
                cx.stop_propagation();
            })
    }
}
impl Model {
    pub(super) fn cycle(&self, event: InputEvent, window: &mut Window, cx: &App) {
        let count = self.points.borrow().len();
        if count > 0 {
            self.step(
                self.index().map_or(0, |i| (i + 1) % count),
                DrawerSnapPointChangeReason::HandlePress,
                Some(event),
                window,
                cx,
            );
        }
    }
}
fn handle_key(side: PhysicalSide, key: &str, index: Option<usize>, count: usize) -> Option<usize> {
    let last = count.checked_sub(1)?;
    let (expand, collapse) = match side {
        PhysicalSide::Bottom => ("up", "down"),
        PhysicalSide::Top => ("down", "up"),
        PhysicalSide::Left => ("right", "left"),
        PhysicalSide::Right => ("left", "right"),
    };
    match key {
        "home" => Some(0),
        "end" => Some(last),
        k if k == expand => Some(index.map_or(0, |i| (i + 1).min(last))),
        k if k == collapse => Some(index.unwrap_or(0).saturating_sub(1)),
        _ => None,
    }
}

/// Properties animated by the drawer's expansion.
#[derive(Debug, Clone, Default)]
pub struct DrawerOutletProps {
    /// Per-property frames in closed-to-expanded order.
    pub keyframes: DrawerKeyframes,
}
/// Live sheet variables for an application-owned element.
#[derive(Debug, Clone)]
pub struct DrawerOutletState {
    /// Whether the drawer is open.
    pub open: bool,
    /// Fraction of travel to the largest point.
    pub progress: f32,
    /// Current visible extent in pixels.
    pub offset: Pixels,
    /// Native samples of the application's keyframes.
    pub keyframes: std::collections::BTreeMap<String, String>,
}
/// An element inside or outside the sheet following its motion.
#[derive(Debug)]
pub struct DrawerOutlet;
impl DrawerOutlet {
    /// Render with the latest authored keyframes. The root connects external outlets.
    pub fn bind<P, R, E: IntoElement>(
        root: &Drawer<P, R>,
        props: DrawerOutletProps,
        render: impl FnOnce(DrawerOutletState) -> E,
    ) -> E {
        let model = &root.api.model;
        let amount = model.expansion();
        let keyframes = props
            .keyframes
            .into_iter()
            .filter_map(|(key, values)| Some((key, interpolate(&values, amount)?)))
            .collect();
        render(DrawerOutletState {
            open: model.open.get(),
            progress: model.progress(),
            offset: px(model.extent.get() as f32),
            keyframes,
        })
    }
}
fn interpolate(values: &[String], amount: f64) -> Option<String> {
    let step = amount * values.len().checked_sub(1)? as f64;
    let i = step.floor() as usize;
    let a = values.get(i)?;
    let Some(b) = values.get(i + 1) else {
        return Some(a.clone());
    };
    let fraction = step - i as f64;
    fn numeric(s: &str) -> Option<(f64, &str)> {
        let end = s
            .find(|c: char| !c.is_ascii_digit() && !matches!(c, '-' | '.' | '+'))
            .unwrap_or(s.len());
        Some((s[..end].parse().ok()?, &s[end..]))
    }
    if let (Some((start, unit)), Some((end, other))) = (numeric(a), numeric(b))
        && unit == other
    {
        Some(format!("{}{unit}", start + (end - start) * fraction))
    } else {
        Some(if fraction < 0.5 { a } else { b }.clone())
    }
}
