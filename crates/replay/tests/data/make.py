"""Makes the small streams for the tests: python make.py <ffmpeg> <empty work folder>

Each packet in a .stream file is: length (u32), pts, dts (i32, ticks of 1/90000), key (u8), data. All little endian.
Pictures are 64x64 at 30 per second, with a key frame every 10. The sound is a quiet tone.
"""
import json, os, re, struct, subprocess, sys

FFMPEG, WORK = sys.argv[1], sys.argv[2]
FFPROBE = re.sub(r"ffmpeg(\.exe)?$", r"ffprobe\1", FFMPEG)
# FFmpeg believes the stream more than the MP4 around it.
COLOURS = ["-color_primaries", "bt709", "-color_trc", "bt709", "-colorspace", "bt709", "-color_range", "tv"]
HERE = os.path.dirname(os.path.abspath(__file__))


def run(*args):
    subprocess.run([FFMPEG, "-v", "error", "-y", *args], check=True)


def packets(path):
    out = subprocess.run([FFPROBE, "-v", "error", "-show_packets", "-of", "json", path], check=True, capture_output=True)
    return json.loads(out.stdout)["packets"]


def save(name, parts, times):
    assert len(parts) == len(times), (name, len(parts), len(times))
    with open(os.path.join(HERE, name), "wb") as file:
        for data, (pts, dts, key) in zip(parts, times):
            file.write(struct.pack("<IiiB", len(data), pts, dts, key) + data)


def ticks(value):
    return round(float(value) * 90000)


def video(name, raw, split, *codec):
    source = ["-f", "lavfi", "-i", "testsrc2=size=64x64:rate=30:duration=1", *codec, *COLOURS]
    timed, stream = os.path.join(WORK, name + ".mp4"), os.path.join(WORK, name + "." + raw)
    run(*source, timed)
    run(*source, stream)
    times = [(ticks(p["pts_time"]), ticks(p["dts_time"]), "K" in p["flags"]) for p in packets(timed)]
    with open(stream, "rb") as file:
        save(name + ".stream", split(file.read()), times)


def at(marker):
    """Cuts in front of every marker, which starts each picture."""
    return lambda data: [marker + part for part in data.split(marker)[1:]]


def obu(data):
    parts, i = [], 0
    while i < len(data):
        start, size, shift = i, 0, 0
        i += 1 + (data[i] >> 2 & 1)
        while True:
            size |= (data[i] & 127) << shift
            shift += 7
            i += 1
            if not data[i - 1] & 128:
                break
        i += size
        if data[start] >> 3 & 15 == 2:
            parts.append(b"")
        parts[-1] += data[start:i]
    return parts


def adts(data):
    parts, i = [], 0
    while i < len(data):
        size = (data[i + 3] & 3) << 11 | data[i + 4] << 3 | data[i + 5] >> 5
        parts.append(data[i + 7 : i + size])
        i += size
    return parts


def ogg(data):
    parts, i, open_part = [], 0, b""
    while i < len(data):
        count = data[i + 26]
        at = i + 27 + count
        for size in data[i + 27 : i + 27 + count]:
            open_part += data[at : at + size]
            at += size
            if size < 255:
                parts.append(open_part)
                open_part = b""
        i = at
    return parts


video("h264", "h264", at(b"\0\0\0\1\x09"), "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "42",
      "-x264-params", "keyint=10:min-keyint=10:scenecut=0:bframes=2:b-adapt=0:aud=1:open-gop=0")
video("hevc", "hevc", at(b"\0\0\0\1\x46\1"), "-c:v", "libx265", "-pix_fmt", "yuv420p", "-crf", "45",
      "-x265-params", "keyint=10:min-keyint=10:scenecut=0:bframes=2:b-adapt=0:aud=1:open-gop=0:repeat-headers=1:info=0:log-level=1")
video("av1", "obu", obu, "-c:v", "libaom-av1", "-pix_fmt", "yuv420p", "-crf", "60", "-cpu-used", "8", "-g", "10", "-keyint_min", "10")

tone = ["-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000:duration=1", "-ac", "1"]
path = os.path.join(WORK, "sound.aac")
run(*tone, "-c:a", "aac", "-b:a", "24k", path)
with open(path, "rb") as file:
    parts = adts(file.read())
save("aac.stream", parts, [(i * 1920, i * 1920, True) for i in range(len(parts))])
path = os.path.join(WORK, "sound.ogg")
run(*tone, "-c:a", "libopus", "-b:a", "16k", path)
with open(path, "rb") as file:
    parts = ogg(file.read())
# The first packet is OpusHead, which becomes the header of the stream, and the second is a comment.
save("opus.stream", [parts[0]] + parts[2:], [(0, 0, False)] + [(i * 1800, i * 1800, True) for i in range(len(parts) - 2)])
