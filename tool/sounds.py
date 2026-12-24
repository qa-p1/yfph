"""Makes every sound in assets/sounds. All of it is calculated here, nothing is recorded.

    python3 tool/sounds.py
"""

import wave
from pathlib import Path

import numpy as np

R = 32000
rng = np.random.default_rng(7)
OUT = Path(__file__).parent.parent / "assets" / "sounds"


def t(sec):
    return np.arange(int(sec * R)) / R


def noise(sec):
    return rng.standard_normal(int(sec * R))


def band(x, lo, hi):
    f = np.fft.rfft(x)
    hz = np.fft.rfftfreq(len(x), 1 / R)
    soft = 1 / (1 + (lo / np.maximum(hz, 1)) ** 6) / (1 + (hz / hi) ** 6)
    return np.fft.irfft(f * soft, len(x))


def put(out, at, x, gain=1.0):
    i = int(at * R)
    n = min(len(x), len(out) - i)
    if n > 0:
        out[i : i + n] += x[:n] * gain


def ends(x, a=0.005, b=0.08):
    n, m = int(a * R), int(b * R)
    x[:n] *= np.linspace(0, 1, n)
    x[-m:] *= np.linspace(1, 0, m)
    return x


def room(x, sec=0.6, wet=0.25):
    tail = noise(sec) * np.exp(-t(sec) * 7 / sec)
    tail /= np.sqrt((tail**2).sum())
    n = len(x) + len(tail)
    return np.fft.irfft(np.fft.rfft(x, n) * np.fft.rfft(tail, n), n)[: len(x)] * wet + x


def save(name, x, peak=0.8):
    x = x / np.abs(x).max() * peak
    with wave.open(str(OUT / f"{name}.wav"), "wb") as w:
        w.setparams((1, 2, R, 0, "NONE", ""))
        w.writeframes((x * 32767).astype("<i2").tobytes())


def applause():
    out = np.zeros(int(4.2 * R))
    for _ in range(1500):
        at = rng.uniform(0, 4.0)
        loud = np.clip(at / 0.5, 0.1, 1) * np.clip((4.2 - at) / 1.6, 0, 1)
        lo = rng.uniform(700, 1500)
        clap = band(noise(0.03), lo, lo * 2.4) * np.exp(-t(0.03) * 170)
        put(out, at, clap, loud * rng.uniform(0.2, 1))
    return ends(room(out, 0.9, 0.5), b=0.5)


def drum(hz, sec, snap):
    x = t(sec)
    skin = np.sin(2 * np.pi * (hz * x + 14 * (1 - np.exp(-x * 40)) / 40 * 10)) * np.exp(-x * 11)
    return skin * (1 - snap) + band(noise(sec), 1500, 8000) * np.exp(-x * 24) * snap


def cymbal(sec, k=2.6):
    return band(noise(sec), 4500, 13000) * np.exp(-t(sec) * k)


def drum_roll():
    out = np.zeros(int(4.0 * R))
    at = 0.0
    while at < 2.7:
        put(out, at, drum(185, 0.16, 0.6), 0.25 + 0.6 * at / 2.7 + rng.uniform(-0.05, 0.05))
        at += rng.uniform(0.036, 0.046)
    put(out, 2.75, drum(70, 0.6, 0.15), 2.2)
    put(out, 2.75, cymbal(1.2), 0.9)
    return ends(room(out), b=0.3)


def air_horn():
    out = np.zeros(int(1.9 * R))
    for at, sec in [(0, 0.16), (0.2, 0.16), (0.4, 1.35)]:
        x = t(sec)
        up = 1 - 0.06 * np.exp(-x * 40)
        h = sum(np.tanh(3 * np.sin(2 * np.pi * np.cumsum(f * up) / R)) for f in (466, 587, 349))
        put(out, at, ends(band(h, 280, 4500), 0.008, 0.06))
    return ends(room(out, 0.5, 0.2))


