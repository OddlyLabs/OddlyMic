"""Inspect only an explicitly supplied synthetic mono 48 kHz diagnostic WAV.

No network, microphone, or third-party dependency. Does not alter the WAV.
The phase-step estimate is for the driver's known 440 Hz test tone only.
"""
import argparse
import array
import cmath
import json
import math
from pathlib import Path
import struct
import sys


def load_wav(path):
    raw = path.read_bytes()
    if raw[:4] != b"RIFF" or raw[8:12] != b"WAVE":
        raise ValueError("Expected a RIFF WAVE file")
    pos, fmt, data = 12, None, None
    while pos + 8 <= len(raw):
        name, length = struct.unpack_from("<4sI", raw, pos)
        pos += 8
        if pos + length > len(raw):
            raise ValueError("Truncated WAVE chunk")
        if name == b"fmt ":
            if length < 16:
                raise ValueError("Truncated format chunk")
            fmt = struct.unpack_from("<HHIIHH", raw, pos)
            if fmt[0] == 0xfffe:
                # hound emits WAVE_FORMAT_EXTENSIBLE for its float output.
                float_guid = bytes.fromhex("0300000000001000800000aa00389b71")
                if length < 40 or raw[pos + 24:pos + 40] != float_guid:
                    raise ValueError("Expected IEEE float extensible format")
                if struct.unpack_from("<H", raw, pos + 18)[0] != 32:
                    raise ValueError("Expected 32 valid bits")
                fmt = (3, *fmt[1:])
        elif name == b"data":
            data = raw[pos:pos + length]
        pos += length + (length & 1)
    if fmt != (3, 1, 48000, 192000, 4, 32) or data is None or len(data) % 4:
        raise ValueError("Expected the self-test's float32 / mono / 48 kHz WAV")
    samples = array.array("f")
    samples.frombytes(data)
    if sys.byteorder != "little":
        samples.byteswap()
    if not all(math.isfinite(value) for value in samples):
        raise ValueError("Nonfinite samples")
    return samples


def phase_at(samples, center, start, end):
    # Fit y = a*sin(w*n) + b*cos(w*n) over a short adjacent window.
    ss = cc = sc = ys = yc = 0.0
    for index in range(start, end):
        phase = (index - center) * math.tau * 440 / 48000
        s, c = math.sin(phase), math.cos(phase)
        ss += s * s
        cc += c * c
        sc += s * c
        ys += samples[index] * s
        yc += samples[index] * c
    determinant = ss * cc - sc * sc
    return cmath.phase(complex((ys * cc - yc * sc) / determinant,
                               (yc * ss - ys * sc) / determinant))


def analyze(path, seconds):
    samples = load_wav(path)
    if len(samples) < seconds * 48000:
        raise ValueError("Capture shorter than the requested test")
    start, end = 48000, (seconds - 1) * 48000
    windows = []
    for second in range(1, seconds - 1):
        block = samples[second * 48000:(second + 1) * 48000]
        windows.append({
            "second": second,
            "rms": math.sqrt(sum(x * x for x in block) / len(block)),
            "positive_crossings": sum(a <= 0 < b for a, b in zip(block, block[1:])),
            "max_step": max(abs(b - a) for a, b in zip(block, block[1:])),
        })
    jumps = [index for index in range(start + 1, end)
             if abs(samples[index] - samples[index - 1]) >= 0.08]
    events = []
    for index in jumps[:200]:
        before = phase_at(samples, index, index - 200, index - 10)
        after = phase_at(samples, index, index + 10, index + 200)
        delta = (after - before + math.pi) % math.tau - math.pi
        events.append({"sample": index, "time_seconds": index / 48000,
                       "step": samples[index] - samples[index - 1],
                       "phase_shift_cycles_modulo_one": delta / math.tau})
    return {"file": str(path.resolve()), "sample_count": len(samples),
            "windows": windows, "jump_count": len(jumps), "jumps": events,
            "note": "Phase shift is modulo a 440 Hz cycle, not proof of the number or cause of missing samples."}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("wav", type=Path)
    parser.add_argument("--seconds", type=int, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    if not 4 <= args.seconds <= 300:
        parser.error("--seconds must be 4..300")
    result = analyze(args.wav, args.seconds)
    with args.out.open("x", encoding="utf-8") as output:
        json.dump(result, output, indent=2)
        output.write("\n")
    print(f"{args.wav.name}: {len(result['windows'])} windows, {result['jump_count']} discontinuities; {args.out}")
