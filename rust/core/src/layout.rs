//! Speakers: which channels a track has, and how they go to those that are there.
//!
//! Inside Astra, channels are in WAVE order. Six are front left and right, center, bass, rear
//! left and right; eight add the sides.

const HALF_POWER: f32 = std::f32::consts::FRAC_1_SQRT_2;

pub const MOST: usize = 8;

/// Where each channel goes in a frame sent to the device. ALSA puts the rear before the center.
pub const ORDER: [usize; MOST] =
    if cfg!(target_os = "linux") { [0, 1, 4, 5, 2, 3, 6, 7] } else { [0, 1, 2, 3, 4, 5, 6, 7] };

/// The channels to play a track with: 2, 6 or 8.
pub fn width(channels: usize, speakers: usize) -> usize {
    match channels {
        7..=MOST if speakers >= 8 => 8,
        3..=MOST if speakers >= 6 => 6,
        _ => 2,
    }
}

/// Puts a frame of a track in a frame of 2, 6 or 8 channels.
pub fn place(frame: &[f32], width: usize, out: &mut Vec<f32>) {
    if frame.len() == width {
        out.extend_from_slice(frame);
        return;
    }
    match (width, frame) {
        (8, &[l, r, c, bass, back, sl, sr]) => out.extend([l, r, c, bass, back * HALF_POWER, back * HALF_POWER, sl, sr]),
        (6, &[l, r, c, bass, back, sl, sr]) => out.extend([l, r, c, bass, sl + back * HALF_POWER, sr + back * HALF_POWER]),
        (6, &[l, r, c, bass, bl, br, sl, sr]) => out.extend([l, r, c, bass, (bl + sl) * HALF_POWER, (br + sr) * HALF_POWER]),
        (6 | 8, _) if (3..=6).contains(&frame.len()) => {
            out.extend(filled(frame));
            out.extend(std::iter::repeat_n(0.0, width - 6));
        }
        _ => {
            out.extend(to_stereo(frame));
            out.extend(std::iter::repeat_n(0.0, width - 2));
        }
    }
}

/// The six channels of a track that has three to six.
fn filled(frame: &[f32]) -> [f32; 6] {
    match *frame {
        [l, r, c] => [l, r, c, 0.0, 0.0, 0.0],
        [l, r, bl, br] => [l, r, 0.0, 0.0, bl, br],
        [l, r, c, bl, br] => [l, r, c, 0.0, bl, br],
        [l, r, c, bass, bl, br] => [l, r, c, bass, bl, br],
        _ => [0.0; 6],
    }
}

/// Mono is doubled; more channels are folded down without the bass one, and scaled so
/// full-scale input cannot clip.
pub fn to_stereo(frame: &[f32]) -> [f32; 2] {
    match frame {
        [] => [0.0, 0.0],
        [mono] => [*mono, *mono],
        [l, r] => [*l, *r],
        [_, _, _] | [_, _, _, _] | [_, _, _, _, _] => to_stereo(&filled(frame)),
        [l, r, c, _bass, surround @ ..] => {
            let pairs = surround.chunks_exact(2);
            let scale = 1.0 / (1.0 + HALF_POWER * (1.0 + pairs.len() as f32));
            let (sl, sr) = pairs.fold((0.0, 0.0), |(a, b), pair| (a + pair[0], b + pair[1]));
            [(l + HALF_POWER * (c + sl)) * scale, (r + HALF_POWER * (c + sr)) * scale]
        }
    }
}

/// The speakers of the output that the sound server uses now. The devices it offers to ALSA
/// accept any number of channels, whatever is behind them.
#[cfg(target_os = "linux")]
pub fn of_the_server() -> Option<usize> {
    use pulseaudio::protocol::ChannelPosition;
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let found = futures_lite::future::block_on(async {
            let client = pulseaudio::Client::from_env(c"Astra lite").ok()?;
            let name = client.server_info().await.ok()?.default_sink_name?;
            let map = client.sink_info_by_name(name).await.ok()?.channel_map;
            let places: Vec<_> = map.into_iter().collect();
            let around = [ChannelPosition::RearLeft, ChannelPosition::SideLeft];
            // The server moves the sound of missing speakers to the others.
            Some(if places.iter().any(|place| around.contains(place)) { places.len().max(6) } else { 2 })
        });
        sender.send(found).ok();
    });
    receiver.recv_timeout(std::time::Duration::from_millis(500)).ok()?
}

#[cfg(not(target_os = "linux"))]
pub fn of_the_server() -> Option<usize> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn placed(frame: &[f32], width: usize) -> Vec<f32> {
        let mut out = Vec::new();
        place(frame, width, &mut out);
        assert_eq!(out.len(), width);
        out
    }

    #[test]
    fn uses_the_speakers_that_are_there() {
        assert_eq!((width(1, 8), width(2, 8), width(6, 2), width(6, 5)), (2, 2, 2, 2));
        assert_eq!((width(4, 6), width(6, 6), width(6, 8), width(8, 6), width(8, 8)), (6, 6, 6, 6, 8));
        assert_eq!(width(16, 8), 2);
    }

    #[test]
    fn every_channel_goes_to_its_speaker() {
        let surround = [0.1, 0.2, 0.3, 0.4, 0.5, 0.6];
        assert_eq!(placed(&surround, 6), surround);
        assert_eq!(placed(&[0.1, 0.2, 0.3, 0.5, 0.6], 6), [0.1, 0.2, 0.3, 0.0, 0.5, 0.6]);
        assert_eq!(placed(&[0.1, 0.2, 0.5, 0.6], 6), [0.1, 0.2, 0.0, 0.0, 0.5, 0.6]);
        assert_eq!(placed(&[0.5; 7], 8)[4], 0.5 * HALF_POWER);
        assert_eq!(placed(&[0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.5, 0.0], 6)[4], 0.5 * HALF_POWER);
    }

    #[test]
    fn surround_fold_down_never_clips() {
        assert_eq!(to_stereo(&[0.25]), [0.25, 0.25]);
        for channels in 3..=8 {
            assert!(to_stereo(&vec![1.0; channels]).iter().all(|x| *x <= 1.0 + 1e-6), "{channels}");
        }
        assert!((to_stereo(&[1.0; 6])[0] - 1.0).abs() < 1e-6);
        assert!((to_stereo(&[1.0; 8])[1] - 1.0).abs() < 1e-6);
        assert!(to_stereo(&[0.0, 0.0, 0.5, 0.0, 0.0])[0] > 0.1, "the center is heard");
    }
}
