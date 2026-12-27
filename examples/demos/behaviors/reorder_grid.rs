// Adapted from UI SDK's reorder-grid example (Apache-2.0).
use super::reorder_preview::{self, QueueKind};
use gpui::{App, IntoElement, Pixels, Point, Window, point, px};

pub(super) const PHOTOS: [&str; 8] = [
    "Dawn", "Dune", "Fern", "Fjord", "Glacier", "Harbor", "Mesa", "Reef",
];

#[derive(Clone, Copy)]
pub(super) struct Grid {
    pub(super) columns: usize,
    pub(super) tile: Point<Pixels>,
    pub(super) gap: Point<Pixels>,
}

impl Grid {
    pub(super) fn album(width: Pixels) -> Self {
        let edge = ((width.min(px(320.)) - px(24.)) / 4.).max(px(0.));
        Self {
            columns: 4,
            tile: point(edge, edge),
            gap: point(px(8.), px(8.)),
        }
    }

    pub(super) fn apps(width: Pixels) -> Self {
        // The container query uses the home screen’s content box.
        let wide = width - px(2. * super::reorder_apps::PADDING) >= px(400.);
        Self {
            columns: if wide { 4 } else { 3 },
            tile: point(px(64.), px(72.)),
            gap: if wide {
                point(px(40.), px(20.))
            } else {
                point(px(16.), px(12.))
            },
        }
    }

    pub(super) fn width(self) -> Pixels {
        self.tile.x * self.columns as f32 + self.gap.x * (self.columns - 1) as f32
    }

    fn origin(self, index: usize) -> Point<Pixels> {
        let pitch = self.tile + self.gap;
        point(
            pitch.x * (index % self.columns) as f32,
            pitch.y * (index / self.columns) as f32,
        )
    }

    pub(super) fn offset(
        self,
        displacement: Point<Pixels>,
        from: usize,
        index: usize,
        count: usize,
        apps: bool,
    ) -> Point<Pixels> {
        let here = self.origin(index);
        let mut offset = displacement + self.origin(from) - here;
        if apps {
            let last = self.origin(count - 1);
            offset.x = offset.x.clamp(-here.x - px(8.), last.x - here.x + px(8.));
            offset.y = offset.y.clamp(-here.y - px(8.), last.y - here.y + px(8.));
        }
        offset
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    reorder_preview::open(QueueKind::Album, window, cx)
}
