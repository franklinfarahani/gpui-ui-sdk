use super::{DateInputGranularity, HourCycle};
use serde::Deserialize;
use std::{collections::HashMap, sync::OnceLock};

type Pattern = Vec<(i8, Option<String>)>;

#[derive(Debug, Deserialize)]
pub(super) struct Locale(u8, [String; 2], [String; 7], [usize; 13]);

#[derive(Deserialize)]
struct Data {
    patterns: Vec<Pattern>,
    locales: HashMap<String, Locale>,
}

fn data() -> &'static Data {
    static DATA: OnceLock<Data> = OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_str(include_str!("periods.json"))
            .expect("generated date-input locale data")
    })
}

pub(super) fn lookup(tag: &str) -> &'static Locale {
    let data = data();
    let tag = tag.to_ascii_lowercase();
    let mut base = tag.split("-u-").next().unwrap_or(&tag);
    loop {
        if let Some(found) = data.locales.get(base) {
            return found;
        }
        let Some((prefix, _)) = base.rsplit_once('-') else {
            return &data.locales["en"];
        };
        base = prefix;
    }
}

impl Locale {
    pub(super) fn cycle(&self, tag: &str) -> HourCycle {
        let tag = tag.to_ascii_lowercase();
        if let Some((_, extensions)) = tag.split_once("-u-") {
            if extensions.contains("hc-h11") || extensions.contains("hc-h12") {
                return HourCycle::H12;
            }
            if extensions.contains("hc-h23") || extensions.contains("hc-h24") {
                return HourCycle::H24;
            }
        }
        if self.0 == 12 {
            HourCycle::H12
        } else {
            HourCycle::H24
        }
    }

    pub(super) fn period(&self, index: usize) -> &str {
        &self.1[index]
    }
    pub(super) fn label(&self, index: usize) -> &str {
        &self.2[index]
    }

    pub(super) fn pattern(
        &self,
        date: bool,
        precision: DateInputGranularity,
        cycle: HourCycle,
    ) -> &'static Pattern {
        let twelve = usize::from(cycle == HourCycle::H12);
        let index = match (date, precision) {
            (true, DateInputGranularity::Day) => 6,
            (true, _) => 7 + (precision as usize - 1) * 2 + twelve,
            (false, DateInputGranularity::Day) => 2 + twelve,
            (false, _) => (precision as usize - 1) * 2 + twelve,
        };
        &data().patterns[self.3[index]]
    }
}
