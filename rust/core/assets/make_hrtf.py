"""Makes hrtf.bin from the SADIE II KU100 set (resources/hrtf): python3 make_hrtf.py

What is kept: the horizontal ring, every 5 degrees clockwise from the front, left ear then
right ear, TAPS samples at 48 kHz as 16-bit integers (32767 is 2.0). The average coloration
of the ring is taken out, since the listener's own ears add theirs.
"""
from pathlib import Path

import h5py
import numpy as np

TAPS, SKIP, SIZE = 192, 70, 4096
here = Path(__file__).parent
sofa = h5py.File(here / "../../../resources/hrtf/sadie-ii-d1-ku100.sofa")
positions, responses = sofa["SourcePosition"][:], sofa["Data.IR"][:]
ring = np.where(np.abs(positions[:, 1]) < 0.5)[0]
# SOFA counts azimuths counterclockwise.
nearest = lambda angle: ring[np.argmin(np.abs((positions[ring, 0] + angle + 180) % 360 - 180))]
chosen = responses[[nearest(angle) for angle in range(0, 360, 5)]]

spectra = np.fft.rfft(chosen, SIZE)
average = np.sqrt((np.abs(spectra) ** 2).mean((0, 1)))
frequencies = np.fft.rfftfreq(SIZE, 1 / 48000)
# Smoothed over a third of an octave, then limited, to correct the tone and not single notches.
smooth = np.array([
    np.sqrt((average[(frequencies >= f / 2 ** (1 / 6)) & (frequencies <= f * 2 ** (1 / 6))] ** 2).mean())
    if f > 0 else average[0] for f in frequencies])
middle = np.exp(np.log(smooth[(frequencies > 300) & (frequencies < 3000)]).mean())
gain = np.clip(middle / smooth, 0.4, 2.5)
gain[frequencies > 16000] = gain[np.argmax(frequencies > 16000)]
# Minimum phase, so that the correction does not smear the attacks.
cepstrum = np.fft.irfft(np.log(gain))
cepstrum[1:SIZE // 2] *= 2
cepstrum[SIZE // 2 + 1:] = 0
corrected = np.fft.irfft(spectra * np.exp(np.fft.rfft(cepstrum)))[:, :, SKIP:SKIP + TAPS]
corrected[:, :, -32:] *= np.cos(np.linspace(0, np.pi / 2, 32)) ** 2
# A source in front keeps its loudness.
front = np.abs(np.fft.rfft(corrected[0], SIZE))[:, (frequencies > 200) & (frequencies < 4000)]
corrected /= np.sqrt((front ** 2).mean())
assert np.abs(corrected).max() < 2, np.abs(corrected).max()
(here / "hrtf.bin").write_bytes(np.round(corrected * 32767 / 2).astype("<i2").tobytes())
