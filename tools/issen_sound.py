#!/usr/bin/env python3
"""Make the sound for a .film from its `issen` lines: issen_sound.py film out.wav (needs numpy)."""
import sys, wave, numpy as np
R = 44100
film, out = sys.argv[1], sys.argv[2]
lines = [l.split() for l in open(film, encoding="utf-8") if l.split()]
fps = next((float(l[1]) for l in lines if l[0] == "fps"), 24.0)
total = max(int(l[2]) for l in lines if l[0] == "shot")
t = np.arange(int(total / fps * R)) / R
rng = np.random.default_rng(3)
def band(lo, hi):
    f = np.fft.rfftfreq(len(t), 1 / R)
    y = np.fft.irfft(np.fft.rfft(rng.standard_normal(len(t))) / (1 + (lo / (f + 1e-3)) ** 4) / (1 + (f / hi) ** 4), len(t))
    return y / np.abs(y).max()
def gate(a, b): return np.clip((t - a) / 0.15, 0, 1) * np.clip((b - t) / 0.15, 0, 1)
def after(c, k): return (t >= c) * np.exp(-k * np.maximum(t - c, 0))
s = np.zeros_like(t)
for l in lines:
    if l[0] != "issen": continue
    kind = l[1]
    a = int(l[2]) / fps if kind not in ("fighter", "move", "actor", "do") else 0
    if kind == "aura":
        s += band(40, 260) * 0.2 * gate(a, int(l[3]) / fps)
    elif kind == "beam":
        s += band(400, 3000) * 0.3 * np.exp(-((t - a - 0.15) / 0.2) ** 2) + band(80, 900) * 0.25 * gate(a + 0.2, int(l[3]) / fps)
    elif kind == "clash":
        s += np.sin(2 * np.pi * 45 * (t - a)) * after(a, 2.2) * 0.8 + band(100, 5000) * after(a, 9) * 0.8 + band(80, 2500) * 0.4 * gate(a, int(l[3]) / fps)
    elif kind == "slash":
        s += band(800, 6000) * 0.8 * np.exp(-((t - a + 0.08) / 0.06) ** 2) + band(2500, 12000) * after(a, 14) * 0.7 + np.sin(2 * np.pi * 48 * (t - a)) * after(a, 3) * 0.8
        for f, g in ((2093, .2), (3136, .12), (4186, .07)): s += np.sin(2 * np.pi * f * (t - a)) * after(a, 1.6) * g
    elif kind == "fx":
        b, name = int(l[3]) / fps, l[4]
        if name.startswith("swing"):
            s += band(700, 6000) * 0.6 * np.exp(-((t - a - (b - a) * 0.4) / 0.1) ** 2) + band(150, 3000) * after(a + (b - a) * 0.5, 9) * 0.45
        elif name in ("explosion", "meteor", "lightning"):
            hit = a + (b - a) * (0.65 if name == "meteor" else 0.25)
            s += np.sin(2 * np.pi * 50 * (t - hit)) * after(hit, 3) * 0.7 + band(1500 if name == "lightning" else 80, 8000 if name == "lightning" else 2500) * after(hit, 6) * 0.8
        else:
            s += band(200, 1800) * 0.2 * gate(a, b)
            for f, g in ((523, .10), (784, .07), (1318, .04)): s += np.sin(2 * np.pi * f * (t - a)) * gate(a, b) * g
    elif kind == "flash":
        s += band(300, 4000) * after(a, 8) * 0.5
s = np.tanh(s * 1.1) * np.clip((t[-1] - t) / 0.4, 0, 1)
s = (s / max(np.abs(s).max(), 1e-6) * 0.9 * 32767).astype(np.int16)
w = wave.open(out, "wb"); w.setnchannels(1); w.setsampwidth(2); w.setframerate(R); w.writeframes(s.tobytes()); w.close()
