"""Editing tools for build.py: cutting, filtering, pitching, layering, levelling."""

import subprocess

import numpy as np
from scipy import signal
from scipy.ndimage import maximum_filter1d

SR = 48_000


def db(x):
    return 10.0 ** (x / 20.0)


def read(path):
    """Any recording as mono floats at the engine's rate."""
    r = subprocess.run(
        ["ffmpeg", "-v", "error", "-i", str(path), "-f", "f32le", "-ac", "1", "-ar", str(SR), "-"],
        capture_output=True,
        check=True,
    )
    return np.frombuffer(r.stdout, np.float32).astype(np.float64)


def write(path, x, quality, rate=SR):
    raw = np.asarray(x, np.float32).tobytes()
    subprocess.run(
        ["ffmpeg", "-v", "error", "-y", "-f", "f32le", "-ar", str(SR), "-ac", "1", "-i", "-", "-map_metadata", "-1"]
        + ["-ar", str(rate), "-c:a", "libvorbis", "-q:a", str(quality), "-fflags", "+bitexact", "-flags:a", "+bitexact", str(path)],
        input=raw,
        check=True,
    )


def n(seconds):
    return int(round(seconds * SR))


def norm(x):
    return x / max(np.abs(x).max(initial=0.0), 1e-9)


def hp(x, f, order=2):
    return signal.sosfilt(signal.butter(order, f, "high", fs=SR, output="sos"), x)


def lp(x, f, order=2):
    return signal.sosfilt(signal.butter(order, min(f, 23_000), "low", fs=SR, output="sos"), x)


def bell(x, f, gain, q=1.0):
    """Peaking equaliser, gain in dB."""
    a, w = 10 ** (gain / 40), 2 * np.pi * f / SR
    al = np.sin(w) / (2 * q)
    b = [1 + al * a, -2 * np.cos(w), 1 - al * a]
    c = [1 + al / a, -2 * np.cos(w), 1 - al / a]
    return signal.lfilter(np.array(b) / c[0], np.array(c) / c[0], x)


def shelf(x, f, gain):
    """High shelf, gain in dB."""
    a, w = 10 ** (gain / 40), 2 * np.pi * f / SR
    al, cs = np.sin(w) / 2 * np.sqrt(2), np.cos(w)
    k = 2 * np.sqrt(a) * al
    b = [a * ((a + 1) + (a - 1) * cs + k), -2 * a * ((a - 1) + (a + 1) * cs), a * ((a + 1) + (a - 1) * cs - k)]
    c = [(a + 1) - (a - 1) * cs + k, 2 * ((a - 1) - (a + 1) * cs), (a + 1) - (a - 1) * cs - k]
    return signal.lfilter(np.array(b) / c[0], np.array(c) / c[0], x)


