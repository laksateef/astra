//! The listening statistics page.

use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use astra_core::collection::{now_ms, Listen, COUNTED_AFTER};
use astra_core::library::Track;
use chrono::{Datelike, Days, Local, Months, NaiveDate};
use slint::{ComponentHandle, ModelRc, SharedString, Timer, VecModel};

use super::App;
use crate::art::SMALL;
use crate::shelf::local_time;
use crate::{Bar, Fact, Ranked, Stats};

const RANKED: usize = 10;

fn length(seconds: f64) -> String {
    let minutes = (seconds / 60.0).round() as u64;
    if minutes < 60 { format!("{minutes} min") } else { format!("{} h {:02}", minutes / 60, minutes % 60) }
}

/// First day of each bar of the chart and its label, oldest first.
fn bars(range: i32, today: NaiveDate, first: NaiveDate) -> Vec<(NaiveDate, String)> {
    let month = |back: u32| today.with_day(1).unwrap() - Months::new(back);
    match range {
        0 => (0..7).rev().map(|back| today - Days::new(back)).map(|day| (day, day.format("%a %d").to_string())).collect(),
        1 => (0..30)
            .rev()
            .map(|back| (today - Days::new(back), back))
            .map(|(day, back)| (day, if back % 5 == 0 { day.format("%d %b").to_string() } else { String::new() }))
            .collect(),
        _ => {
            let since = (today.year() - first.year()) * 12 + today.month0() as i32 - first.month0() as i32 + 1;
            let months = if range == 2 { 12 } else { since.clamp(1, 60) as u32 };
            (0..months)
                .rev()
                .map(|back| (month(back), back))
                .map(|(day, back)| {
                    let shown = months <= 12 || back % (months / 10) == 0;
                    (day, if shown { day.format("%b %y").to_string() } else { String::new() })
                })
                .collect()
        }
    }
}

#[derive(Default)]
struct Total {
    seconds: f64,
    plays: u32,
    track: Option<u32>,
}

impl App {
    pub(super) fn connect_stats(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.window.global::<Stats>().on_refresh(move |range, by_time| {
            if let Some(app) = weak.upgrade() {
                app.show_stats(range, by_time);
            }
        });
    }