def crickets():
    out = np.zeros(int(4.5 * R))
    for hz, gap, start in [(4300, 0.62, 0.15), (4750, 0.81, 0.4), (3900, 1.13, 0.7)]:
        at = start
        while at < 4.0:
            for k in range(3):
                x = t(0.036)
                put(out, at + k * 0.055, np.sin(2 * np.pi * hz * x) * np.sin(np.pi * x / 0.036) ** 2, 0.5)
            at += gap + rng.uniform(-0.05, 0.05)
    out += band(noise(4.5), 200, 900) * 0.02
    return ends(room(out, 1.2, 0.5), 0.3, 0.5)


def wrong():
    out = np.zeros(int(1.2 * R))
    for at, sec, hz in [(0, 0.22, 156), (0.28, 0.75, 117)]:
        x = t(sec)
        put(out, at, ends(np.sign(np.sin(2 * np.pi * hz * x)) + np.sign(np.sin(2 * np.pi * hz * 1.012 * x)), 0.004, 0.05))
    return ends(band(out, 90, 2600))


def rimshot():
    out = np.zeros(int(1.9 * R))
    put(out, 0.0, drum(210, 0.3, 0.55), 0.9)
    put(out, 0.17, drum(130, 0.4, 0.4), 1.0)
    put(out, 0.42, drum(75, 0.5, 0.2), 1.2)
    put(out, 0.42, cymbal(1.4, 3.2), 0.9)
    return ends(room(out))


def tone(hz, sec, parts=(1, 0.4, 0.2, 0.1), k=3.0):
    x = t(sec)
    return ends(sum(a * np.sin(2 * np.pi * hz * (i + 1) * x) * np.exp(-x * k * (1 + i * 0.4)) for i, a in enumerate(parts)))


def suspense():
    x = t(5.0)
    low = sum(np.sin(2 * np.pi * f * x + np.sin(2 * np.pi * 4.7 * x) * 0.4) for f in (73.4, 77.8, 110, 116.5))
    high = band(noise(5.0), 600, 1500) * np.clip(x / 4, 0, 1) ** 2 * 0.6
    out = low * np.clip(x / 3.5, 0.15, 1) + high
    put(out, 4.0, drum(48, 0.9, 0.1), 6)
    return ends(room(out, 1.0, 0.35), 0.4, 0.6)


NOTE = {n: i for i, n in enumerate(["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"])}


def hz(name):
    return 440 * 2 ** ((NOTE[name[:-1]] + 12 * int(name[-1]) - 57) / 12)


def intro_song():
    beat = 60 / 118
    out = np.zeros(int((16 * beat + 1.6) * R))
    chords = [("D3", "D4 F#4 A4"), ("B2", "B3 D4 F#4"), ("G2", "G3 B3 D4"), ("A2", "A3 C#4 E4")]
    tune = "A4 - D5 E5 F#5 - E5 D5 B4 - D5 F#5 E5 - C#5 A4".split()
    for bar, (bass, chord) in enumerate(chords):
        for b in range(4):
            at = (bar * 4 + b) * beat
            put(out, at, tone(hz(bass), beat * 0.95, (1, 0.6, 0.35, 0.2), 4), 0.9)
            put(out, at, drum(62, 0.3, 0.05), 1.5 if b % 2 == 0 else 0)
            put(out, at, drum(190, 0.22, 0.7), 0.9 if b % 2 else 0)
            for h in (0, 0.5):
                put(out, at + h * beat, cymbal(0.08, 45), 0.35)
            for n in chord.split():
                put(out, at + beat * 0.5, tone(hz(n), beat * 0.45, (1, 0.5, 0.25), 7), 0.35)
            n = tune[bar * 4 + b]
            if n != "-":
                put(out, at, tone(hz(n), beat * 1.6, (1, 0.35, 0.3, 0.12, 0.08), 3.5), 0.75)
    end = 16 * beat
    for n in "D3 D4 F#4 A4 D5".split():
        put(out, end, tone(hz(n), 1.6, (1, 0.4, 0.2), 2.2), 0.6)
    put(out, end, cymbal(1.5), 0.5)
    return ends(room(out, 0.5, 0.18), b=0.4)


