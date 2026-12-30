//! Connect a controlling AccessKit node to its mounted target.

use gpui::{
    AnyElement, App, Element, ElementId, GlobalElementId, IntoElement, Window,
    accesskit::{Node, NodeId},
};
use std::{
    cell::Cell,
    hash::{Hash, Hasher},
    rc::Rc,
};

// GPUI 0.3 uses the same path hash for GlobalElementId::hash and its private
// accesskit_node_id(). Accept exactly that single u64. Mounted tests check
// the result against the actual tree, including deferred popup layers.
#[derive(Default)]
struct PathHash {
    id: Option<NodeId>,
    invalid: bool,
}

impl Hasher for PathHash {
    fn write(&mut self, _: &[u8]) {
        self.invalid = true;
    }

    fn write_u64(&mut self, value: u64) {
        self.invalid |= self.id.replace(NodeId(value)).is_some();
    }

    fn finish(&self) -> u64 {
        self.id.map_or(0, |id| id.0)
    }
}

/// A control and its target can be siblings in either order. Publish during
/// layout, before GPUI asks for the trigger's metadata during prepaint.
#[derive(Clone, Debug, Default)]
pub(crate) struct ControlTarget(Rc<Cell<Option<NodeId>>>);

impl ControlTarget {
    pub(crate) fn register(&self, id: &GlobalElementId, window: &mut Window, cx: &mut App) {
        if !window.is_a11y_active() {
            return;
        }
        let mut hash = PathHash::default();
        id.hash(&mut hash);
        if !hash.invalid && self.0.replace(hash.id).is_none() {
            // A controller can outlive its panel. Never reuse an earlier
            // layout's node when the panel is no longer mounted.
            let slot = self.0.clone();
            cx.defer(move |_| slot.set(None));
        }
    }

    pub(crate) fn register_path(
        &self,
        parent: Option<ElementId>,
        id: ElementId,
        window: &mut Window,
        cx: &mut App,
    ) {
        if window.is_a11y_active() {
            let register = |window: &mut Window| {
                window.with_global_id(id, |id, window| self.register(id, window, cx))
            };
            match parent {
                Some(parent) => window.with_id(parent, register),
                None => register(window),
            }
        }
    }

    pub(crate) fn link(&self, node: &mut Node) {
        if let Some(id) = self.0.get() {
            node.push_controlled(id);
            #[cfg(test)]
            LINKS.with_borrow_mut(|links| {
                if let Some(links) = links {
                    links.extend_from_slice(node.controls());
                }
            });
        }
    }

    pub(crate) fn wrap(&self, element: impl Element + 'static) -> AnyElement {
        let id = element.id().expect("controlled element needs an ID");
        self.wrap_at(None, id, element)
    }

    pub(crate) fn wrap_at(
        &self,
        parent: Option<ElementId>,
        id: ElementId,
        element: impl IntoElement,
    ) -> AnyElement {
        Target {
            target: self.clone(),
            parent,
            id,
            element: element.into_any_element(),
        }
        .into_any_element()
    }
}

// RenderOnce adds the component name to the ID path. This adapter must
// preserve the path, particularly when a menu layer outlives its panel.
struct Target {
    target: ControlTarget,
    parent: Option<ElementId>,
    id: ElementId,
    element: AnyElement,
}

impl Element for Target {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }
    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (gpui::LayoutId, ()) {
        self.target
            .register_path(self.parent.clone(), self.id.clone(), window, cx);
        (self.element.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        _: gpui::Bounds<gpui::Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.element.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        _: gpui::Bounds<gpui::Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.element.paint(window, cx);
    }
}

#[cfg(test)]
thread_local! {
    static LINKS: std::cell::RefCell<Option<Vec<NodeId>>> = const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
pub(crate) fn assert_link(cx: &mut gpui::VisualTestContext, role: Option<&str>) {
    cx.update(|window, app| {
        LINKS.set(Some(Vec::new()));
        window.refresh();
        window.draw(app).clear(app);
        let links = LINKS.take().unwrap();
        let Some(role) = role else {
            assert!(links.is_empty(), "unexpected Controls targets {links:?}");
            return;
        };
        let [target] = links.as_slice() else {
            panic!("expected one Controls target, got {links:?}");
        };
        let tree: serde_json::Value =
            serde_json::from_str(&window.debug_a11y_tree_json().unwrap()).unwrap();
        let id = target.0.to_string();
        let node = tree["nodes"]
            .as_object()
            .unwrap()
            .values()
            .find(|node| node["accesskit_id"] == id)
            .unwrap_or_else(|| panic!("Controls target {id} is missing from {tree}"));
        assert_eq!(node["aria"]["role"], role);
    });
}
