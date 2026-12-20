//! Typed list snapshots from `foundation/kernel/controlled-lists.ts`.
//!
//! Use `create_list_snapshots(ListSnapshotKind::Data, |items: &Vec<i32>| items.clone())`
//! to retain a stable slice across handovers. Rust renderers supply an accessor
//! for each list and project nested mutable fields into owned values.

use std::rc::{Rc, Weak};

/// How to compare a list handed over by the parent.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ListSnapshotKind {
    /// Reuse the snapshot when the controlled values compare equal.
    Controlled,
    /// Also compare the identity of the source list.
    Data,
}

/// Creates a snapshot reader for one option list.
///
/// Call the reader when the renderer hands over the list. Use an owned
/// projection of the fields the component consumes so interior mutation
/// cannot also change the previous snapshot. Equal snapshots reuse their
/// allocation. A replacement data source always receives a fresh snapshot.
#[doc(alias = "createListSnapshots")]
pub fn create_list_snapshots<Source, Item>(
    kind: ListSnapshotKind,
    read: impl Fn(&Source) -> Vec<Item>,
) -> impl FnMut(&Rc<Source>) -> Rc<[Item]>
where
    Source: ?Sized,
    Item: PartialEq,
{
    let mut previous: Option<(Weak<Source>, Rc<[Item]>)> = None;
    move |source| {
        let items = read(source);
        let identity = Rc::downgrade(source);
        if let Some((last_source, last_items)) = &previous
            && (kind == ListSnapshotKind::Controlled || last_source.ptr_eq(&identity))
            && last_items.as_ref() == items.as_slice()
        {
            return last_items.clone();
        }
        let snapshot: Rc<[Item]> = items.into();
        previous = Some((identity, snapshot.clone()));
        snapshot
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "kernel")))]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn a_data_list_changed_in_place_reaches_the_instance_as_a_new_list() {
        let items = Rc::new(vec![("a", Cell::new(false)), ("b", Cell::new(false))]);
        let mut snapshot = create_list_snapshots(ListSnapshotKind::Data, |items: &Vec<_>| {
            items
                .iter()
                .map(|(id, disabled): &(&str, Cell<bool>)| (*id, disabled.get()))
                .collect()
        });
        let before = snapshot(&items);
        items[1].1.set(true);
        let after = snapshot(&items);
        assert!(!Rc::ptr_eq(&before, &after));
        assert_eq!(before[1], ("b", false));
        assert_eq!(after[1], ("b", true));
    }

    #[test]
    fn a_data_list_handed_over_with_nothing_changed_in_it_keeps_its_identity() {
        let items = Rc::new(vec![1, 2]);
        let mut snapshot = create_list_snapshots(ListSnapshotKind::Data, Vec::clone);
        let before = snapshot(&items);
        assert!(Rc::ptr_eq(&before, &snapshot(&items)));
        assert!(!Rc::ptr_eq(&before, &snapshot(&Rc::new(vec![1, 2]))));
    }

    #[test]
    fn equal_controlled_values_reuse_the_snapshot_across_source_replacements() {
        let mut snapshot = create_list_snapshots(ListSnapshotKind::Controlled, Vec::clone);
        let before = snapshot(&Rc::new(vec![1, 2]));
        assert!(Rc::ptr_eq(&before, &snapshot(&Rc::new(vec![1, 2]))));
        assert!(!Rc::ptr_eq(&before, &snapshot(&Rc::new(vec![2, 1]))));
    }
}