def fade(x, head=0.0005, tail=0.02):
    x = np.array(x, float)
    h, t = min(n(head), len(x) // 2), min(n(tail), len(x))
    if h:
        x[:h] *= 0.5 - 0.5 * np.cos(np.pi * np.arange(h) / h)
    if t:
        x[-t:] *= 0.5 + 0.5 * np.cos(np.pi * (np.arange(t) + 1) / t)
    return x


def smooth(x, frames):
    """Centred moving average."""
    c = np.concatenate([[0.0], np.cumsum(np.pad(x, (frames // 2, frames - frames // 2 - 1)))])
    return (c[frames:] - c[:-frames]) / frames


def onset(x, at=0.05):
    """First frame that belongs to the sound: a share of the peak, less a millisecond."""
    return max(0, int(np.argmax(np.abs(x) > np.abs(x).max() * at)) - n(0.001))


def trim(x, at=0.05, floor=-52.0):
    """Cut silence from both ends and normalise."""
    x = norm(x)
    x = x[onset(x, at) :]
    e = np.sqrt(np.maximum(smooth(x * x, 480), 0.0))
    live = np.nonzero(e > e.max() * db(floor))[0]
    return x[: live[-1] + 1] if len(live) else x


def length(x, seconds, tail=None):
    """At most this long, faded out."""
    x = x[: n(seconds)]
    return fade(x, 0.0, min(seconds, tail if tail is not None else seconds * 0.4))


def decay(x, t60, hold=0.0):
    """Shorten the ring: an extra exponential decay after `hold`."""
    t = np.maximum(np.arange(len(x)) / SR - hold, 0.0)
    return x * np.exp(-6.9 * t / t60)


def shape(x, points):
    """Piecewise linear gain over seconds."""
    t = np.arange(len(x)) / SR
    return x * np.interp(t, [p[0] for p in points], [p[1] for p in points])


def speed(x, ratio):
    """Play faster (above 1) or slower."""
    if abs(ratio - 1) < 1e-6:
        return x
    return follow(x, np.full(int(len(x) / ratio), float(ratio)))


def bend(x, points, seconds):
    """Play for `seconds`, or until the source ends, at a speed that moves through
    (share of the result, ratio)."""
    at = np.linspace(0.0, 1.0, n(seconds))
    steps = np.interp(at, [p[0] for p in points], [p[1] for p in points])
    return follow(x, smooth(np.pad(steps, 960, mode="edge"), 960)[960:-960])


def follow(x, steps):
    """Read `x` moving on by `steps` source frames for each frame written."""
    top = steps.max()
    if top > 1.001:
        x = lp(x, 0.47 * SR / top, 6)
    up = signal.resample_poly(x, 4, 1)
    at = np.cumsum(steps) - steps[0]
    at = at[at < len(x) - 2]
    return np.interp(at * 4, np.arange(len(up)), up)


def semis(k):
    return 2.0 ** (k / 12.0)


def layer(*parts):
    """Add (sound, seconds, dB) together; each sound comes in at peak 1."""
    end = max(n(at) + len(x) for x, at, _ in parts)
    out = np.zeros(end)
    for x, at, g in parts:
        out[n(at) : n(at) + len(x)] += norm(x) * db(g)
    return out


def warm(x, drive):
    return np.tanh(norm(x) * drive)


def limit(x, crest):
    """Hold peaks to `crest` dB above the loudest 50 ms, with 1.5 ms of look-ahead."""
    e = np.sqrt(smooth(x * x, 2400).max())
    top = e * db(crest)
    w = n(0.0015)
    held = maximum_filter1d(np.abs(x), 2 * w + 1)
    gain = np.minimum(1.0, top / np.maximum(held, 1e-9))
    k = np.hanning(2 * w + 1)
    gain = np.convolve(np.pad(gain, w, mode="edge"), k / k.sum(), "valid")
    return x * gain


# Loudness weighting of ITU-R BS.1770 at 48 kHz.
K1 = ([1.53512485958697, -2.69169618940638, 1.19839281085285], [1.0, -1.69065929318241, 0.73248077421585])
K2 = ([1.0, -2.0, 1.0], [1.0, -1.99004745483398, 0.99007225036621])


def weigh(x):
    return signal.lfilter(*K2, signal.lfilter(*K1, x))


def loud(x, window=0.1):
    """Loudest 100 ms, weighted: works for clips far too short for a loudness meter."""
    w = n(window)
    y = weigh(np.concatenate([x, np.zeros(w)])) ** 2
    c = np.concatenate([[0.0], np.cumsum(y)])
    return -0.691 + 10 * np.log10(max((c[w:] - c[:-w]).max() / w, 1e-12))


def pitch_of(x, lo=50.0, hi=2000.0):
    """Fundamental of a held or plucked note, in Hz, from its first half second or so."""
    s = x[n(0.06) : n(0.7)]
    s = s * np.hanning(len(s))
    size = 1 << 18
    mag = np.abs(np.fft.rfft(s, size))
    f = np.fft.rfftfreq(size, 1 / SR)
    # Product of the spectrum with its own halves and thirds.
    logs = np.log(mag + mag.max() * 1e-4)
    k = np.arange(int(lo * size / SR), int(hi * size / SR))
    score = logs[k] * 2 + sum(logs[k * h] for h in (2, 3, 4))
    return f[k[np.argmax(score)]]
