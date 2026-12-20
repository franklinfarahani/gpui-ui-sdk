// Upstream `platform/bind-layer.ts` and the stack of `platform/layers.ts` that
// layers share: Escape goes to the topmost, a press outside closes from the top.

use gpui::{
    AnyElement, App, AppContext, Bounds, DispatchPhase, Element, ElementId, Entity, Global,
    GlobalElementId, HitboxBehavior, InspectorElementId, IntoElement, LayoutId, MouseDownEvent,
    Pixels, Point, Subscription, Window, WindowId, deferred,
};
use std::{
    cell::{Cell, RefCell},
    panic::Location,
    rc::{Rc, Weak},
};

/// Why a layer of your own is asked to close.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayerDismissReason {
    /// Escape, while the layer is the topmost.
    #[doc(alias = "escape-key")]
    EscapeKey,
    /// A press outside it and every layer above it.
    #[doc(alias = "outside-press")]
    OutsidePress,
    /// The window lost focus, with `close_on_blur`.
    #[doc(alias = "window-blur")]
    WindowBlur,
}

/// Runs when Escape, a press outside or the window losing focus asks a layer to close.
pub type OnDismiss = Rc<dyn Fn(LayerDismissReason, &mut Window, &mut App)>;

/// Whether a point counts as inside a layer, like its trigger.
pub type Contains = Rc<dyn Fn(Point<Pixels>) -> bool>;

/// Options for [`bind_layer`]: upstream's inline options object.
#[derive(Clone)]
pub struct BindLayerOptions {
    /// Runs when Escape, a press outside or the window losing focus asks the layer to close.
    pub on_dismiss: OnDismiss,
    /// Other places that count as inside, like the trigger that opened it.
    pub contains: Option<Contains>,
    /// Whether a press outside only closes the layer, without reaching what's
    /// beneath. Defaults to `false`.
    pub modal: bool,
    /// Whether it draws above everything else. Defaults to `false`.
    pub top_layer: bool,
    /// Whether the window losing focus closes it. Defaults to `false`.
    pub close_on_blur: bool,
}

impl BindLayerOptions {
    /// Options with `on_dismiss` and upstream's defaults for the rest.
    pub fn new(on_dismiss: impl Fn(LayerDismissReason, &mut Window, &mut App) + 'static) -> Self {
        Self {
            on_dismiss: Rc::new(on_dismiss),
            contains: None,
            modal: false,
            top_layer: false,
            close_on_blur: false,
        }
    }
}

impl std::fmt::Debug for BindLayerOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BindLayerOptions")
            .field("modal", &self.modal)
            .field("top_layer", &self.top_layer)
            .field("close_on_blur", &self.close_on_blur)
            .finish_non_exhaustive()
    }
}

// One layer in the stack, alive while its element renders.
type NativeHit = Box<dyn Fn(Point<Pixels>, &App) -> bool>;

struct Entry {
    native: Option<NativeHit>,
    window: WindowId,
    persistent: bool,
    close_on_blur: Cell<bool>,
    bounds: Cell<Option<Bounds<Pixels>>>,
    contains: RefCell<Option<Contains>>,
    on_dismiss: RefCell<Option<OnDismiss>>,
}

impl Entry {
    fn holds(&self, at: Point<Pixels>, cx: &App) -> bool {
        if let Some(hit) = &self.native {
            return hit(at, cx);
        }
        self.bounds.get().is_some_and(|bounds| bounds.contains(&at))
            || self
                .contains
                .borrow()
                .as_ref()
                .is_some_and(|contains| contains(at))
    }
}

// The layers in the order they opened.
#[derive(Default)]
struct Stack(Vec<Weak<Entry>>);

impl Global for Stack {}

impl Stack {
    fn live(&mut self, window: WindowId) -> Vec<Rc<Entry>> {
        self.0.retain(|entry| entry.strong_count() > 0);
        self.0
            .iter()
            .filter_map(Weak::upgrade)
            .filter(|entry| entry.window == window)
            .collect()
    }
}

// Native popups already receive the original key and pointer events. Join
// their lifetimes to the same stack without installing a second listener
// that would discard those events or bypass release-to-dismiss.
pub(crate) struct NativeLayer(Rc<Entry>);

impl std::fmt::Debug for NativeLayer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("NativeLayer").field(&self.0.window).finish()
    }
}

impl NativeLayer {
    pub(crate) fn push(
        window: &Window,
        cx: &mut App,
        hit: impl Fn(Point<Pixels>, &App) -> bool + 'static,
    ) -> Self {
        let entry = Rc::new(Entry {
            window: window.window_handle().window_id(),
            native: Some(Box::new(hit)),
            persistent: false,
            close_on_blur: Cell::default(),
            bounds: Cell::default(),
            contains: RefCell::default(),
            on_dismiss: RefCell::default(),
        });
        let stack = cx.default_global::<Stack>();
        stack.0.retain(|entry| entry.strong_count() > 0);
        stack.0.push(Rc::downgrade(&entry));
        Self(entry)
    }

    pub(crate) fn topmost(&self, cx: &mut App) -> bool {
        cx.default_global::<Stack>()
            .live(self.0.window)
            .iter()
            .rev()
            .find(|entry| !entry.persistent)
            .is_some_and(|entry| Rc::ptr_eq(entry, &self.0))
    }

    pub(crate) fn covered(&self, at: Point<Pixels>, cx: &mut App) -> bool {
        covered(&self.0, at, cx)
    }
}

