#!/bin/bash
# Does with a new FFmpeg what the app does with it. Usage: check.sh <path of ffmpeg>
# There is no graphics card on the computers that build it, so those encoders are only looked up.
set -euo pipefail
F=$1
W=$(mktemp -d)
trap 'rm -rf "$W"' EXIT
cd "$W"
run() { echo "+ $*" >&2; "$F" -hide_banner -nostdin -v warning -y "$@"; }

"$F" -version | head -1
"$F" -hide_banner -encoders | grep -E 'nvenc|amf|qsv|videotoolbox|vaapi' || true
if "$F" -version | grep -q snapclutch && "$F" -hide_banner -protocols | grep -qE '^ *(http|tcp|tls)$'; then echo "it can reach the network"; exit 1; fi

run -f lavfi -i testsrc2=s=640x360:r=60:d=4 -f lavfi -i sine=440:r=48000:d=4 \
  -c:v libx264 -preset superfast -g 60 -c:a aac -movflags +faststart source.mp4
# Fitting: two passes, then the comparison.
for pass in 1 2; do
  out=$([ $pass = 1 ] && echo "-f null -" || echo "small.mp4")
  run -an -i source.mp4 -vf fps=30,scale=426:240:flags=lanczos,setsar=1,format=yuv420p \
    -c:v libx264 -preset slow -b:v 200k -pass $pass -passlogfile log $out
done
"$F" -hide_banner -nostdin -an -i small.mp4 -an -i source.mp4 -filter_complex \
  "[0:v]scale=640:360:flags=bicubic,setpts=N/TB[a];[1:v]select='not(mod(n,2))',setpts=N/TB[b];[a][b]libvmaf=n_threads=2" \
  -f null - 2>&1 | grep 'VMAF score'
run -an -i source.mp4 -vf select='not(mod(n\,2))',split,ssim -f null -
# Sounds, pictures, and raw data through pipes.
run -i source.mp4 -filter_complex "[0:a]volume=0.5,asplit[a][b];[a][b]amix=inputs=2:normalize=0,alimiter=limit=0.97:level=0:latency=1[m]" \
  -map 0:v -map "[m]" -c:v copy -c:a aac mixed.mp4
run -discard nokey -skip_frame nokey -an -i source.mp4 \
  -vf fps=2:start_time=0,scale=-2:72:out_range=pc,format=yuvj420p,tpad=stop_mode=clone:stop=8,tile=8x1 \
  -frames:v 1 -c:v mjpeg -f image2pipe pipe:1 > strip.jpg
run -i source.mp4 -frames:v 1 shot.png
run -i shot.png -quality 90 shot.webp
run -i shot.webp -f rawvideo -pix_fmt rgba pipe:1 | run -f rawvideo -pixel_format rgba -video_size 640x360 -i pipe:0 -f framecrc pipe:1 | tail -1
# The other codecs, there and back.
run -an -i source.mp4 -c:v libsvtav1 -preset 10 -crf 40 av1.mp4
run -i av1.mp4 -f null -
run -vn -i source.mp4 -c:a libopus sound.ogg
run -vn -i source.mp4 -c:a libmp3lame sound.mp3
run -i sound.ogg -i sound.mp3 -filter_complex amix -f f32le pipe:1 | wc -c
for file in small.mp4 mixed.mp4 strip.jpg shot.png shot.webp av1.mp4 sound.ogg sound.mp3; do
  [ -s "$file" ] || { echo "$file is empty"; exit 1; }
done
echo "all good"