def bell():
    x = t(3.2)
    parts = [(0.5, 0.5, 1.0), (1, 1, 1.4), (1.19, 0.7, 1.9), (1.5, 0.45, 2.2), (2, 0.6, 2.6), (2.74, 0.35, 4), (3.76, 0.2, 6)]
    out = sum(a * np.sin(2 * np.pi * 622 * r * x) * np.exp(-x * k) for r, a, k in parts)
    put(out, 0, band(noise(0.02), 2000, 9000) * np.exp(-t(0.02) * 200), 0.6)
    return ends(out, 0.001, 0.4)


def level_up():
    out = np.zeros(int(1.5 * R))
    for i, n in enumerate("G4 C5 E5 G5 C6".split()):
        x = t(0.7 if i == 4 else 0.12)
        s = np.where(np.sin(2 * np.pi * hz(n) * x) > 0.3, 1.0, -1.0) * np.exp(-x * (4 if i == 4 else 9))
        put(out, i * 0.085, ends(band(s, 200, 7000), 0.002, 0.03))
    return ends(room(out, 0.4, 0.15))


def rain_loop():
    sec, over = 8.0, 1.0
    x = band(noise(sec + over), 500, 9000) * 0.5 + band(noise(sec + over), 90, 500) * 0.35
    for _ in range(420):
        f = rng.uniform(1400, 4200)
        d = t(0.02)
        put(x, rng.uniform(0, sec + over - 0.03), np.sin(2 * np.pi * f * d) * np.exp(-d * 260), rng.uniform(0.3, 1.6))
    n, m = int(sec * R), int(over * R)
    w = np.linspace(0, 1, m)
    # The end runs into the start, so the loop has no seam.
    x[:m] = x[:m] * np.sqrt(w) + x[n : n + m] * np.sqrt(1 - w)
    return x[:n]


