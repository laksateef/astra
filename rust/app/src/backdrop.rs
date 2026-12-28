//! Covers blurred behind a whole area. The software renderer cannot blur, so the picture is
//! made here, small: once blurred, it has no detail that a larger one would show.

use slint::{Image, Rgba8Pixel, SharedPixelBuffer};

/// How small the picture is made compared with where it goes.
const SHRINK: f32 = 4.0;

pub enum Style {
    /// Behind the name of an opened album or artist: the color washed into the page, more and
    /// more towards the bottom.
    Hero { page: [u8; 3] },
    /// Behind the full screen and the mini player, with a touch of the accent.
    Stage { accent: [u8; 3] },
}

fn mix(from: f32, to: f32, share: f32) -> f32 {
    from + (to - from) * share
}

/// One pass of a box blur along rows of `width`, which it turns into columns.
fn blur_rows(from: &[[f32; 3]], to: &mut [[f32; 3]], width: usize, radius: usize) {
    let height = from.len() / width;
    for y in 0..height {
        let row = &from[y * width..(y + 1) * width];
        let at = |x: isize| row[x.clamp(0, width as isize - 1) as usize];
        let reach = radius as isize;
        let mut sum = [0.0f32; 3];
        for x in -reach..=reach {
            (0..3).for_each(|c| sum[c] += at(x)[c]);
        }
        for x in 0..width {
            to[x * height + y] = sum.map(|s| s / (2 * radius + 1) as f32);
            let (leaving, coming) = (at(x as isize - reach), at(x as isize + reach + 1));
            (0..3).for_each(|c| sum[c] += coming[c] - leaving[c]);
        }
    }
}

/// `cover` filling an area of `width` by `height`, blurred as by CSS with `blur` pixels.
pub fn paint(cover: &Image, width: f32, height: f32, style: Style) -> Image {
    let Some(cover) = cover.to_rgba8().filter(|c| c.width() > 8 && c.height() > 8) else { return Image::default() };
    if width < 1.0 || height < 1.0 {
        return Image::default();
    }
    let (w, h) = ((width / SHRINK).ceil().max(2.0) as usize, (height / SHRINK).ceil().max(2.0) as usize);
    let (blur, saturation, opacity) = match style {
        Style::Hero { .. } => (26.0, 1.4, 0.5),
        Style::Stage { .. } => (46.0, 1.35, 0.92),
    };
    // Without the rounded corners of the cover.
    let (side, edge) = (cover.width() as f32, cover.width() as f32 * 0.1);
    let used = side - 2.0 * edge;
    let size = w.max(h) as f32 * 1.1;
    let pixels = cover.as_slice();
    let sample = |x: f32, y: f32| {
        let (x, y) = (x.clamp(0.0, side - 1.001), y.clamp(0.0, side - 1.001));
        let (left, top, fx, fy) = (x as usize, y as usize, x.fract(), y.fract());
        let get = |dx: usize, dy: usize| {
            let p = pixels[(top + dy) * side as usize + left + dx];
            [f32::from(p.r), f32::from(p.g), f32::from(p.b)]
        };
        let (a, b, c, d) = (get(0, 0), get(1, 0), get(0, 1), get(1, 1));
        [0, 1, 2].map(|i| mix(mix(a[i], b[i], fx), mix(c[i], d[i], fx), fy))
    };
    let mut canvas: Vec<[f32; 3]> = (0..w * h)
        .map(|i| {
            let at = |place: usize, length: usize| {
                edge + used * ((place as f32 + 0.5 - length as f32 / 2.0) / size + 0.5)
            };
            sample(at(i % w, w), at(i / w, h))
        })
        .collect();
    let radius = (blur / SHRINK).round() as usize;
    let mut turned = canvas.clone();
    for _ in 0..3 {
        blur_rows(&canvas, &mut turned, w, radius);
        blur_rows(&turned, &mut canvas, h, radius);
    }

    let mut out = SharedPixelBuffer::<Rgba8Pixel>::new(w as u32, h as u32);
    for (i, (from, to)) in canvas.iter().zip(out.make_mut_slice()).enumerate() {
        let (x, y) = ((i % w) as f32 / (w - 1) as f32, (i / w) as f32 / (h - 1) as f32);
        let grey = 0.2126 * from[0] + 0.7152 * from[1] + 0.0722 * from[2];
        let mut color = from.map(|c| (grey + (c - grey) * saturation).clamp(0.0, 255.0));
        match style {
            Style::Hero { page } => {
                // Down the height, then across.
                let down = if y < 0.55 { mix(0.44, 0.76, y / 0.55) } else { mix(0.76, 0.96, (y - 0.55) / 0.45) };
                let across = mix(0.45, 0.6, x);
                let veil = 1.0 - (1.0 - down) * (1.0 - across * 0.6);
                color = [0, 1, 2].map(|c| mix(mix(f32::from(page[c]), color[c], opacity), f32::from(page[c]), veil));
            }
            Style::Stage { accent } => {
                let near = |cx: f32, cy: f32| (1.0 - (x - cx).hypot(y - cy) / 0.75).max(0.0);
                let wash = 0.28 * near(0.75, 0.0) + 0.2 * near(0.15, 1.0);
                let shade = mix(0.42, 0.66, y) + 0.08 * (1.0 - x);
                color = [0, 1, 2].map(|c| mix(color[c] * opacity, f32::from(accent[c]), wash) * (1.0 - shade));
            }
        }
        // A little noise hides the steps between two close colors.
        let grain = ((i.wrapping_mul(2654435761) >> 8) % 256) as f32 / 256.0 - 0.5;
        let byte = |c: f32| (c + grain).round().clamp(0.0, 255.0) as u8;
        *to = Rgba8Pixel { r: byte(color[0]), g: byte(color[1]), b: byte(color[2]), a: 255 };
    }
    Image::from_rgba8_premultiplied(out)
}
