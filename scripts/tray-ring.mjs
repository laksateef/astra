// The picture shown in the notification area: a ring that fills clockwise from
// the top, with the percentage in the middle. No I/O here, so it can be tested
// without a desktop.

/** Sizes offered to the panel, which picks the closest one and rescales it,
 *  blurring the digits, when none is exact. 23 is a 22 pixel icon at 105 %. */
export const RING_SIZES = [22, 23, 24, 32, 44, 48, 64];

// The number sits on its own dark disc, so it reads the same on light and dark
// panels. The ring uses mid tones for the same reason.
const FILL = [18, 165, 148, 1];
const TRACK = [128, 134, 142, 0.45];
const DISC = [24, 30, 34, 1];
const DIGIT = [255, 255, 255, 1];

/** Samples per pixel side, to smooth the edges. */
const SAMPLES = 4;

// Drawn by hand to stay sharp at 22 pixels, where a real font turns to mush.
const GLYPH_WIDTH = 5;
const GLYPH_HEIGHT = 8;
const GLYPH_GAP = 1;
const GLYPHS = [
  ".###. ##.## ##.## ##.## ##.## ##.## ##.## .###.",
  "..##. .###. ####. ..##. ..##. ..##. ..##. ..##.",
  ".###. ##.## ...## ...## ..##. .##.. ##... #####",
  ".###. ##.## ...## ..##. ...## ...## ##.## .###.",
  "...## ..### .#### ##.## ##.## ##### ...## ...##",
  "##### ##... ##... ####. ...## ...## ##.## .###.",
  ".###. ##.## ##... ####. ##.## ##.## ##.## .###.",
  "##### ...## ...## ..##. ..##. .##.. .##.. .##..",
  ".###. ##.## ##.## .###. ##.## ##.## ##.## .###.",
  ".###. ##.## ##.## ##.## .#### ...## ##.## .###.",
].map((glyph) => glyph.split(" "));

/** Tells whether a point of the picture is on a digit. */
function numberMask(size, percent) {
  // Three digits don't fit, and a full ring says it already.
  if (percent >= 100) return () => false;
  const digits = [...String(Math.floor(percent))].map(Number);
  // Whole and half steps only, to keep the strokes on the pixel grid.
  const scale = Math.round((size / 22) * 2) / 2;
  const step = GLYPH_WIDTH + GLYPH_GAP;
  const left = Math.floor((size - (digits.length * step - GLYPH_GAP) * scale) / 2);
  const top = Math.floor((size - GLYPH_HEIGHT * scale) / 2);
  return (x, y) => {
    const column = Math.floor((x - left) / scale);
    const row = Math.floor((y - top) / scale);
    if (column < 0) return false;
    const glyph = GLYPHS[digits[Math.floor(column / step)]];
    return glyph?.[row]?.[column % step] === "#";
  };
}

/** Square of `size` pixels as the ARGB bytes a StatusNotifierItem expects. */
export function ringPixels(size, percent) {
  const pixels = Buffer.alloc(size * size * 4);
  const center = size / 2;
  const outer = size * 0.5;
  const inner = size * 0.39;
  const shown = Math.min(100, Math.max(0, percent));
  const onNumber = numberMask(size, shown);

  const colorAt = (x, y) => {
    const dx = x - center;
    const dy = y - center;
    const distance = Math.hypot(dx, dy);
    if (distance > outer) return null;
    if (distance < inner) return onNumber(x, y) ? DIGIT : DISC;
    // 0 at the top, growing clockwise to 1.
    const turn = (Math.atan2(dx, -dy) / (2 * Math.PI) + 1) % 1;
    return turn < shown / 100 ? FILL : TRACK;
  };

  for (let y = 0; y < size; y++) {
    for (let x = 0; x < size; x++) {
      const sum = [0, 0, 0];
      let alpha = 0;
      for (let i = 0; i < SAMPLES * SAMPLES; i++) {
        const color = colorAt(
          x + ((i % SAMPLES) + 0.5) / SAMPLES,
          y + (Math.floor(i / SAMPLES) + 0.5) / SAMPLES,
        );
        if (!color) continue;
        alpha += color[3];
        for (let c = 0; c < 3; c++) sum[c] += color[c] * color[3];
      }
      if (alpha === 0) continue;
      pixels.set(
        [Math.round((alpha / SAMPLES ** 2) * 255), ...sum.map((s) => Math.round(s / alpha))],
        (y * size + x) * 4,
      );
    }
  }
  return pixels;
}
