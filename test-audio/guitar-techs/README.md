# Guitar-TECHS DI excerpts

Dry direct-input guitar for the pitch shifter on real playing: the
harness renders them (`RIGWERK_PITCH_DI`, `src/audio/pitch/tests/harness.rs`)
and `scripts/pitch-di-score.py` scores the renders against Rubber Band R3.
No test reads them.

| File | Source file | Excerpt |
|---|---|---|
| `chugs-and-ringing-notes.wav` | `P3_music/audio/directinput/directinput_07.wav` | 0–14 s |
| `riff-with-held-notes.wav` | `P3_music/audio/directinput/directinput_06.wav` | 12–22 s |
| `chugs.wav` | `P3_music/audio/directinput/directinput_02.wav` | 0–10 s |
| `palm-mutes.wav` | `P1_techniques/audio/directinput/directinput_PalmMute.wav` | 0–15 s |

Source: H. E. Pedroza Villalobos, T. Taheri, W. Abreu, R. Corey and I. R.
Roman, *Guitar-TECHS: An Electric Guitar Dataset Covering Techniques,
Musical Excerpts, Chords and Scales Using a Diverse Array of Hardware*,
ICASSP 2025, doi:10.1109/ICASSP49660.2025.10887996.  Dataset:
<https://zenodo.org/records/14963133>.

License: [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/).
Changes: trimmed to the excerpts above, the left channel only (the
originals' two channels are identical), 48 kHz 24-bit to 16-bit.