fn covered(entry: &Rc<Entry>, at: Point<Pixels>, cx: &mut App) -> bool {
    let layers = cx.default_global::<Stack>().live(entry.window);
    let mut above = false;
    for layer in layers {
        if Rc::ptr_eq(&layer, entry) {
            above = true;
        } else if (above || layer.persistent) && layer.holds(at, cx) {
            return true;
        }
    }
    false
}

struct Watch;

struct Layered {
    entry: Rc<Entry>,
    _watch: Option<(Subscription, Entity<Watch>, Subscription)>,
}

/// Makes an element a layer in the stack layers share, for as long as it
/// renders. Escape goes to the topmost layer, so one opened from inside yours
/// closes first; a press outside every layer above it closes it; and a modal
/// one keeps presses from reaching what drew before it. With `top_layer`, the
/// element draws above everything else and positions itself.
///
/// Layers are told apart by where `bind_layer` is written. To bind several
/// from one place, give each an element with its own ID around it.
#[track_caller]
#[doc(alias = "bindLayer")]
pub fn bind_layer(el: impl IntoElement, options: BindLayerOptions) -> AnyElement {
    let top = options.top_layer;
    let layer = Layer {
        id: ElementId::CodeLocation(*Location::caller()),
        child: el.into_any_element(),
        options: Some(options),
        persistent: false,
        entry: None,
    };
    if top {
        deferred(layer).into_any_element()
    } else {
        layer.into_any_element()
    }
}

/// Makes an element a persistent layer, like a toast region: it stays above
/// popups, and presses inside it don't close them.
#[track_caller]
#[doc(alias = "bindPersistentLayer")]
pub fn bind_persistent_layer(el: impl IntoElement) -> AnyElement {
    deferred(Layer {
        id: ElementId::CodeLocation(*Location::caller()),
        child: el.into_any_element(),
        options: None,
        persistent: true,
        entry: None,
    })
    .priority(1)
    .into_any_element()
}

struct Layer {
    id: ElementId,
    child: AnyElement,
    options: Option<BindLayerOptions>,
    persistent: bool,
    entry: Option<Rc<Entry>>,
}

fn dismiss(entry: &Entry, reason: LayerDismissReason, window: &mut Window, cx: &mut App) {
    let on_dismiss = entry.on_dismiss.borrow().clone();
    if let Some(on_dismiss) = on_dismiss {
        on_dismiss(reason, window, cx);
    }
}

fn escape(entry: &Weak<Entry>) -> impl Fn(&gpui::KeystrokeEvent, &mut Window, &mut App) + 'static {
    let entry = entry.clone();
    move |event, window, cx| {
        if event.keystroke.key != "escape" {
            return;
        }
        let Some(entry) = entry.upgrade() else { return };
        // Interceptors hear every window: only this layer's own counts.
        if window.window_handle().window_id() != entry.window {
            return;
        }
        let topmost = cx
            .default_global::<Stack>()
            .live(entry.window)
            .into_iter()
            .rfind(|layer| !layer.persistent);
        if topmost.is_some_and(|topmost| Rc::ptr_eq(&topmost, &entry)) {
            cx.stop_propagation();
            dismiss(&entry, LayerDismissReason::EscapeKey, window, cx);
        }
    }
}

impl Element for Layer {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let options = self.options.take();
        let persistent = self.persistent;
        let window_id = window.window_handle().window_id();
        let Some(id) = id else { return };
        let entry = window.with_element_state::<Layered, _>(id, |layered, window| {
            let layered = layered.unwrap_or_else(|| {
                let entry = Rc::new(Entry {
                    native: None,
                    window: window_id,
                    persistent,
                    close_on_blur: Cell::new(false),
                    bounds: Cell::new(None),
                    contains: RefCell::new(None),
                    on_dismiss: RefCell::new(None),
                });
                cx.default_global::<Stack>().0.push(Rc::downgrade(&entry));
                let weak = Rc::downgrade(&entry);
                let watch = (!persistent).then(|| {
                    // GPUI tells only views when the window's focus changes.
                    let view = cx.new(|_| Watch);
                    let blur = view.update(cx, |_, cx| {
                        let weak = weak.clone();
                        cx.observe_window_activation(window, move |_, window, cx| {
                            if let Some(entry) = weak.upgrade()
                                && entry.close_on_blur.get()
                                && !window.is_window_active()
                            {
                                dismiss(&entry, LayerDismissReason::WindowBlur, window, cx);
                            }
                        })
                    });
                    (cx.intercept_keystrokes(escape(&weak)), view, blur)
                });
                Layered {
                    entry,
                    _watch: watch,
                }
            });
            (layered.entry.clone(), layered)
        });
        entry.bounds.set(Some(bounds));
        if let Some(options) = &options {
            *entry.contains.borrow_mut() = options.contains.clone();
            *entry.on_dismiss.borrow_mut() = Some(options.on_dismiss.clone());
            entry.close_on_blur.set(options.close_on_blur);
            if options.modal {
                let view = Bounds::new(Point::default(), window.viewport_size());
                window.insert_hitbox(view, HitboxBehavior::BlockMouse);
            }
        }
        self.child.prepaint(window, cx);
        self.entry = Some(entry);
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.paint(window, cx);
        let Some(entry) = self.entry.clone().filter(|entry| !entry.persistent) else {
            return;
        };
        window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
            if phase != DispatchPhase::Capture || entry.holds(event.position, cx) {
                return;
            }
            if !covered(&entry, event.position, cx) {
                dismiss(&entry, LayerDismissReason::OutsidePress, window, cx);
            }
        });
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "platform")))]
mod tests;
