#!/usr/bin/env python3
"""Generate the Sankasi freedesktop sound theme (design/sound-theme/Sankasi): short, tasteful, synthesised event sounds.

Pure Python standard library, deterministic (a fixed-seed noise generator), CC0: no samples, no third-party material.
Output: 44.1 kHz 16-bit stereo WAV in stereo/, named after the freedesktop sound naming spec events.
Run: python3 tools/sounds/gen_sound_theme.py   (idempotent; SANKASI_SOUND_OUT overrides the output directory)
"""
import math
import os
import struct
import wave

ROOT = os.path.normpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", ".."))
OUT = os.environ.get("SANKASI_SOUND_OUT") or os.path.join(ROOT, "design", "sound-theme", "Sankasi")
SR = 44100
PEAK_MAX = 0.72      # about -3 dBFS: nothing is ever louder than this, whatever its loudness target says
# Perceived loudness (ITU-R BS.1770 K-weighted mean power over the sound's active part, in dB, "LU" here) every event is brought to,
# so the error is not 7 dB louder than the login and the tick is a quiet tick. Chimes are the reference.
TARGET_LU = {
    "audio-volume-change": -31.0,
    "dialog-error": -24.0, "dialog-warning": -24.5, "dialog-information": -26.5,
    "screen-capture": -25.0, "trash-empty": -26.0,
    "power-plug": -28.0, "power-unplug": -28.0, "device-added": -28.0, "device-removed": -28.0,
    "desktop-login": -25.5, "desktop-logout": -26.0, "service-login": -25.5, "service-logout": -26.0,
    "message-new-instant": -25.0, "message": -26.0, "notification": -25.0, "bell": -25.0, "complete": -25.5,
}
DEFAULT_LU = -25.5

class Noise:
    def __init__(self, seed=0x5A17):
        self.s = seed
    def next(self):                       # xorshift32 -> [-1, 1)
        x = self.s
        x ^= (x << 13) & 0xFFFFFFFF; x ^= x >> 17; x ^= (x << 5) & 0xFFFFFFFF
        self.s = x
        return (x / 0x7FFFFFFF) - 1.0

def buf(seconds):
    return [0.0] * int(SR * seconds)

def add(dst, src, at=0.0, gain=1.0):
    o = int(at * SR)
    for i, v in enumerate(src):
        if o + i < len(dst):
            dst[o + i] += v * gain

def bell(freq, dur, decay=7.0, partials=((1, 1.0), (2.01, 0.42), (2.76, 0.18), (4.07, 0.08)), attack=0.004, vib=0.0):
    """A soft struck-bell tone: inharmonic partials with their own decays."""
    n = int(SR * dur)
    out = [0.0] * n
    for k, (ratio, amp) in enumerate(partials):
        f = freq * ratio
        d = decay * (1 + 0.6 * k)
        for i in range(n):
            t = i / SR
            env = (1 - math.exp(-t / attack)) * math.exp(-d * t)
            out[i] += amp * env * math.sin(2 * math.pi * f * t + (vib * math.sin(2 * math.pi * 5 * t)))
    return out

def sine(freq, dur, decay=20.0, attack=0.002):
    n = int(SR * dur)
    return [(1 - math.exp(-(i / SR) / attack)) * math.exp(-decay * i / SR) * math.sin(2 * math.pi * freq * i / SR) for i in range(n)]

def lowpass(x, cutoff):
    a = 1 - math.exp(-2 * math.pi * cutoff / SR)
    y, s = [], 0.0
    for v in x:
        s += a * (v - s); y.append(s)
    return y

def highpass(x, cutoff):
    lp = lowpass(x, cutoff)
    return [v - l for v, l in zip(x, lp)]

def echo(x, delay, fb, taps=3):
    out = list(x) + [0.0] * int(SR * delay * taps)
    for t in range(1, taps + 1):
        o = int(SR * delay * t)
        for i, v in enumerate(x):
            out[o + i] += v * (fb ** t)
    return out

