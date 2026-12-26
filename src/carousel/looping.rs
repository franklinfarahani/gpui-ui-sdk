use super::{CarouselAlign, CarouselSlidesPerPage, Page, page_target, physical_groups};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Slide {
    pub(super) start: f32,
    pub(super) size: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Track {
    sizes: Vec<f32>,
    gap: f32,
    start: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct LoopView {
    pub(super) extent: f32,
    pub(super) padding_start: f32,
    pub(super) max: f32,
    pub(super) align: CarouselAlign,
    pub(super) per_page: CarouselSlidesPerPage,
    pub(super) rtl: bool,
}

impl Track {
    pub(super) fn measure(slides: &[Slide], first: usize) -> Option<Self> {
        let lead = slides.get(first)?;
        if slides.len() < 2 {
            return None;
        }
        let next = &slides[(first + 1) % slides.len()];
        let track = Self {
            sizes: slides.iter().map(|slide| slide.size).collect(),
            start: lead.start,
            gap: next.start - lead.start - lead.size,
        };
        track
            .place(first)
            .iter()
            .zip(slides)
            .all(|(placed, slide)| (placed.start - slide.start).abs() < 1.)
            .then_some(track)
    }

    pub(super) fn place(&self, first: usize) -> Vec<Slide> {
        let count = self.sizes.len();
        let mut slides = vec![
            Slide {
                start: 0.,
                size: 0.
            };
            count
        ];
        let mut start = self.start;
        for step in 0..count {
            let index = (first + step) % count;
            let size = self.sizes[index];
            slides[index] = Slide { start, size };
            start += size + self.gap;
        }
        slides
    }

    fn groups(&self, view: LoopView) -> Vec<std::ops::Range<usize>> {
        physical_groups(&self.place(0), view)
    }

    pub(super) fn length(&self) -> f32 {
        self.sizes.iter().map(|size| size + self.gap).sum()
    }

    pub(super) fn fits(&self, view: LoopView) -> bool {
        let groups = self.groups(view);
        if groups.len() < 2 {
            return false;
        }
        let boxes = self.place(0);
        let length = self.length();
        if length <= 0. {
            return false;
        }
        let step = groups
            .iter()
            .enumerate()
            .map(|(index, group)| {
                let next = &groups[(index + 1) % groups.len()];
                (boxes[next.start].start - boxes[group.start].start).rem_euclid(length)
            })
            .fold(0., f32::max);
        view.max >= 2. * step - 1.
    }

    pub(super) fn pages(&self, view: LoopView, first: usize) -> Vec<Page> {
        let boxes = self.place(first);
        self.groups(view)
            .into_iter()
            .map(|range| {
                let target =
                    page_target(&boxes, &range, view.extent, view.align) - view.padding_start;
                (range, target)
            })
            .collect()
    }

    pub(super) fn rotate(
        &self,
        view: LoopView,
        position: f32,
        first: usize,
        to: Option<(usize, f32)>,
        lazy: bool,
    ) -> Option<(usize, f32)> {
        let groups = self.groups(view);
        let now = self.place(first);
        let anchor = now
            .iter()
            .enumerate()
            .filter(|(_, slide)| slide.start <= position + view.padding_start + 0.5)
            .max_by(|(_, a), (_, b)| a.start.total_cmp(&b.start))
            .map_or(first, |(index, _)| index);
        let mut best: Option<(usize, f32, f32)> = None;
        let leaders = std::iter::once(first)
            .filter(|first| groups.iter().any(|range| range.start == *first))
            .chain(
                groups
                    .iter()
                    .map(|range| range.start)
                    .filter(|leader| *leader != first),
            );
        for leader in leaders {
            let boxes = self.place(leader);
            let delta = boxes[anchor].start - now[anchor].start;
            let at = position + delta;
            let mut room = at.min(view.max - at);
            if let Some((page, heading)) = to {
                let target = page_target(&boxes, groups.get(page)?, view.extent, view.align)
                    - view.padding_start;
                if (target - at) * heading < -0.5 {
                    continue;
                }
                room = room.min(target).min(view.max - target);
            }
            if room < -0.5 {
                continue;
            }
            if best.is_none_or(|(_, _, best_room)| room > best_room + 0.5) {
                best = Some((leader, delta, room));
            }
            if lazy && first == leader {
                break;
            }
        }
        best.map(|(leader, delta, _)| (leader, delta))
    }
}
