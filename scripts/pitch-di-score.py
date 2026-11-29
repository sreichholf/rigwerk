#!/usr/bin/env python3
"""Scores the pitch harness's DI renders against Rubber Band R3.

Real playing has no exact answer, so R3 (offline, the finer engine, no
latency limit) stands in for one, as `pitch-reference.sh` does for the
synthetic cases.  Render first:

    RIGWERK_PITCH_RENDER=.pitch-render RIGWERK_PITCH_DI=test-audio/guitar-techs \\
      cargo test --locked --release phase_0_di_renders -- --nocapture
    python3 -I scripts/pitch-di-score.py .pitch-render/di test-audio/guitar-techs

Needs numpy and pylibrb (`pip install numpy pylibrb`, which bundles the
Rubber Band library); neither is a build dependency.  The references are
cached in `<render-dir>/reference`.

Per engine, mode and shift, averaged over the inputs:
  env     mean level difference in third-octave bands, 5 ms steps (dB)
  drops   band-runs of 10 ms or more at least 6 dB under the reference,
          per minute
  bulges  the same, 6 dB over: smear or pre-echo (band-runs per minute)
  spec    long-window spectral difference, weighted by the reference (dB)
Lower is closer to R3 in every column.
"""

import pathlib
import re
import struct
import sys

import numpy as np

RATE = 48_000


def read_wav(path):
    data = path.read_bytes()
    pos, channels, fmt, bits = 12, 1, 1, 16
    while pos < len(data):
        cid, size = data[pos:pos + 4], struct.unpack('<I', data[pos + 4:pos + 8])[0]
        body = data[pos + 8:pos + 8 + size]
        if cid == b'fmt ':
            fmt, channels, rate = struct.unpack('<HHI', body[:8])
            bits = struct.unpack('<H', body[14:16])[0]
            if fmt == 0xFFFE:
                fmt = struct.unpack('<H', body[24:26])[0]
            if rate != RATE:
                sys.exit(f'{path}: {rate} Hz, expected {RATE}')
        elif cid == b'data':
            if fmt == 3:
                x = np.frombuffer(body, dtype='<f4').astype(np.float64)
            elif bits == 16:
                x = np.frombuffer(body, dtype='<i2') / 32768.0
            elif bits == 24:
                b = np.frombuffer(body, dtype=np.uint8).reshape(-1, 3).astype(np.int32)
                v = b[:, 0] | (b[:, 1] << 8) | (b[:, 2] << 16)
                x = np.where(v >= 1 << 23, v - (1 << 24), v) / float(1 << 23)
            else:
                sys.exit(f'{path}: {bits}-bit PCM is not handled')
            return x.reshape(-1, channels).mean(axis=1)
        pos += 8 + size + (size & 1)
    sys.exit(f'{path}: no data chunk')


def write_wav(path, x):
    raw = x.astype('<f4').tobytes()
    header = (b'RIFF' + struct.pack('<I', 36 + len(raw)) + b'WAVEfmt '
              + struct.pack('<IHHIIHH', 16, 3, 1, RATE, RATE * 4, 4, 32)
              + b'data' + struct.pack('<I', len(raw)))
    path.write_bytes(header + raw)


def r3(x, semitones):
    import pylibrb as rb
    o = rb.Option
    s = rb.RubberBandStretcher(RATE, 1, o.PROCESS_OFFLINE | o.ENGINE_FINER | o.PitchHighQuality,
                               1.0, 2 ** (semitones / 12))
    a = x.astype(np.float32).reshape(1, -1)
    s.set_expected_input_duration(a.shape[1])
    s.study(a, final=True)
    parts, pos = [], 0
    while pos < a.shape[1]:
        end = min(pos + 4096, a.shape[1])
        s.process(np.ascontiguousarray(a[:, pos:end]), final=end == a.shape[1])
        pos = end
        if s.available() > 0:
            parts.append(s.retrieve(s.available())[0])
    while s.available() > 0:
        parts.append(s.retrieve(s.available())[0])
    return np.concatenate(parts)[:len(x)].astype(np.float64)