def _biquad(x, b, a):
    y, x1, x2, y1, y2 = [], 0.0, 0.0, 0.0, 0.0
    for v in x:
        o = b[0] * v + b[1] * x1 + b[2] * x2 - a[1] * y1 - a[2] * y2
        x2, x1, y2, y1 = x1, v, y1, o
        y.append(o)
    return y

def k_weight(x):
    """ITU-R BS.1770 K-weighting at 44.1 kHz: a high shelf (+4 dB above 1.7 kHz) then a 38 Hz high-pass."""
    G, f0, Q = 3.999843853973347, 1681.9744509555319, 0.7071752369554196
    K = math.tan(math.pi * f0 / SR)
    Vh = 10 ** (G / 20); Vb = Vh ** 0.4996667741545416
    a0 = 1 + K / Q + K * K
    y = _biquad(x, [(Vh + Vb * K / Q + K * K) / a0, 2 * (K * K - Vh) / a0, (Vh - Vb * K / Q + K * K) / a0], [1, 2 * (K * K - 1) / a0, (1 - K / Q + K * K) / a0])
    f0, Q = 38.13547087602444, 0.5003270373238773
    K = math.tan(math.pi * f0 / SR)
    a0 = 1 + K / Q + K * K
    return _biquad(y, [1, -2, 1], [1, 2 * (K * K - 1) / a0, (1 - K / Q + K * K) / a0])

def loudness(x):
    """K-weighted mean power (dB) of the active part of `x`: up to the last sample above -50 dB re its own peak (so the figure does not
    depend on the gain it is measured at)."""
    thresh = (max(abs(v) for v in x) or 1.0) * 10 ** (-50 / 20)
    last = max((i for i, v in enumerate(x) if abs(v) > thresh), default=0)
    k = k_weight(x[:last + 1])
    return -0.691 + 10 * math.log10(max(sum(v * v for v in k) / len(k), 1e-12))

