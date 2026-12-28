use crate::{Playlist, Track};
use chrono::{Datelike, Local, NaiveDate};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, VecDeque};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Preferences {
    pub tracks: BTreeMap<u64, String>,
    pub artists: BTreeMap<u64, String>,
    pub names: BTreeMap<String, String>,
    pub orders: BTreeMap<u64, Vec<u64>>,
}
impl Preferences {
    pub fn allows(&self, t: &Track) -> bool {
        !self.tracks.contains_key(&t.id) && !self.blocks_artist(t.artist_id, &t.artist)
    }
    pub fn blocks_artist(&self, id: Option<u64>, name: &str) -> bool {
        id.is_some_and(|id| self.artists.contains_key(&id))
            || !self.names.is_empty() && self.names.contains_key(&name.trim().to_lowercase())
    }
    pub fn apply_order(&self, playlist: &mut Playlist) {
        let Some(order) = self.orders.get(&playlist.id) else {
            return;
        };
        // Keep duplicate occurrences, append new tracks in server order.
        let mut ranks = HashMap::<u64, VecDeque<usize>>::new();
        for (i, &id) in order.iter().enumerate() {
            ranks.entry(id).or_default().push_back(i);
        }
        let mut items: Vec<_> = playlist
            .tracks
            .drain(..)
            .map(|t| {
                (
                    ranks
                        .get_mut(&t.id)
                        .and_then(|v| v.pop_front())
                        .unwrap_or(usize::MAX),
                    t,
                )
            })
            .collect();
        items.sort_by_key(|x| x.0);
        playlist.tracks.extend(items.into_iter().map(|x| x.1));
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Period {
    #[default]
    Day,
    Week,
    Month,
    Year,
    Report(i32),
}
pub fn current_year() -> i32 {
    Local::now().year()
}
pub fn today() -> i32 {
    Local::now().date_naive().num_days_from_ce()
}
impl Period {
    pub fn bounds(self, day: NaiveDate) -> (i32, i32) {
        let first = match self {
            Self::Day => day,
            Self::Week => day - chrono::Days::new(day.weekday().num_days_from_monday() as u64),
            Self::Month => day.with_day(1).unwrap(),
            Self::Year => day.with_ordinal(1).unwrap(),
            Self::Report(y) => NaiveDate::from_ymd_opt(y, 1, 1).unwrap_or(day),
        };
        let last = if matches!(self, Self::Report(_)) {
            first.with_month(12).unwrap().with_day(31).unwrap()
        } else {
            day
        };
        (first.num_days_from_ce(), last.num_days_from_ce())
    }
}

#[derive(Default, Debug, Clone, Serialize, Deserialize)]
pub struct Listening {
    pub title: String,
    pub artist: String,
    pub ms: u64,
    pub plays: u64,
}
#[derive(Default, Debug, Clone)]
pub struct Report {
    pub ms: u64,
    pub plays: u64,
    pub unique: usize,
    pub days: usize,
    pub best_day: String,
    pub months: [u64; 12],
    pub tracks: Vec<(String, u64)>,
    pub artists: Vec<(String, u64)>,
}
impl Report {
    pub(crate) fn build(records: impl Iterator<Item = (i32, u64, Listening)>) -> Self {
        let mut out = Self::default();
        let mut tracks = HashMap::new();
        let mut artists = HashMap::new();
        let mut days = BTreeMap::new();
        for (day, id, item) in records {
            let Some(date) = NaiveDate::from_num_days_from_ce_opt(day) else {
                continue;
            };
            out.ms += item.ms;
            out.plays += item.plays;
            out.months[date.month0() as usize] += item.ms;
            *days.entry(date).or_insert(0u64) += item.ms;
            tracks
                .entry(id)
                .or_insert_with(|| (format!("{} · {}", item.title, item.artist), 0u64))
                .1 += item.ms;
            *artists.entry(item.artist).or_insert(0u64) += item.ms;
        }
        out.days = days.len();
        if let Some((date, _)) = days.into_iter().max_by_key(|i| i.1) {
            out.best_day = date.format("%d.%m.%Y").to_string();
        }
        out.unique = tracks.len();
        out.tracks = tracks.into_values().collect();
        out.artists = artists.into_iter().collect();
        for list in [&mut out.tracks, &mut out.artists] {
            list.sort_unstable_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
            list.truncate(10);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn periods_are_calendar_based() {
        let date = |y, m, d| NaiveDate::from_ymd_opt(y, m, d).unwrap();
        let day = date(2025, 1, 1);
        assert_eq!(
            Period::Week.bounds(day).0,
            date(2024, 12, 30).num_days_from_ce()
        );
        assert_eq!(Period::Month.bounds(day), Period::Day.bounds(day));
        let (a, b) = Period::Report(2024).bounds(day);
        assert_eq!(b - a + 1, 366);
    }
}
