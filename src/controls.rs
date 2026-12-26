//! State and value calculations for native controls.

#[cfg(test)]
/// Policy for opening and closing accordion panels in legacy test fixtures.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AccordionMode {
    /// At most one panel is open. Pressing it again closes it if collapsible.
    Single {
        /// Whether the open panel can be closed by pressing it.
        collapsible: bool,
    },
    /// Panels open and close independently.
    Multiple,
}

#[cfg(test)]
/// Ordered selection of open accordion panel keys in legacy test fixtures.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Accordion<K> {
    mode: AccordionMode,
    open: Vec<K>,
}

#[cfg(test)]
impl<K: PartialEq> Accordion<K> {
    /// Starts with all panels closed.
    #[must_use]
    pub(crate) fn new(mode: AccordionMode) -> Self {
        Self {
            mode,
            open: Vec::new(),
        }
    }

    /// Returns the currently open panels in opening order.
    #[must_use]
    pub(crate) fn open_items(&self) -> &[K] {
        &self.open
    }

    /// Reports whether a panel is open.
    pub(crate) fn is_open(&self, key: &K) -> bool {
        self.open.contains(key)
    }

    /// Replaces the selection. In single mode only the first key counts.
    pub(crate) fn set_open_items(&mut self, keys: impl IntoIterator<Item = K>) {
        self.open.clear();
        for key in keys {
            if !self.open.contains(&key) {
                self.open.push(key);
            }
            if matches!(self.mode, AccordionMode::Single { .. }) {
                break;
            }
        }
    }

    /// Toggles a panel. Returns whether the selection changed.
    pub(crate) fn toggle(&mut self, key: K) -> bool {
        if let Some(index) = self.open.iter().position(|item| *item == key) {
            if self.mode == (AccordionMode::Single { collapsible: false }) {
                return false;
            }
            self.open.remove(index);
        } else {
            if matches!(self.mode, AccordionMode::Single { .. }) {
                self.open.clear();
            }
            self.open.push(key);
        }
        true
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "controls")))]
mod tests {
    use super::*;

    #[test]
    fn accordion_enforces_mode_on_user_toggles() {
        let mut single = Accordion::new(AccordionMode::Single { collapsible: false });
        single.set_open_items(["a", "b"]);
        assert_eq!(single.open_items(), &["a"]);
        assert!(!single.toggle("a"));
        assert!(single.toggle("b"));
        assert_eq!(single.open_items(), &["b"]);
        let mut collapsible = Accordion::new(AccordionMode::Single { collapsible: true });
        assert!(collapsible.toggle("a"));
        assert!(collapsible.toggle("a"));
        assert!(!collapsible.is_open(&"a"));
        let mut multiple = Accordion::new(AccordionMode::Multiple);
        multiple.set_open_items(["a", "b", "a"]);
        assert_eq!(multiple.open_items(), &["a", "b"]);
        assert!(multiple.toggle("a"));
        assert_eq!(multiple.open_items(), &["b"]);
    }
}
