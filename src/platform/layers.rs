// Upstream `platform/bind-layer.ts` and the stack of `platform/layers.ts` that
// layers share: Escape goes to the topmost, a press outside closes from the top.

use crate::kernel::InputEvent;
use gpui::{
    AnyElement, App, AppContext, Bounds, DispatchPhase, Element, ElementId, Entity, Global,
    GlobalElementId, HitboxBehavior, InspectorElementId, IntoElement, LayoutId, MouseButton,
    MouseDownEvent, Pixels, Point, Subscription, Window, WindowId, deferred,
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
/// GPUI delivers window deactivation through an observer, so that reason has no input event.
pub type OnDismiss = Rc<dyn Fn(LayerDismissReason, Option<InputEvent>, &mut Window, &mut App)>;

/// Whether a point counts as inside a layer, like its trigger.
pub type Contains = Rc<dyn Fn(Point<Pixels>) -> bool>;

/// Options for [`bind_layer`]: upstream's inline options object.
#[derive(Clone)]
pub struct BindLayerOptions {
    /// Runs when Escape, a press outside or the window losing focus asks the layer to close.
    #[doc(alias = "onDismiss")]
    pub on_dismiss: OnDismiss,
    /// Other places that count as inside, like the trigger that opened it.
    pub contains: Option<Contains>,
    /// Whether a press outside only closes the layer, without reaching what's
    /// beneath. Defaults to `false`.
    pub modal: bool,
    /// Whether it draws above everything else. Defaults to `false`.
    #[doc(alias = "topLayer")]
    pub top_layer: bool,
    /// Whether the window losing focus closes it. Defaults to `false`.
    #[doc(alias = "closeOnBlur")]
    pub close_on_blur: bool,
}

impl BindLayerOptions {
    /// Options with `on_dismiss` and upstream's defaults for the rest.
    pub fn new(
        on_dismiss: impl Fn(LayerDismissReason, Option<InputEvent>, &mut Window, &mut App) + 'static,
    ) -> Self {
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

type OnBack = Rc<dyn Fn(&mut Window, &mut App)>;

#[derive(Default)]
pub(crate) struct DialogLayer {
    pub(crate) on_back: Option<OnBack>,
    pub(crate) panel: Option<gpui::FocusHandle>,
    pub(crate) escape_focus: Option<gpui::FocusHandle>,
    pub(crate) persistent: Vec<Bounds<Pixels>>,
    pub(crate) order: Rc<Cell<Option<u32>>>,
}

impl DialogLayer {
    fn order_for(&self, focus: &gpui::FocusHandle, window: &Window) -> Option<u32> {
        let panel = self.panel.as_ref()?;
        if panel == focus || panel.contains(focus, window) {
            self.order.get()
        } else {
            None
        }
    }
}

// A context area belongs to its popup for secondary presses only. Use
// the same test for the layer itself and for layers underneath it.
pub(crate) type PopupContains = Rc<dyn Fn(Point<Pixels>, MouseButton, &App) -> bool>;

fn point_hit(contains: Contains) -> PopupContains {
    Rc::new(move |at, _, _| contains(at))
}

type TakesEscape = Box<dyn Fn(&Window, &App) -> bool>;

type TriggerContains = Box<dyn Fn(&gpui::FocusHandle, &Window) -> bool>;

pub(crate) struct MenuLayer {
    pub(crate) return_target: Rc<crate::menus::MenuReturn>,
    pub(crate) panel: gpui::FocusHandle,
    pub(crate) on_trigger: TriggerContains,
    pub(crate) full: bool,
}

struct MenuInput {
    root: Option<MenuLayer>,
    takes_escape: TakesEscape,
}

struct LayerOptions {
    menu: Option<MenuInput>,
    shield_content: bool,
    scope: Option<DialogLayer>,
    on_dismiss: OnDismiss,
    contains: Option<PopupContains>,
    modal: bool,
    close_on_blur: bool,
    dialog: bool,
}

struct NativeSurface {
    panel: gpui::FocusHandle,
    trigger: Option<gpui::FocusHandle>,
    hit: NativeHit,
}

struct Entry {
    native: Option<NativeSurface>,
    window: WindowId,
    persistent: bool,
    pressed_outside: Cell<bool>,
    bounds: Cell<Option<Bounds<Pixels>>>,
    options: RefCell<Option<LayerOptions>>,
}

impl Entry {
    fn takes_escape(&self, window: &Window, cx: &App) -> bool {
        !self.persistent
            && self
                .options
                .borrow()
                .as_ref()
                .and_then(|options| options.menu.as_ref())
                .is_none_or(|menu| (menu.takes_escape)(window, cx))
    }

    fn is_dialog(&self) -> bool {
        self.options
            .borrow()
            .as_ref()
            .is_some_and(|options| options.dialog)
    }

    fn holds(&self, at: Point<Pixels>, button: MouseButton, cx: &App) -> bool {
        if let Some(surface) = &self.native {
            return (surface.hit)(at, cx);
        }
        self.bounds.get().is_some_and(|bounds| bounds.contains(&at))
            || self
                .options
                .borrow()
                .as_ref()
                .and_then(|options| options.contains.as_ref())
                .is_some_and(|contains| contains(at, button, cx))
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
        panel: &gpui::FocusHandle,
        trigger: Option<gpui::FocusHandle>,
        hit: impl Fn(Point<Pixels>, &App) -> bool + 'static,
    ) -> Self {
        let entry = Rc::new(Entry {
            window: window.window_handle().window_id(),
            native: Some(NativeSurface {
                panel: panel.clone(),
                trigger,
                hit: Box::new(hit),
            }),
            persistent: false,
            pressed_outside: Cell::default(),
            bounds: Cell::default(),
            options: RefCell::default(),
        });
        let stack = cx.default_global::<Stack>();
        stack.0.retain(|entry| entry.strong_count() > 0);
        stack.0.push(Rc::downgrade(&entry));
        Self(entry)
    }

    pub(crate) fn topmost(&self, window: &Window, cx: &mut App) -> bool {
        cx.default_global::<Stack>()
            .live(self.0.window)
            .iter()
            .rev()
            .find(|entry| entry.takes_escape(window, cx))
            .is_some_and(|entry| Rc::ptr_eq(entry, &self.0))
    }

    pub(crate) fn covered(&self, event: &MouseDownEvent, cx: &mut App) -> bool {
        covered(&self.0, event.position, event.button, cx)
    }
}

fn covered(entry: &Rc<Entry>, at: Point<Pixels>, button: MouseButton, cx: &mut App) -> bool {
    let layers = cx.default_global::<Stack>().live(entry.window);
    let mut above = false;
    for layer in layers {
        if Rc::ptr_eq(&layer, entry) {
            above = true;
        } else if above || layer.persistent {
            // A dialog shields the stack beneath it. A modal layer above a
            // dialog consumes the press before it reaches the dialog.
            if layer.holds(at, button, cx)
                || layer
                    .options
                    .borrow()
                    .as_ref()
                    .is_some_and(|options| options.dialog || (options.modal && entry.is_dialog()))
            {
                return true;
            }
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
    let BindLayerOptions {
        on_dismiss,
        contains,
        modal,
        top_layer,
        close_on_blur,
    } = options;
    layer_element(
        ElementId::CodeLocation(*Location::caller()),
        el,
        top_layer,
        LayerOptions {
            menu: None,
            shield_content: false,
            scope: None,
            contains: contains.map(point_hit),
            modal,
            close_on_blur,
            dialog: false,
            on_dismiss,
        },
    )
}

// Menu layers can outlive their surfaces. Keep the same element ID across
// exit for press ordering and decide Escape eligibility at dispatch time.
pub(crate) fn bind_popup_input(
    id: &'static str,
    panel: Option<AnyElement>,
    root: Option<MenuLayer>,
    contains: Option<PopupContains>,
    takes_escape: impl Fn(&Window, &App) -> bool + 'static,
    on_dismiss: impl Fn(LayerDismissReason, Option<InputEvent>, &mut Window, &mut App) + 'static,
) -> AnyElement {
    use gpui::Styled;
    let shield_content = panel.is_some();
    layer_element(
        id.into(),
        panel.unwrap_or_else(|| gpui::div().absolute().size_0().into_any_element()),
        false,
        LayerOptions {
            menu: Some(MenuInput {
                root,
                takes_escape: Box::new(takes_escape),
            }),
            shield_content,
            scope: None,
            contains,
            modal: false,
            close_on_blur: false,
            dialog: false,
            on_dismiss: Rc::new(on_dismiss),
        },
    )
}

pub(crate) fn bind_popup_layer(
    id: &'static str,
    el: impl IntoElement,
    contains: Option<PopupContains>,
    modal: bool,
    close_on_blur: bool,
    dialog: bool,
    on_dismiss: impl Fn(LayerDismissReason, Option<InputEvent>, &mut Window, &mut App) + 'static,
) -> AnyElement {
    layer_element(
        id.into(),
        el,
        false,
        LayerOptions {
            menu: None,
            shield_content: true,
            scope: None,
            contains,
            modal,
            close_on_blur,
            dialog,
            on_dismiss: Rc::new(on_dismiss),
        },
    )
}

fn layer_element(
    id: ElementId,
    el: impl IntoElement,
    top: bool,
    options: LayerOptions,
) -> AnyElement {
    let layer = Layer {
        id,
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
    options: Option<LayerOptions>,
    persistent: bool,
    entry: Option<Rc<Entry>>,
}

fn dismiss(
    entry: &Entry,
    reason: LayerDismissReason,
    event: Option<InputEvent>,
    window: &mut Window,
    cx: &mut App,
) {
    let on_dismiss = entry
        .options
        .borrow()
        .as_ref()
        .map(|options| options.on_dismiss.clone());
    if let Some(on_dismiss) = on_dismiss {
        on_dismiss(reason, event, window, cx);
    }
}

fn dismiss_on_press(entry: &Rc<Entry>, event: &MouseDownEvent, window: &mut Window, cx: &mut App) {
    let layers = cx.default_global::<Stack>().live(entry.window);
    let managed = layers
        .iter()
        .filter(|layer| !layer.persistent && layer.native.is_none());
    if !managed
        .clone()
        .next()
        .is_some_and(|first| Rc::ptr_eq(first, entry))
    {
        return;
    }

    // GPUI delivers capture in paint order. Decide against the open stack and
    // call the topmost first, even when a callback changes what renders next.
    let mut dismissed = Vec::new();
    for layer in managed.rev() {
        layer.pressed_outside.set(false);
        if layer.holds(event.position, event.button, cx)
            || covered(layer, event.position, event.button, cx)
        {
            continue;
        }
        if layer.is_dialog() {
            layer
                .pressed_outside
                .set(event.button == gpui::MouseButton::Left);
        } else {
            dismissed.push(layer);
        }
    }
    for layer in dismissed {
        dismiss(
            layer,
            LayerDismissReason::OutsidePress,
            Some(InputEvent::MouseDown(event.clone())),
            window,
            cx,
        );
    }
}

// Only a newer page-freezing layer supersedes a full Menu. An unrelated
// nonmodal popup stays inert even when it was opened more recently.
pub(crate) enum MenuScope {
    Unrestricted,
    Covered,
    PanelOnly,
    PanelAndTriggers,
}

pub(crate) fn menu_scope(panel: &gpui::FocusHandle, window: WindowId, cx: &App) -> MenuScope {
    let Some(stack) = cx.try_global::<Stack>() else {
        return MenuScope::Unrestricted;
    };
    let mut found = false;
    for entry in stack
        .0
        .iter()
        .rev()
        .filter_map(Weak::upgrade)
        .filter(|entry| entry.window == window)
    {
        let options = entry.options.borrow();
        let Some(options) = options.as_ref() else {
            continue;
        };
        if let Some(menu) = options
            .menu
            .as_ref()
            .and_then(|menu| menu.root.as_ref())
            .filter(|root| root.full)
            .map(|root| &root.panel)
        {
            if found {
                // The lower Menu only exempts the newer panel, not its trigger.
                return MenuScope::PanelOnly;
            }
            if menu != panel {
                return MenuScope::Covered;
            }
            found = true;
        } else if !found && options.modal && options.scope.is_some() {
            return MenuScope::Unrestricted;
        }
    }
    if found {
        MenuScope::PanelAndTriggers
    } else {
        MenuScope::Unrestricted
    }
}

pub(crate) fn covered_focus(focus: &gpui::FocusHandle, window: &Window, cx: &App) -> bool {
    let Some(stack) = cx.try_global::<Stack>() else {
        return false;
    };
    for entry in stack
        .0
        .iter()
        .rev()
        .filter_map(Weak::upgrade)
        .filter(|e| e.window == window.window_handle().window_id())
    {
        let options = entry.options.borrow();
        if let Some(panel) = options
            .as_ref()
            .and_then(|options| options.scope.as_ref()?.panel.as_ref())
        {
            if panel == focus {
                return false;
            }
            if panel.contains_focused(window, cx) {
                return true;
            }
        }
    }
    false
}

// A shortcut can open another popup during the same dispatch, including
// a Menubar switch that has already closed its previous member. Keep this
// through deferred owner updates and expire it on the next foreground turn.
#[derive(Default)]
struct ClosedLayers(std::collections::HashMap<WindowId, ClosedLayer>);

#[derive(Clone)]
pub(crate) enum ClosedLayer {
    Menu(Rc<crate::menus::ClosedMenu>),
    Target(Option<gpui::WeakFocusHandle>),
}
impl Global for ClosedLayers {}

pub(crate) fn mark_layer_closed(window: WindowId, layer: ClosedLayer, cx: &mut App) {
    if cx
        .default_global::<ClosedLayers>()
        .0
        .insert(window, layer)
        .is_none()
    {
        cx.spawn(async move |cx| {
            cx.update(|cx| cx.default_global::<ClosedLayers>().0.remove(&window));
        })
        .detach();
    }
}

pub(crate) fn recently_closed(window: &Window, cx: &App) -> Option<ClosedLayer> {
    cx.try_global::<ClosedLayers>()?
        .0
        .get(&window.window_handle().window_id())
        .cloned()
}

pub(crate) enum OpenerLayer {
    Menu(Rc<crate::menus::MenuReturn>),
    Other,
}

pub(crate) fn opener_layer(
    focus: &gpui::FocusHandle,
    window: &Window,
    cx: &App,
) -> Option<OpenerLayer> {
    let id = window.window_handle().window_id();
    cx.try_global::<Stack>()?
        .0
        .iter()
        .rev()
        .filter_map(Weak::upgrade)
        .filter(|entry| entry.window == id)
        .find_map(|entry| {
            if let Some(surface) = &entry.native {
                return (surface.panel.contains(focus, window)
                    || surface
                        .trigger
                        .as_ref()
                        .is_some_and(|trigger| trigger.contains(focus, window)))
                .then_some(OpenerLayer::Other);
            }
            let options = entry.options.borrow();
            let options = options.as_ref()?;
            if options
                .scope
                .as_ref()
                .and_then(|scope| scope.order_for(focus, window))
                .is_some()
            {
                return Some(OpenerLayer::Other);
            }
            let menu = options.menu.as_ref()?;
            let root = menu.root.as_ref()?;
            ((menu.takes_escape)(window, cx)
                && (root.panel.contains(focus, window) || (root.on_trigger)(focus, window)))
            .then(|| OpenerLayer::Menu(root.return_target.clone()))
        })
}

/// The closest painted dialog containing a shortcut owner, including non-modal panels.
pub(crate) fn dialog_order_for(
    focus: &gpui::FocusHandle,
    window: &Window,
    cx: &App,
) -> Option<u32> {
    cx.try_global::<Stack>()?
        .0
        .iter()
        .rev()
        .filter_map(Weak::upgrade)
        .filter(|entry| entry.window == window.window_handle().window_id())
        .find_map(|entry| {
            let options = entry.options.borrow();
            options.as_ref()?.scope.as_ref()?.order_for(focus, window)
        })
}

pub(crate) fn blocking_dialog(window: &Window, cx: &App) -> Option<u32> {
    let stack = cx.try_global::<Stack>()?;
    stack
        .0
        .iter()
        .rev()
        .filter_map(Weak::upgrade)
        .filter(|entry| entry.window == window.window_handle().window_id())
        .find_map(|entry| {
            let options = entry.options.borrow();
            let options = options.as_ref().filter(|options| options.modal)?;
            options.scope.as_ref()?.order.get()
        })
}

#[track_caller]
pub(crate) fn bind_dialog_layer(
    el: impl IntoElement,
    modal: bool,
    scope: DialogLayer,
    contains: Contains,
    on_dismiss: impl Fn(LayerDismissReason, Option<InputEvent>, &mut Window, &mut App) + 'static,
) -> AnyElement {
    layer_element(
        ElementId::CodeLocation(*Location::caller()),
        el,
        false,
        LayerOptions {
            menu: None,
            shield_content: true,
            scope: Some(scope),
            modal,
            contains: Some(point_hit(contains)),
            dialog: true,
            close_on_blur: false,
            on_dismiss: Rc::new(on_dismiss),
        },
    )
}

fn escape(entry: &Weak<Entry>) -> impl Fn(&gpui::KeystrokeEvent, &mut Window, &mut App) + 'static {
    let entry = entry.clone();
    move |event, window, cx| {
        if event.keystroke.key != "escape" || window.default_prevented() {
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
            .rfind(|layer| {
                layer.takes_escape(window, cx)
                    && layer
                        .options
                        .borrow()
                        .as_ref()
                        .and_then(|options| options.scope.as_ref()?.escape_focus.as_ref())
                        .is_none_or(|focus| focus.contains_focused(window, cx))
            });
        // Inside a dialog the focused child gets first refusal (e.g. a
        // command search clearing its query). The surface handles the bubble.
        if entry
            .options
            .borrow()
            .as_ref()
            .and_then(|options| options.scope.as_ref()?.panel.as_ref())
            .is_some_and(|panel| panel.contains_focused(window, cx))
        {
            return;
        }
        if topmost.is_some_and(|topmost| Rc::ptr_eq(&topmost, &entry)) {
            window.prevent_default();
            cx.stop_propagation();
            let key = gpui::KeyDownEvent {
                keystroke: event.keystroke.clone(),
                is_held: false,
                prefer_character_input: matches!(
                    event.input_preference,
                    gpui::InputPreference::CharacterInput
                ),
            };
            dismiss(
                &entry,
                LayerDismissReason::EscapeKey,
                Some(InputEvent::Key(key)),
                window,
                cx,
            );
        }
    }
}

// GPUI's modal hitbox is rectangular. Partition around the explicitly
// persistent regions so the underlying controls still receive the press.
pub(crate) fn outside(area: Bounds<Pixels>, hole: Bounds<Pixels>) -> Vec<Bounds<Pixels>> {
    let cut = area.intersect(&hole);
    if cut.size.width <= gpui::px(0.) || cut.size.height <= gpui::px(0.) {
        return vec![area];
    }
    [
        Bounds::from_corners(area.origin, gpui::point(area.right(), cut.top())),
        Bounds::from_corners(gpui::point(area.left(), cut.bottom()), area.bottom_right()),
        Bounds::from_corners(
            gpui::point(area.left(), cut.top()),
            gpui::point(cut.left(), cut.bottom()),
        ),
        Bounds::from_corners(
            gpui::point(cut.right(), cut.top()),
            gpui::point(area.right(), cut.bottom()),
        ),
    ]
    .into_iter()
    .filter(|r| r.size.width > gpui::px(0.) && r.size.height > gpui::px(0.))
    .collect()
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
                    pressed_outside: Cell::new(false),
                    bounds: Cell::new(None),
                    options: RefCell::default(),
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
                                && !window.is_window_active()
                            {
                                entry.pressed_outside.set(false);
                                if entry
                                    .options
                                    .borrow()
                                    .as_ref()
                                    .is_some_and(|o| o.close_on_blur)
                                {
                                    dismiss(
                                        &entry,
                                        LayerDismissReason::WindowBlur,
                                        None,
                                        window,
                                        cx,
                                    );
                                }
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
        // Menu hit testing includes its measured panel. Let it reject a
        // visible surface that a different full Menu has made inert.
        entry.bounds.set(
            options
                .as_ref()
                .is_none_or(|o| o.menu.is_none())
                .then_some(bounds),
        );
        if let Some(scope) = options.as_ref().and_then(|o| o.scope.as_ref()) {
            let live = cx.default_global::<Stack>().live(window_id);
            scope.order.set(
                live.iter()
                    .position(|e| Rc::ptr_eq(e, &entry))
                    .map(|n| n as u32),
            );
        }
        if options.as_ref().is_some_and(|o| o.modal) {
            let view = Bounds::new(Point::default(), window.viewport_size());
            let mut blocks = vec![view];
            if let Some(scope) = options.as_ref().and_then(|o| o.scope.as_ref()) {
                for hole in &scope.persistent {
                    blocks = blocks
                        .into_iter()
                        .flat_map(|area| outside(area, *hole))
                        .collect();
                }
            }
            for block in blocks {
                window.insert_hitbox(block, HitboxBehavior::BlockMouse);
            }
        } else if options.as_ref().is_some_and(|o| o.shield_content) {
            // Nonmodal panels still own presses inside their surface. Insert
            // the hitbox before the panel so its children stay interactive
            // and a scroll can still reach an ancestor.
            window.insert_hitbox(bounds, HitboxBehavior::BlockMouseExceptScroll);
        }
        entry.options.replace(options);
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
        if entry.is_dialog() {
            let back = entry.clone();
            window.on_mouse_event(move |event: &gpui::BackGestureEvent, phase, window, cx| {
                if phase != DispatchPhase::Bubble || window.default_prevented() {
                    return;
                }
                let Some(top) = cx
                    .default_global::<Stack>()
                    .live(back.window)
                    .into_iter()
                    .rfind(|layer| layer.takes_escape(window, cx))
                else {
                    return;
                };
                if !Rc::ptr_eq(&top, &back) {
                    return;
                }
                let handler = back
                    .options
                    .borrow()
                    .as_ref()
                    .and_then(|options| options.scope.as_ref()?.on_back.clone());
                if let Some(handler) = handler {
                    window.prevent_default();
                    cx.stop_propagation();
                    if event.phase == gpui::BackGesturePhase::Committed {
                        handler(window, cx);
                    }
                }
            });
            let release = entry.clone();
            window.on_mouse_event(move |event: &gpui::MouseUpEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture
                    && event.button == gpui::MouseButton::Left
                    && release.pressed_outside.replace(false)
                    && !release.holds(event.position, event.button, cx)
                    && !covered(&release, event.position, event.button, cx)
                {
                    dismiss(
                        &release,
                        LayerDismissReason::OutsidePress,
                        Some(InputEvent::MouseUp(event.clone())),
                        window,
                        cx,
                    );
                }
            });
        }
        window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
            if phase == DispatchPhase::Capture {
                dismiss_on_press(&entry, event, window, cx);
            }
        });
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "platform")))]
mod tests;