def lullaby():
    beat = 0.62
    tune = "E4 E4 G4 - E4 E4 G4 - E4 G4 C5 B4 A4 A4 G4 - D4 E4 F4 D4 D4 E4 F4 - D4 F4 B4 A4 G4 B4 C5 -".split()
    out = np.zeros(int(len(tune) * beat * R))
    for i, n in enumerate(tune):
        if n != "-":
            put(out, i * beat, tone(hz(n) * 2, 1.8, (1, 0.05, 0.25, 0.02, 0.08), 2.6), 0.6)
        if i % 4 == 0:
            put(out, i * beat, tone(hz("C4" if (i // 4) % 4 in (0, 3) else "G3"), 2.2, (1, 0.2, 0.1), 1.6), 0.35)
    return ends(room(out, 1.4, 0.4), b=0.5)


def ding():
    out = np.zeros(int(1.2 * R))
    put(out, 0, tone(hz("E5"), 0.5, (1, 0.2, 0.1), 7))
    put(out, 0.13, tone(hz("A5"), 1.0, (1, 0.2, 0.1), 5))
    return ends(out, b=0.2)


def glide(f, sec, parts):
    """A tone whose pitch follows `f`, an array as long as the sound."""
    phase = 2 * np.pi * np.cumsum(f) / R
    return ends(sum(a * np.sin(phase * (i + 1)) for i, a in enumerate(parts)), 0.01, 0.05)


BRASS = (1, 0.8, 0.65, 0.4, 0.25, 0.15, 0.08)


def sad_trombone():
    out = np.zeros(int(3.4 * R))
    at = 0.0
    for i, n in enumerate(["A#3", "A3", "G#3", "G3"]):
        sec = 1.5 if i == 3 else 0.5
        x = t(sec)
        f = hz(n) * (1 - 0.05 * np.exp(-x * 25))
        if i == 3:
            f = f * (1 + 0.025 * np.sin(2 * np.pi * 5.5 * x) * np.clip(x * 2, 0, 1)) * (1 - 0.06 * x / sec)
        put(out, at, glide(f, sec, BRASS) * np.clip(x * 18, 0, 1))
        at += sec + 0.05
    return ends(room(out, 0.6, 0.25))


def boing():
    x = t(1.1)
    f = 190 + 150 * np.sin(2 * np.pi * 13 * x * (1 - 0.25 * x)) * np.exp(-x * 3) + 120 * x
    return glide(f, 1.1, (1, 0.5, 0.45, 0.2, 0.2)) * np.exp(-x * 3.4)


def slide_whistle():
    x = t(1.5)
    f = 500 + 1500 * np.sin(np.pi * np.clip(x / 1.5, 0, 1)) ** 1.4 + 18 * np.sin(2 * np.pi * 7 * x)
    return ends(glide(f, 1.5, (1, 0.12, 0.06)) + band(noise(1.5), 1200, 5000) * 0.05, 0.03, 0.12)


def dun_dun():
    out = np.zeros(int(3.2 * R))
    for at, sec, names in [(0, 0.35, "C3 C2"), (0.45, 0.35, "A2 A1"), (0.9, 1.9, "F#2 C3 F#1")]:
        x = t(sec)
        for n in names.split():
            put(out, at, glide(np.full(len(x), hz(n)), sec, BRASS) * np.exp(-x * 1.4))
        put(out, at, drum(55, 0.5, 0.1), 1.5)
    return ends(room(out, 1.0, 0.4), b=0.5)


def coin():
    out = np.zeros(int(0.9 * R))
    for at, n, sec in [(0, "B5", 0.09), (0.08, "E6", 0.7)]:
        x = t(sec)
        put(out, at, ends(band(np.sign(np.sin(2 * np.pi * hz(n) * x)) * np.exp(-x * 5), 300, 8000), 0.001, 0.05))
    return out


def beat_loop():
    beat = 60 / 84
    n = int(16 * beat * R)
    out = np.zeros(n + 2 * R)
    chords = ["F3 A3 C4 E4", "E3 G3 B3 D4", "D3 F3 A3 C4", "C3 E3 G3 B3"]
    for bar, chord in enumerate(chords):
        for b in range(4):
            at = (bar * 4 + b) * beat
            if b in (0, 2):
                put(out, at, drum(58, 0.35, 0.03), 1.7)
            if b in (1, 3):
                put(out, at, drum(180, 0.2, 0.6), 0.7)
            for h in (0, 0.58):
                put(out, at + h * beat, cymbal(0.06, 60), 0.22)
        for name in chord.split():
            for at, long in [(0, 2.3), (2.6, 1.2)]:
                put(out, (bar * 4 + at) * beat, tone(hz(name), long * beat, (1, 0.3, 0.08), 1.8), 0.3)
        put(out, bar * 4 * beat, tone(hz(chord.split()[0]) / 2, beat * 1.8, (1, 0.4), 1.6), 0.8)
    # What rings on after the end belongs to the start of the next round.
    out[: 2 * R] += out[n : n + 2 * R]
    return band(out[:n], 40, 6500)


def shutter():
    out = np.zeros(int(0.3 * R))
    for at, g in [(0, 1), (0.075, 0.7)]:
        put(out, at, band(noise(0.04), 900, 9000) * np.exp(-t(0.04) * 130), g)
    return ends(out, 0.0005, 0.05)


for make, peak in [
    (applause, 0.7), (drum_roll, 0.8), (air_horn, 0.7), (crickets, 0.45), (wrong, 0.6),
    (rimshot, 0.8), (suspense, 0.75), (intro_song, 0.75), (bell, 0.7), (level_up, 0.55),
    (rain_loop, 0.5), (lullaby, 0.6), (ding, 0.6), (shutter, 0.6),
    (sad_trombone, 0.65), (boing, 0.7), (slide_whistle, 0.5), (dun_dun, 0.75), (coin, 0.5), (beat_loop, 0.7),
]:
    save(make.__name__, make(), peak)