def power(x, n, hop):
    frames = (len(x) - n) // hop
    idx = np.arange(n)[None, :] + hop * np.arange(frames)[:, None]
    return np.abs(np.fft.rfft(x[idx] * np.hanning(n), axis=1)) ** 2


# From 125 Hz: a 1024-point bin is 47 Hz wide, so a lower band has none.
EDGES = 125 * 2 ** (np.arange(17) / 3)
FREQS = np.fft.rfftfreq(1024, 1 / RATE)


def bands(p):
    return np.stack([p[:, (FREQS >= lo) & (FREQS < hi)].sum(1)
                     for lo, hi in zip(EDGES[:-1], EDGES[1:])], 1)


def aligned(ref, y):
    """`ref` and `y` trimmed to the overlap at the lag (±20 ms) that best
    matches their envelopes."""
    ea = np.log10(power(ref, 1024, 240).sum(1) + 1e-12)
    eb = np.log10(power(y, 1024, 240).sum(1) + 1e-12)
    n = min(len(ea), len(eb))
    def corr(lag):
        a = ea[max(0, lag):n + min(0, lag)]
        b = eb[max(0, -lag):n - max(0, lag)]
        return np.corrcoef(a, b)[0, 1]
    lag = max(range(-4, 5), key=corr) * 240
    m = min(len(ref), len(y)) - abs(lag)
    return ref[max(0, lag):][:m], y[max(0, -lag):][:m]


def score(ref, y):
    ref, y = aligned(ref, y)
    r = 10 * np.log10(bands(power(ref, 1024, 240)) + 1e-14)
    o = 10 * np.log10(bands(power(y, 1024, 240)) + 1e-14)
    n = min(len(r), len(o))
    d, live = o[:n] - r[:n], r[:n] > r[:n].max(0) - 50
    runs = lambda m: int(np.sum(m[2:] & m[1:-1] & ~m[:-2]))
    minutes = len(ref) / RATE / 60
    rl = 10 * np.log10(power(ref, 8192, 4096) + 1e-14)
    ol = 10 * np.log10(power(y, 8192, 4096) + 1e-14)
    m = min(len(rl), len(ol))
    f = np.fft.rfftfreq(8192, 1 / RATE)
    keep = (f > 60) & (f < 5000)
    w = 10 ** (rl[:m, keep] / 10)
    spec = np.sum(np.abs(ol[:m, keep] - rl[:m, keep]) * w) / np.sum(w)
    return (np.mean(np.abs(d[live])), runs((d < -6) & live) / minutes,
            runs((d > 6) & live) / minutes, spec)


def main():
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    renders, inputs = pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2])
    if not renders.is_dir():
        sys.exit(f'{renders} is not a directory; render first.\n\n{__doc__}')
    cache = renders / 'reference'
    cache.mkdir(exist_ok=True)
    name = re.compile(r'(.+)_([a-z]+)_([+-]\d+)\.wav$')
    table = {}
    for path in sorted(renders.glob('*.wav')):
        m = name.match(path.name)
        source = inputs / f'{m.group(1)}.wav' if m else None
        if not source or not source.is_file():
            continue
        stem, engine, semitones = m.group(1), m.group(2), int(m.group(3))
        ref_path = cache / f'{stem}_{semitones:+d}.wav'
        if not ref_path.is_file():
            write_wav(ref_path, r3(read_wav(source), semitones))
        ref = read_wav(ref_path)
        y = read_wav(path)[:len(ref)]
        table.setdefault((engine, semitones), []).append(score(ref, y))
    if not table:
        sys.exit(f'no renders of {inputs}/*.wav in {renders}')
    print(f"{'engine':10} {'st':>3} {'env dB':>7} {'drops':>7} {'bulges':>7} {'spec dB':>7}")
    for (engine, semitones), rows in sorted(table.items()):
        env, drops, bulges, spec = np.mean(rows, axis=0)
        print(f'{engine:10} {semitones:+3} {env:7.2f} {drops:7.0f} {bulges:7.0f} {spec:7.2f}')


main()
