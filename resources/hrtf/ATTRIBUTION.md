# Bundled HRTF Dataset Attribution

This folder holds the following AES69 SOFA profile, unchanged. It is the source
of the head-related responses used by the spatial audio.

## SADIE II D1 (KU100)

- File: `sadie-ii-d1-ku100.sofa`
- Dataset: SADIE II Database
- Copyright 2018, University of York
- Creators: Cal Armstrong, Lewis Thresh, and Gavin Kearney, AudioLab,
  Department of Electronic Engineering, University of York, United Kingdom
- Source: https://doi.org/10.5281/zenodo.10886409
- License: Apache License 2.0

The complete license is included in `LICENSE.SADIE-II.txt`. Astra has not
modified the supplied SOFA file.

## Modified data in Astra light

`rust/core/assets/hrtf.bin`, compiled into the program, is derived from
`sadie-ii-d1-ku100.sofa` (SADIE II, Apache License 2.0). It was modified in
December 2026: only the horizontal ring is kept, shortened, with its average
coloration removed. `rust/core/assets/make_hrtf.py` makes it.
