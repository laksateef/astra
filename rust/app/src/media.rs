//! Media keys, and the player shown by the desktop, through the MPRIS standard of Linux.

use std::collections::HashMap;

use async_channel::{Receiver, Sender};
use futures_lite::future::{block_on, or};
use mpris_server::zbus::{self, zvariant::Value, Connection};
use mpris_server::{Metadata, PlaybackStatus, Player, Time};

pub enum Request {
    Toggle,
    Play,
    Pause,
    Next,
    Previous,
    /// Relative, in seconds.
    Move(f64),
    /// Absolute, in seconds.
    Seek(f64),
}

pub enum Update {
    /// Nothing is loaded when `None`.
    Track(Option<Track>),
    Playing(bool),
    Position(f64),
}

pub struct Track {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration: f64,
    pub cover: Option<String>,
}

#[derive(Clone)]
pub struct Media(Sender<Update>);

impl Media {
    pub fn start(ask: impl Fn(Request) + Clone + 'static + Send) -> Self {
        let (sender, updates) = async_channel::unbounded();
        std::thread::spawn(move || {
            if let Err(error) = block_on(serve(ask, updates)) {
                eprintln!("[media keys] {error}");
            }
        });
        Self(sender)
    }

    pub fn send(&self, update: Update) {
        self.0.try_send(update).ok();
    }
}

fn time(seconds: f64) -> Time {
    Time::from_micros((seconds * 1e6) as i64)
}

fn seconds(time: Time) -> f64 {
    time.as_micros() as f64 / 1e6
}

/// The filling of the taskbar button, like a copy in progress. KDE empties it by itself when
/// Astra closes.
#[derive(Default)]
struct Filling {
    /// False until something plays: a queue found again at launch is not being listened to.
    heard: bool,
    duration: f64,
    position: f64,
    sent: Option<i32>,
}

impl Filling {
    fn follow(&mut self, update: &Update) {
        match update {
            Update::Track(track) => {
                self.duration = track.as_ref().map_or(0.0, |track| track.duration);
                self.heard &= track.is_some();
            }
            Update::Playing(playing) => self.heard |= playing,
            Update::Position(position) => self.position = *position,
        }
    }

    /// Nothing is shown when `None`.
    fn percent(&self) -> Option<i32> {
        (self.heard && self.duration > 0.0).then(|| (self.position / self.duration * 100.0).round().clamp(0.0, 100.0) as i32)
    }

    /// The position comes ten times a second: only a new percent is worth a message.
    async fn show(&mut self, connection: &Connection) -> zbus::Result<()> {
        let percent = self.percent();
        if percent == self.sent {
            return Ok(());
        }
        self.sent = percent;
        let entry = format!("application://{}.desktop", crate::launcher::ID);
        let progress = f64::from(percent.unwrap_or(0)) / 100.0;
        let state = HashMap::from([("progress-visible", Value::from(percent.is_some())), ("progress", Value::from(progress))]);
        let path = "/io/github/laksateef/astra";
        connection.emit_signal(None::<&str>, path, "com.canonical.Unity.LauncherEntry", "Update", &(entry, state)).await
    }
}

async fn serve(ask: impl Fn(Request) + Clone + 'static, updates: Receiver<Update>) -> zbus::Result<()> {
    let player = Player::builder("astra")
        .identity("Astra lite")
        .desktop_entry(crate::launcher::ID)
        .can_play(true)
        .can_pause(true)
        .can_go_next(true)
        .can_go_previous(true)
        .can_seek(true)
        .build()
        .await?;
    macro_rules! forward {
        ($connect:ident, $request:expr) => {{
            let ask = ask.clone();
            player.$connect(move |_| ask($request));
        }};
    }
    forward!(connect_play_pause, Request::Toggle);
    forward!(connect_play, Request::Play);
    forward!(connect_pause, Request::Pause);
    forward!(connect_stop, Request::Pause);
    forward!(connect_next, Request::Next);
    forward!(connect_previous, Request::Previous);
    let moved = ask.clone();
    player.connect_seek(move |_, offset| moved(Request::Move(seconds(offset))));
    player.connect_set_position(move |_, _, position| ask(Request::Seek(seconds(position))));

    // The player keeps its own connection to itself.
    let connection = Connection::session().await?;
    let mut filling = Filling::default();
    let follow = async {
        while let Ok(update) = updates.recv().await {
            filling.follow(&update);
            filling.show(&connection).await?;
            match update {
                Update::Track(None) => player.set_metadata(Metadata::new()).await?,
                Update::Track(Some(track)) => {
                    let mut metadata = Metadata::builder()
                        .title(track.title)
                        .artist([track.artist])
                        .album(track.album)
                        .length(time(track.duration));
                    if let Some(cover) = track.cover {
                        metadata = metadata.art_url(cover);
                    }
                    player.set_metadata(metadata.build()).await?;
                }
                Update::Playing(playing) => {
                    let status = if playing { PlaybackStatus::Playing } else { PlaybackStatus::Paused };
                    player.set_playback_status(status).await?;
                }
                Update::Position(position) => player.set_position(time(position)),
            }
        }
        Ok(())
    };
    or(follow, async {
        player.run().await;
        Ok(())
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_button_fills_once_something_plays() {
        let track = |duration| {
            let (title, artist, album) = Default::default();
            Update::Track(Some(Track { title, artist, album, duration, cover: None }))
        };
        let mut filling = Filling::default();
        let mut after = |update| {
            filling.follow(&update);
            filling.percent()
        };
        assert_eq!(after(track(200.0)), None);
        assert_eq!(after(Update::Position(50.0)), None);
        assert_eq!(after(Update::Playing(true)), Some(25));
        assert_eq!(after(Update::Playing(false)), Some(25));
        assert_eq!(after(Update::Position(201.0)), Some(100));
        assert_eq!(after(track(0.0)), None);
        assert_eq!(after(Update::Track(None)), None);
        assert_eq!(after(track(402.0)), None);
    }
}
