use super::{MeasuredVirtualizer, VirtualAlign, VirtualRow};

fn fixed_rows(
    count: usize,
    estimate: f64,
    viewport: f64,
    overscan: usize,
) -> Option<MeasuredVirtualizer> {
    let mut rows = MeasuredVirtualizer::new(overscan);
    rows.set_viewport(viewport);
    let accepted = rows.set_rows(
        (0..count)
            .map(|key| VirtualRow {
                key: key.to_string().into(),
                estimate,
            })
            .collect(),
    );
    accepted.then_some(rows)
}

fn indices(rows: &MeasuredVirtualizer) -> Vec<usize> {
    rows.items().into_iter().map(|row| row.index).collect()
}

#[test]
fn fixed_rows_render_with_overscan_and_scroll_alignment() {
    let mut rows = fixed_rows(100, 10.0, 20.0, 2).unwrap();
    assert_eq!(indices(&rows), (0..4).collect::<Vec<_>>());
    rows.set_offset(25.0);
    assert_eq!(rows.offset(), 25.);
    assert_eq!(indices(&rows), (0..7).collect::<Vec<_>>());
    assert_eq!(rows.items()[4].start, 40.0);
    assert!(rows.scroll_to_row(4, VirtualAlign::Auto));
    assert_eq!(rows.offset(), 30.0);
    assert!(!rows.scroll_to_row(4, VirtualAlign::Auto));
    assert!(rows.scroll_to_row(4, VirtualAlign::Center));
    assert_eq!(rows.offset(), 35.0);
    assert!(rows.scroll_to_row(99, VirtualAlign::Start));
    assert_eq!(rows.offset(), 980.0);
    assert_eq!(indices(&rows), (96..100).collect::<Vec<_>>());
    rows.set_viewport(35.0);
    assert_eq!(rows.offset(), 965.0);
    assert!(!rows.scroll_to_row(100, VirtualAlign::End));
}

#[test]
fn auto_scroll_checks_the_start_before_the_end_for_tall_rows() {
    let mut rows = fixed_rows(4, 40., 20., 0).unwrap();
    assert!(rows.scroll_to_row(1, VirtualAlign::Auto));
    assert_eq!(rows.offset(), 60.);
    rows.set_offset(50.);
    assert!(rows.scroll_to_row(1, VirtualAlign::Auto));
    assert_eq!(rows.offset(), 40.);
    assert!(rows.scroll_to_row(1, VirtualAlign::Auto));
    assert_eq!(rows.offset(), 60.);
    rows.set_offset(110.);
    assert!(rows.scroll_to_row(1, VirtualAlign::Auto));
    assert_eq!(rows.offset(), 40.);
}

#[test]
fn virtualizer_handles_empty_and_zero_sized_viewports() {
    let empty = fixed_rows(0, 10.0, 20.0, usize::MAX).unwrap();
    assert_eq!(indices(&empty), (0..0).collect::<Vec<_>>());
    let mut hidden = fixed_rows(3, 10.0, 0.0, 0).unwrap();
    assert_eq!(indices(&hidden), (0..1).collect::<Vec<_>>());
    hidden.set_offset(30.0);
    assert_eq!(hidden.offset(), 30.);
    assert_eq!(indices(&hidden), (2..3).collect::<Vec<_>>());
    hidden.set_offset(f64::NAN);
    assert_eq!(hidden.offset(), 30.);
    assert!(fixed_rows(2, f64::MAX, 0.0, 0).is_none());
}
