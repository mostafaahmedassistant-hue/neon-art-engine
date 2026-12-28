#!/usr/bin/env python3
import os, sys, tempfile
sys.path.insert(0, os.path.dirname(__file__))
from flicker_gate import scan_source, scan_env, oscillating_fraction
from PIL import Image
import numpy as np

# Bounceville v1 degraded settings must FAIL
assert scan_source("renderer.setPixelRatio(0.62)", "s")
assert scan_source("quality: 82", "s")
assert scan_source("shadowSize = 256", "s")
assert scan_source("antialias: false", "s")
assert scan_source("camera.position.x += Math.sin(t*7)*0.02 // handheld jitter", "s")
assert scan_source("const dutch = Math.sin(t*0.9)*2", "s")
assert scan_env({"CAPTURE_PIXEL_RATIO": "0.62"})
assert scan_env({"CAPTURE_JPEG_QUALITY": "82", "CAPTURE_SHADOW": "256"})
# Fixed settings must PASS; character sin motion is not camera jitter
assert not scan_source("renderer.setPixelRatio(1.25); quality: 93; shadowSize=1024", "s")
assert not scan_source("arm.rotation.z = Math.sin(t*9)*0.75", "s")
assert not scan_env({"CAPTURE_PIXEL_RATIO": "1", "CAPTURE_SHADOW": "1024"})

with tempfile.TemporaryDirectory() as d:
    flick, calm = [], []
    for i in range(12):
        a = np.full((480, 270), 200 if i % 2 else 120, np.uint8)  # shimmer
        p = f"{d}/f{i}.png"; Image.fromarray(a).save(p); flick.append(p)
        b = np.full((480, 270), 100 + i * 5, np.uint8)  # monotonic drift
        p = f"{d}/c{i}.png"; Image.fromarray(b).save(p); calm.append(p)
    assert oscillating_fraction(flick) > 0.9
    assert oscillating_fraction(calm) == 0.0
print("test_flicker_gate PASS")