def finish(x, fade=0.012, target=DEFAULT_LU):
    """Fade the ends (no click at either), then scale so the K-weighted loudness is `target` (never past the peak ceiling)."""
    n = len(x)
    f = min(int(SR * fade), n // 4)
    y = list(x)
    for i in range(f):
        y[n - 1 - i] *= i / f
    for i in range(min(int(SR * 0.002), n)):
        y[i] *= i / (SR * 0.002)
    g = 10 ** ((target - loudness(y)) / 20)
    peak = max(abs(v) for v in y) or 1.0
    g = min(g, PEAK_MAX / peak)          # a transient-rich sound (the shutter) is held at the ceiling, a little under its target
    return [v * g for v in y]

def stereo(x, haas=0.0004, width=0.0):
    """Mono to a gentle stereo pair (a tiny Haas delay on one side gives a little air; width 0 keeps it centred)."""
    d = int(SR * haas)
    l = list(x) + [0.0] * d
    r = [0.0] * d + list(x)
    if width:
        l = [a * (1 - width / 2) + b * width / 2 for a, b in zip(l, r)]
    return l, r

def write(name, x, haas=0.0004):
    l, r = stereo(finish(x, target=TARGET_LU.get(name, DEFAULT_LU)), haas)
    path = os.path.join(OUT, "stereo", name + ".wav")
    with wave.open(path, "wb") as w:
        w.setnchannels(2); w.setsampwidth(2); w.setframerate(SR)
        frames = bytearray()
        for a, b in zip(l, r):
            frames += struct.pack("<hh", int(max(-1, min(1, a)) * 32767), int(max(-1, min(1, b)) * 32767))
        w.writeframes(bytes(frames))

# ---- the events ----------------------------------------------------------------------------------------------------------
NOTE = {"C4": 261.63, "D4": 293.66, "E4": 329.63, "G4": 392.0, "A4": 440.0, "C5": 523.25, "D5": 587.33, "E5": 659.25, "G5": 783.99,
        "A5": 880.0, "C6": 1046.5, "E6": 1318.5, "F4": 349.23, "B4": 493.88, "G3": 196.0, "D3": 146.83, "A3": 220.0, "E3": 164.81}

def pad(freqs, dur, attack, decay, gain):
    """A soft swell: sines with a slow attack and a long decay, lightly low-passed (the warmth under the login arpeggio)."""
    out = [0.0] * int(SR * dur)
    for f in freqs:
        for i in range(len(out)):
            t = i / SR
            out[i] += gain * (1 - math.exp(-t / attack)) * math.exp(-decay * t) * math.sin(2 * math.pi * f * t)
    return lowpass(out, 1800)

def login():
    x = buf(1.95)
    # a rising C major arpeggio of bells over a soft C-G-E swell, with a shimmer of the top note
    add(x, pad([NOTE["C4"] / 2, NOTE["G3"], NOTE["E4"]], 1.9, 0.28, 1.7, 0.16), 0.0)
    for i, n in enumerate(("C5", "E5", "G5", "C6")):
        add(x, bell(NOTE[n], 1.6, decay=3.0), at=0.10 + 0.14 * i, gain=0.78 if i < 3 else 1.0)
        add(x, bell(NOTE[n] * 1.0035, 1.6, decay=3.4), at=0.10 + 0.14 * i, gain=0.30)   # a detuned twin: the chorus that makes it glitter
    add(x, bell(NOTE["E6"], 1.0, decay=5.5), at=0.72, gain=0.22)
    return echo(x, 0.21, 0.30, taps=2)

def logout():
    x = buf(1.5)
    for i, n in enumerate(("G5", "E5", "C5")):
        add(x, bell(NOTE[n], 1.2, decay=4.0), at=0.14 * i, gain=0.9)
    return echo(x, 0.2, 0.22, taps=2)

def notification():
    x = buf(1.0)
    add(x, bell(NOTE["G5"], 0.8, decay=7.0), 0.0, 0.8)
    add(x, bell(NOTE["G5"] * 1.004, 0.8, decay=8.0), 0.0, 0.25)
    add(x, bell(NOTE["C6"], 0.8, decay=7.5), 0.11, 1.0)
    add(x, bell(NOTE["C6"] * 1.004, 0.8, decay=8.5), 0.11, 0.25)
    return echo(x, 0.16, 0.2, taps=2)

def message():
    x = buf(0.6)
    add(x, bell(NOTE["E5"], 0.55, decay=9.0))
    return x

def volume_tick():
    """A small, round tick: a short 1.5 kHz ping with its octave, and a tiny low thump under it so it has body and is not a click."""
    n = 0.06
    a = sine(1480.0, n, decay=105.0, attack=0.0005)
    b = sine(2960.0, n, decay=150.0, attack=0.0005)
    c = sine(240.0, n, decay=230.0, attack=0.0008)
    return [x * 0.8 + y * 0.22 + z * 0.55 for x, y, z in zip(a, b, c)]

def mallet(freq, dur, decay=11.0):
    """A wooden mallet note (marimba-like partials 1 : 3.9 : 9, the upper ones dying fast): soft, clearly a thud and not a bell."""
    n = int(SR * dur)
    out = [0.0] * n
    for ratio, amp, d in ((1.0, 1.0, decay), (3.93, 0.34, decay * 3.2), (9.0, 0.10, decay * 5.5)):
        for i in range(n):
            t = i / SR
            out[i] += amp * (1 - math.exp(-t / 0.0015)) * math.exp(-d * t) * math.sin(2 * math.pi * freq * ratio * t)
    return out

def error():
    """Two soft wooden knocks stepping down a minor third (A3 to F#3): firm but never harsh, nothing like an alarm."""
    x = buf(0.62)
    add(x, mallet(NOTE["A3"] * 1.0, 0.5), 0.0, 1.0)
    add(x, mallet(NOTE["A3"] * 0.8409, 0.5), 0.14, 0.95)
    return lowpass(x, 3600)

def warning():
    x = buf(0.7)
    for i in range(2):
        add(x, bell(NOTE["D5"], 0.3, decay=14.0), 0.17 * i)
    return x

def information():
    x = buf(0.5)
    add(x, bell(NOTE["A5"], 0.45, decay=10.0))
    return x

def bell_ev():
    return bell(NOTE["A5"], 0.9, decay=5.5)

def complete():
    x = buf(1.0)
    add(x, bell(NOTE["E5"], 0.8, decay=5.5), 0.0, 0.85)
    add(x, bell(NOTE["A5"], 0.8, decay=5.0), 0.10, 1.0)
    return echo(x, 0.17, 0.2, taps=2)

def screen_capture():
    n = Noise(11)
    x = buf(0.32)
    def click(at, f_hp, f_lp, decay, gain):
        c = [n.next() * math.exp(-decay * i / SR) for i in range(int(SR * 0.11))]
        c = lowpass(highpass(c, f_hp), f_lp)
        add(x, c, at, gain)
    click(0.0, 1800, 9000, 85, 1.0)          # shutter opening
    click(0.085, 600, 5000, 70, 0.8)         # closing, a bit lower
    add(x, sine(2200, 0.03, decay=140), 0.0, 0.25)
    add(x, sine(900, 0.04, decay=110), 0.085, 0.3)
    return x

def trash_empty():
    n = Noise(23)
    x = buf(0.95)
    # crumpling: grains of band-limited noise whose density rises and falls, then a soft thud
    t = 0.0
    while t < 0.6:
        d = 0.012 + 0.02 * ((n.next() + 1) / 2)
        env = math.sin(math.pi * t / 0.6) ** 1.5
        g = [n.next() * math.exp(-60 * i / SR) for i in range(int(SR * d * 2))]
        g = lowpass(highpass(g, 900 + 1500 * ((n.next() + 1) / 2)), 6500)
        add(x, g, t, 0.9 * env)
        t += d * (0.6 + (n.next() + 1) / 2 * 0.9)
    add(x, lowpass([math.sin(2 * math.pi * 95 * i / SR) * math.exp(-18 * i / SR) for i in range(int(SR * 0.25))], 400), 0.62, 0.9)
    return x

def power_plug():
    x = buf(0.4)
    add(x, bell(NOTE["E5"], 0.3, decay=16.0), 0.0, 0.8)
    add(x, bell(NOTE["A5"], 0.3, decay=16.0), 0.07, 1.0)
    return x

def power_unplug():
    x = buf(0.4)
    add(x, bell(NOTE["A5"], 0.3, decay=16.0), 0.0, 0.8)
    add(x, bell(NOTE["E5"], 0.3, decay=16.0), 0.07, 1.0)
    return x

EVENTS = {
    "desktop-login": login, "desktop-logout": logout, "service-login": login, "service-logout": logout,
    "message-new-instant": notification, "message": message, "notification": notification,
    "audio-volume-change": volume_tick, "dialog-error": error, "dialog-warning": warning, "dialog-information": information,
    "bell": bell_ev, "complete": complete, "screen-capture": screen_capture, "trash-empty": trash_empty,
    "power-plug": power_plug, "power-unplug": power_unplug, "device-added": power_plug, "device-removed": power_unplug,
}

def main():
    os.makedirs(os.path.join(OUT, "stereo"), exist_ok=True)
    cache = {}
    for name, fn in EVENTS.items():
        if fn not in cache:                      # events that share a sound share the generated samples
            cache[fn] = (name, fn())
            write(name, cache[fn][1])
        else:
            src = cache[fn][0]
            link = os.path.join(OUT, "stereo", name + ".wav")
            if os.path.lexists(link):
                os.remove(link)
            os.symlink(src + ".wav", link)
    with open(os.path.join(OUT, "index.theme"), "w") as f:
        f.write("[Sound Theme]\nName=Sankasi\nComment=Sankasi OS event sounds: short, soft and synthesised (CC0)\nDirectories=stereo\n\n[stereo]\nOutputProfile=stereo\n")
    with open(os.path.join(OUT, "LICENSE"), "w") as f:
        f.write("CC0 1.0 Universal: these sounds are generated by tools/sounds/gen_sound_theme.py (pure synthesis, no samples) and dedicated to the public domain.\n")
    print("wrote", len(os.listdir(os.path.join(OUT, "stereo"))), "sounds to", OUT)

if __name__ == "__main__":
    main()
