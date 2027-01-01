"""Score flicker and popping in sequences saved with `realistic_bevy --motion DIR`.

usage: motion.py IDEAL DIR...     IDEAL is a sequence rendered with --samples 16 --set anti_aliasing=off

shimmer  change of the error against the ideal picture from one step to the next. Real movement cancels
         out, so only flicker is left. "worst 1%" is the average over the most restless pixels.
error    plain difference from the ideal picture.
pops     changes of a whole 16x16 tile in a single step, which is what switching to another model looks like.
Values are in steps of an 8-bit picture.
"""
import glob
import sys

import numpy as np


def load(folder):
    frames = []
    for path in sorted(glob.glob(f"{folder}/*.ppm")):
        raw = open(path, "rb").read()
        head, body = raw.split(b"\n", 1)
        w, h = map(int, head.split()[1:3])
        rgb = np.frombuffer(body, np.uint8).reshape(h, w, 3).astype(np.float32)
        frames.append(rgb @ np.array([0.2126, 0.7152, 0.0722], np.float32))
    if not frames:
        sys.exit(f"no frames in {folder}")
    frames = np.stack(frames)
    if np.abs(np.diff(frames.mean((1, 2)))).max(initial=0) > 3:
        sys.exit(f"{folder}: brightness jumps between steps, probably recorded before the scene had finished loading")
    return frames


def tiles(d):
    t, h, w = d.shape
    h, w = h // 16 * 16, w // 16 * 16
    return d[:, :h, :w].reshape(t, h // 16, 16, w // 16, 16).mean((2, 4))


def pops(frames):
    """How far each tile's change stands out from the changes one step before and after it."""
    d = np.abs(tiles(np.diff(frames, axis=0)))
    return np.maximum(d[1:-1] - np.maximum(d[:-2], d[2:]), 0)


if __name__ == "__main__":
    ideal = load(sys.argv[1])
    print(f"{'':28} shimmer  worst 1%   error  | pops: tiles over 3 in all, strongest")
    for folder in sys.argv[1:]:
        frames = load(folder)
        n = min(len(frames), len(ideal))
        e = frames[:n] - ideal[:n]
        d = np.abs(np.diff(e, axis=0)).mean(0).ravel()
        p = pops(frames)
        print(f"{folder.rstrip('/').split('/')[-1]:28} {d.mean():7.3f} {np.partition(d, -len(d) // 100)[-len(d) // 100:].mean():9.2f}"
              f" {np.abs(e).mean():7.3f}  | {(p > 3).sum():8d} {p.max():6.1f}")
