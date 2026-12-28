"""Checks that a clip holds the game's sound without a gap, and none of Rollback's own.

Track 1 is the PC sound, track 2 the microphone. The virtual sound card feeds what it plays to its
microphone, which therefore proves that Rollback's sound was really played.
"""

import math
import struct
import subprocess
import sys

RATE = 8000
NOTE = RATE // 20  # 50 ms, less than any note of Rollback.
# Longer than the seam between the two captures, where a pure tone may cancel itself out, and
# shorter than the time that a sound of Rollback takes.
GAP = RATE // 5
GAME = 440.0
ROLLBACK = (659.3, 987.8, 311.1, 207.7)


def track(clip, index):
    raw = subprocess.run(
        ["ffmpeg", "-v", "error", "-i", clip, "-map", f"0:a:{index}", "-ac", "1", "-ar", str(RATE), "-f", "f32le", "-"],
        check=True, capture_output=True).stdout
    samples = struct.unpack(f"<{len(raw) // 4}f", raw)
    # The first and last moments are cut by the encoder.
    return samples[RATE // 2:-RATE // 2]


def level(samples, hertz):
    # A smooth window, or a loud note would show up in its neighbours.
    size = len(samples)
    real = imaginary = 0.0
    for i, sample in enumerate(samples):
        shaped = sample * (1 - math.cos(math.tau * i / size))
        real += shaped * math.cos(math.tau * hertz * i / RATE)
        imaginary += shaped * math.sin(math.tau * hertz * i / RATE)
    return 2 * math.hypot(real, imaginary) / size


def levels(samples, hertz, window=NOTE):
    return [level(samples[i:i + window], hertz) for i in range(0, len(samples) - window, window)]


pc, microphone = track(sys.argv[1], 0), track(sys.argv[1], 1)
game = levels(pc, GAME, GAP)
usual = sorted(game)[len(game) // 2]
own_pc = max(max(levels(pc, hertz)) for hertz in ROLLBACK)
own_microphone = max(max(levels(microphone, hertz)) for hertz in ROLLBACK)
print(f"PC track: game {usual:.4f}, at least {min(game):.4f}, Rollback {own_pc:.4f}")
print(f"microphone: game {max(levels(microphone, GAME)):.4f}, Rollback {own_microphone:.4f}")

problems = []
if usual < 0.01:
    problems.append("the game is not heard")
if min(game) < usual / 2:
    problems.append("the game's sound has a gap")
if own_microphone < 0.05:
    problems.append("Rollback played nothing, which proves nothing")
# The seam between the two captures spreads a little of the game over every note.
if own_pc > own_microphone / 10:
    problems.append("Rollback's own sound is in the clip")
sys.exit("; ".join(problems) or 0)
