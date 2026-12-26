//! Media keys, and the player shown by the desktop, through the MPRIS standard of Linux.

use async_channel::{Receiver, Sender};
use futures_lite::future::{block_on, or};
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

async fn serve(ask: impl Fn(Request) + Clone + 'static, updates: Receiver<Update>) -> mpris_server::zbus::Result<()> {
    let player = Player::builder("astra")
        .identity("Astra")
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

    let follow = async {
        while let Ok(update) = updates.recv().await {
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