    fn show_stats(self: &Rc<Self>, range: i32, by_time: bool) {
        let page = self.window.global::<Stats>();
        page.set_range(range);
        page.set_by_time(by_time);

        let mut history = self.collection.borrow().history();
        // The track being heard is only written down once it is over.
        if let Some(path) = self.heard_path.borrow().clone().filter(|_| self.heard_seconds.get() > 0.0) {
            history.push(Listen { at: self.heard_since.get(), path, seconds: self.heard_seconds.get() });
        }
        let day = |ms: u64| local_time(ms).date_naive();
        let today = Local::now().date_naive();
        let bars = bars(range, today, history.first().map_or(today, |listen| day(listen.at)));
        let since = if range == 3 { NaiveDate::MIN } else { bars[0].0 };
        let listens: Vec<(&Listen, NaiveDate)> =
            history.iter().map(|listen| (listen, day(listen.at))).filter(|(_, day)| *day >= since).collect();
        page.set_empty(listens.is_empty());

        let library = self.library.borrow().clone();
        let places: HashMap<&str, u32> =
            library.tracks().iter().enumerate().map(|(id, track)| (track.path.as_str(), id as u32)).collect();
        let mut activity = vec![0.0; bars.len()];
        let [mut tracks, mut artists, mut albums]: [HashMap<&str, Total>; 3] = Default::default();
        let (mut seconds, mut plays) = (0.0, 0);
        for (listen, day) in &listens {
            let bar = bars.partition_point(|(first, _)| first <= day).saturating_sub(1);
            activity[bar] += listen.seconds;
            seconds += listen.seconds;
            let counted = u32::from(listen.seconds >= COUNTED_AFTER);
            plays += counted;
            let id = places.get(listen.path.as_str()).copied();
            let track: Option<&Track> = id.map(|id| &library.tracks()[id as usize]);
            for (totals, key) in [
                (&mut tracks, Some(listen.path.as_str())),
                (&mut artists, track.map(|t| t.artist.as_str())),
                (&mut albums, track.map(|t| t.album_identity_key.as_str())),
            ] {
                let Some(key) = key else { continue };
                let total = totals.entry(key).or_default();
                total.seconds += listen.seconds;
                total.plays += counted;
                total.track = id;
            }
        }
        let mut days: Vec<NaiveDate> = listens.iter().map(|(_, day)| *day).collect();
        days.dedup();

        let fact = |name: &str, value: String| Fact { name: name.into(), value: value.into() };
        page.set_totals(ModelRc::new(VecModel::from(vec![
            fact("Listening time", length(seconds)),
            fact("Plays", plays.to_string()),
            fact("Tracks played", tracks.len().to_string()),
            fact("Active days", days.len().to_string()),
        ])));
        let most = activity.iter().copied().fold(1.0, f64::max);
        let shown: Vec<Bar> = bars
            .iter()
            .zip(&activity)
            .map(|((_, label), seconds)| Bar {
                label: label.as_str().into(),
                share: (seconds / most) as f32,
                value: length(*seconds).into(),
            })
            .collect();
        page.set_activity(ModelRc::new(VecModel::from(shown)));

        let rank = |totals: HashMap<&str, Total>, names: &dyn Fn(&Track) -> (SharedString, SharedString)| {
            let amount = |total: &Total| if by_time { total.seconds } else { f64::from(total.plays) };
            let mut totals: Vec<(&str, Total)> = totals.into_iter().filter(|(_, total)| amount(total) > 0.0).collect();
            totals.sort_by(|a, b| amount(&b.1).total_cmp(&amount(&a.1)).then(b.1.seconds.total_cmp(&a.1.seconds)));
            let best = totals.first().map_or(1.0, |(_, total)| amount(total));
            let weak = Rc::downgrade(self);
            let rows: Vec<Ranked> = totals
                .iter()
                .take(RANKED)
                .map(|(key, total)| {
                    let track = total.track.map(|id| &library.tracks()[id as usize]);
                    // A track that left the library is still known by its file name.
                    let gone = || (key.rsplit(['/', '\\']).next().unwrap_or(key).into(), "No longer in the library".into());
                    let (title, subtitle) = track.map_or_else(gone, names);
                    let weak = weak.clone();
                    let art = self.covers.get(&library, track.and_then(|t| t.artwork_hash.as_ref()), SMALL, move || {
                        let Some(app) = weak.upgrade() else { return };
                        // Once for all the covers that arrive together.
                        if !app.stats_waiting.replace(true) {
                            let weak = Rc::downgrade(&app);
                            Timer::single_shot(Duration::from_millis(80), move || {
                                let Some(app) = weak.upgrade() else { return };
                                app.stats_waiting.set(false);
                                let page = app.window.global::<Stats>();
                                app.show_stats(page.get_range(), page.get_by_time());
                            });
                        }
                    });
                    let value = if by_time { length(total.seconds) } else { total.plays.to_string() };
                    Ranked { title, subtitle, value: value.into(), share: (amount(total) / best) as f32, art }
                })
                .collect();
            ModelRc::new(VecModel::from(rows))
        };
        let text = |text: &str| SharedString::from(text);
        page.set_tracks(rank(tracks, &|t| (text(&t.title), text(&t.artist))));
        page.set_artists(rank(artists, &|t| (text(&t.artist), text(""))));
        page.set_albums(rank(albums, &|t| (text(&t.album), text(t.album_artist.as_ref().unwrap_or(&t.artist)))));
    }

    /// Adds to the time spent on the current track.
    pub(super) fn heard(&self, seconds: f64) {
        // A seek is not listening.
        if (0.0..1.0).contains(&seconds) {
            if self.heard_seconds.get() == 0.0 {
                self.heard_since.set(now_ms());
            }
            self.heard_seconds.set(self.heard_seconds.get() + seconds);
        }
    }

    /// Notes what was heard of the track that is about to change.
    pub(super) fn finish_listening(&self) {
        let seconds = self.heard_seconds.replace(0.0);
        let Some(path) = self.heard_path.take() else { return };
        if let Err(error) = self.collection.borrow_mut().listened(&path, self.heard_since.get(), seconds) {
            eprintln!("[history] {error}");
        }
        if seconds >= COUNTED_AFTER {
            self.collection_changed.set(true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn charts_end_today() {
        let day = |y, m, d| NaiveDate::from_ymd_opt(y, m, d).unwrap();
        let today = day(2026, 3, 31);
        let days = bars(1, today, today);
        assert_eq!((days.len(), days[0].0, days[29].0), (30, day(2026, 3, 2), today));
        let year = bars(2, today, today);
        assert_eq!((year[0].0, year[11].0), (day(2025, 4, 1), day(2026, 3, 1)));
        assert_eq!(bars(3, today, day(2025, 12, 25)).len(), 4);
        assert_eq!(bars(3, today, today).len(), 1);
        assert_eq!(bars(3, today, day(2010, 1, 1)).len(), 60);
    }
}
