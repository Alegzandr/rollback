"""Makes the two sounds of Rollback: `python make.py`, with NumPy. A synthesizer chord that opens, and
two bells, in the mood of early consoles. Everything is computed: no sample of any console."""

import wave
from pathlib import Path

import numpy as np

RATE = 48000
TAU = 2 * np.pi
SECONDS = 1.3
FADE = RATE // 4


def times(seconds):
    return np.arange(int(seconds * RATE)) / RATE


def hertz(note):
    """Of a MIDI note."""
    return 440 * 2 ** ((note - 69) / 12)


def band(sound, low, high):
    size = 2 * len(sound)
    f = np.fft.rfftfreq(size, 1 / RATE)
    gain = 1 / np.sqrt(1 + (f / high) ** 4) / np.sqrt(1 + (low / np.maximum(f, 1e-3)) ** 4)
    return np.fft.irfft(np.fft.rfft(sound, size, axis=0) * gain[:, None], size, axis=0)[:len(sound)]


def put(mix, sound, at, gain, pan):
    start = int(at * RATE)
    sound = sound[:len(mix) - start]
    angle = (pan + 1) * np.pi / 4
    mix[start:start + len(sound), 0] += sound * gain * np.cos(angle) * 1.414
    mix[start:start + len(sound), 1] += sound * gain * np.sin(angle) * 1.414


def bell(note, decay, strength):
    t = times(1)
    f = hertz(note)
    bend = strength * np.exp(-t / (decay * .3)) * np.sin(TAU * f * 2 * t)
    return np.sin(TAU * f * t + bend) * (1 - np.exp(-t / .0015)) * np.exp(-t / decay)


def chord(notes, attack, decay, high, random):
    """Four voices per note, slightly out of tune and spread from left to right."""
    t = times(SECONDS)
    mix = np.zeros((len(t), 2))
    for note in notes:
        for cents in (-9, -3, 4, 10):
            f = hertz(note + cents / 100)
            phase = random.random() * TAU
            put(mix, sum(np.sin(TAU * f * k * t + phase * k) / k for k in range(1, 9)), 0, 1, cents / 11)
    envelope = np.minimum(t / attack, 1) ** 1.5 * np.exp(-np.maximum(t - attack, 0) / decay)
    return band(mix, 120, high) * envelope[:, None]


def echo(mix, gain, high, random):
    seconds = 1.2
    count = int(seconds * 1.2 * RATE)
    t = np.arange(count) / RATE
    room = random.normal(size=(count, 2)) * np.exp(-6.9 * t / seconds)[:, None] * np.minimum(t / .02, 1)[:, None]
    room = band(room, 250, high)
    room /= np.sqrt((room ** 2).sum(0))
    room = np.vstack([np.zeros((int(.012 * RATE), 2)), room])
    size = len(mix) + len(room)
    wet = np.fft.irfft(np.fft.rfft(mix, size, axis=0) * np.fft.rfft(room, size, axis=0), size, axis=0)
    return mix + gain * wet[:len(mix)]


def loudness(sound):
    """Of the loudest 100 ms, close to what the ear hears (ITU-R BS.1770)."""
    padded = np.vstack([sound, np.zeros((RATE // 5, 2))])
    f = np.fft.rfftfreq(len(padded), 1 / RATE)
    gain = f ** 2 / (f ** 2 + 60 ** 2) * (1 + .58 * f ** 2 / (f ** 2 + 1700 ** 2))
    heard = np.fft.irfft(np.fft.rfft(padded, axis=0) * gain[:, None], len(padded), axis=0)
    window = np.ones(RATE // 10) / (RATE // 10)
    return -.7 + 10 * np.log10(np.convolve((heard ** 2).sum(1), window, "valid").max())


def saved():
    mix = .16 * chord((52, 59, 66, 68), .09, .34, 2600, np.random.default_rng(3))
    put(mix, bell(80, .22, 1.2), .1, .55, -.35)
    put(mix, bell(87, .28, 1), .2, .5, .35)
    return echo(mix, .5, 6500, np.random.default_rng(4))


def failed():
    mix = .2 * chord((49, 56, 59, 62), .06, .32, 1300, np.random.default_rng(5))
    put(mix, bell(68, .2, 1), .05, .6, .2)
    put(mix, bell(62, .3, 1), .2, .7, -.2)
    return echo(mix, .45, 3500, np.random.default_rng(6))


def write(name, sound, target):
    # A cut sound clicks.
    sound[-FADE:] *= (np.cos(np.linspace(0, np.pi, FADE))[:, None] + 1) / 2
    sound *= 10 ** ((target - loudness(sound)) / 20)
    samples = np.round(np.clip(sound, -1, 1) * 32767).astype("<i2")
    with wave.open(str(Path(__file__).with_name(name)), "wb") as file:
        file.setnchannels(2)
        file.setsampwidth(2)
        file.setframerate(RATE)
        file.writeframes(samples.tobytes())


# Loud enough over a game, without startling anyone.
write("saved.wav", saved(), -15.7037)
write("failed.wav", failed(), -16.0943)
