#!/bin/bash
# Builds the FFmpeg that Snapclutch fetches on its first start: one program with only what the app uses.
# Usage: build.sh windows-x86_64 | linux-x86_64 | macos-aarch64 | macos-x86_64
# Windows is built on Linux with MinGW. The result is dist/ffmpeg-<system>.zip and its checksum.
set -euo pipefail

SYSTEM=${1:?which system?}
HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=${BUILD_ROOT:-$PWD/ffmpeg-build}
WORK=$ROOT/work/$SYSTEM PREFIX=$ROOT/prefix/$SYSTEM DIST=${DIST:-$PWD/dist}
JOBS=$(nproc 2>/dev/null || sysctl -n hw.ncpu)
mkdir -p "$ROOT/download" "$WORK" "$PREFIX/lib/pkgconfig" "$PREFIX/include" "$DIST"

# Nothing from the building computer may get into the result, so only our own folder is searched.
export PKG_CONFIG_LIBDIR=$PREFIX/lib/pkgconfig PKG_CONFIG_PATH=
export CFLAGS="-O2 -ffunction-sections -fdata-sections" CXXFLAGS="-O2 -ffunction-sections -fdata-sections"

CROSS=() CMAKE=() MESON=() HOST=
case $SYSTEM in
  windows-x86_64)
    TOOLS=x86_64-w64-mingw32
    HOST=--host=$TOOLS
    CMAKE=(-DCMAKE_SYSTEM_NAME=Windows -DCMAKE_SYSTEM_PROCESSOR=x86_64 -DCMAKE_C_COMPILER=$TOOLS-gcc-posix
      -DCMAKE_CXX_COMPILER=$TOOLS-g++-posix -DCMAKE_RC_COMPILER=$TOOLS-windres
      -DCMAKE_FIND_ROOT_PATH=/usr/$TOOLS -DCMAKE_FIND_ROOT_PATH_MODE_PROGRAM=NEVER)
    cat > "$WORK/meson.txt" <<END
[binaries]
c = '$TOOLS-gcc-posix'
cpp = '$TOOLS-g++-posix'
ar = '$TOOLS-ar'
strip = '$TOOLS-strip'
windres = '$TOOLS-windres'
nasm = 'nasm'
pkg-config = 'pkg-config'
[host_machine]
system = 'windows'
cpu_family = 'x86_64'
cpu = 'x86_64'
endian = 'little'
END
    MESON=(--cross-file "$WORK/meson.txt")
    export CC=$TOOLS-gcc-posix CXX=$TOOLS-g++-posix AR=$TOOLS-ar RANLIB=$TOOLS-ranlib
    CROSS=(--enable-cross-compile --target-os=mingw32 --arch=x86_64 --cross-prefix=$TOOLS-
      --cc=$TOOLS-gcc-posix --cxx=$TOOLS-g++-posix --pkg-config=pkg-config)
    ;;
  linux-x86_64) export CC=gcc CXX=g++ ;;
  macos-*)
    # The oldest system that Tauri's web view and ScreenCaptureKit leave us with.
    export MACOSX_DEPLOYMENT_TARGET=12.3 CC=clang CXX=clang++
    ;;
  *) echo "unknown system $SYSTEM" >&2; exit 2 ;;
esac

checksum() { if command -v sha256sum >/dev/null; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -d' ' -f1; }

# Sets VERSION and goes into the unpacked source.
open_source() {
  local line name sum address file folder
  line=$(grep -E "^$1 " "$HERE/sources.txt")
  read -r name VERSION sum address <<< "$line"
  file=$ROOT/download/$name-$VERSION.${address##*.tar.}
  [ -f "$file" ] || curl -fsSL --retry 5 --retry-all-errors -o "$file" "$address"
  if [ "$(checksum "$file")" != "$sum" ]; then
    echo "$name has the wrong checksum: $(checksum "$file")" >&2
    rm -f "$file"
    exit 1
  fi
  folder=$WORK/$name
  rm -rf "$folder" && mkdir -p "$folder"
  tar xf "$file" -C "$folder" --strip-components=1
  cd "$folder"
}

with_cmake() {
  cmake -S . -B out -G Ninja -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX="$PREFIX" \
    -DCMAKE_INSTALL_LIBDIR=lib -DBUILD_SHARED_LIBS=OFF -DCMAKE_POSITION_INDEPENDENT_CODE=ON \
    -DCMAKE_POLICY_VERSION_MINIMUM=3.5 ${CMAKE[@]+"${CMAKE[@]}"} "$@"
  cmake --build out -j "$JOBS"
  cmake --install out
}

with_meson() {
  local folder=$1
  shift
  meson setup out "$folder" --prefix "$PREFIX" --libdir lib --buildtype release --default-library static \
    ${MESON[@]+"${MESON[@]}"} "$@"
  ninja -C out -j "$JOBS" install
}

with_configure() {
  ./configure --prefix="$PREFIX" --enable-static --disable-shared --with-pic $HOST "$@"
  make -j "$JOBS"
  make install
}

open_source zlib
if [ "$SYSTEM" = windows-x86_64 ]; then
  make -f win32/Makefile.gcc -j "$JOBS" PREFIX=$TOOLS- CC="$CC" CFLAGS="$CFLAGS" libz.a
  cp libz.a "$PREFIX/lib/" && cp zlib.h zconf.h "$PREFIX/include/"
  sed -e "s|@prefix@|$PREFIX|; s|@exec_prefix@|$PREFIX|; s|@libdir@|$PREFIX/lib|; s|@sharedlibdir@|$PREFIX/lib|" \
    -e "s|@includedir@|$PREFIX/include|; s|@VERSION@|$VERSION|" zlib.pc.in > "$PREFIX/lib/pkgconfig/zlib.pc"
else
  CFLAGS="$CFLAGS -fPIC" ./configure --prefix="$PREFIX" --static
  make -j "$JOBS" libz.a && make install
fi

open_source x264
./configure --prefix="$PREFIX" --enable-static --enable-pic --disable-cli --disable-opencl --disable-avs \
  --disable-swscale --disable-lavf --disable-ffms --disable-gpac --disable-lsmash --bit-depth=8 \
  $([ "$SYSTEM" = windows-x86_64 ] && echo "$HOST --cross-prefix=$TOOLS-")
make -j "$JOBS" && make install

open_source svtav1
with_cmake -DBUILD_APPS=OFF -DBUILD_TESTING=OFF -DSVT_AV1_LTO=OFF -DENABLE_AVX512=OFF -DREPRODUCIBLE_BUILDS=ON

open_source dav1d
with_meson . -Denable_tools=false -Denable_tests=false -Denable_examples=false

open_source vmaf
with_meson libvmaf -Denable_tests=false -Denable_docs=false -Denable_avx512=false -Dbuilt_in_models=true

open_source opus
with_configure --disable-doc --disable-extra-programs --disable-hardening

open_source lame
with_configure --disable-frontend --disable-decoder --disable-gtktest

open_source webp
with_configure --disable-libwebpdemux --disable-libwebpextras --disable-gl --disable-sdl --disable-png \
  --disable-jpeg --disable-tiff --disable-gif

# What the graphics cards need. Only headers and loaders: the real code is part of the drivers.
HARDWARE=() LIBS=
if [ "${SYSTEM%%-*}" != macos ]; then
  open_source nvcodec
  make PREFIX="$PREFIX" install
  open_source vpl
  with_cmake -DBUILD_TESTS=OFF -DBUILD_EXAMPLES=OFF -DINSTALL_EXAMPLES=OFF -DINSTALL_DEV=ON
  HARDWARE+=(--enable-ffnvcodec --enable-nvenc --enable-nvdec --enable-cuvid --enable-cuda-llvm --enable-libvpl
    --enable-hwaccel="$(echo {h264,hevc,av1,vp9}_nvdec | tr ' ' ,)"
    --enable-encoder=h264_nvenc,hevc_nvenc,av1_nvenc,h264_qsv,hevc_qsv,av1_qsv
    --enable-decoder=h264_qsv,hevc_qsv,av1_qsv,vp9_qsv
    --enable-filter=scale_cuda,hwupload_cuda,scale_qsv,vpp_qsv)
fi
case $SYSTEM in
  windows-x86_64)
    open_source amf
    mkdir -p "$PREFIX/include/AMF"
    cp -r AMF/. "$PREFIX/include/AMF/"
    HARDWARE+=(--enable-amf --enable-d3d11va --enable-dxva2
      --enable-hwaccel="$(echo {h264,hevc,av1,vp9}_{d3d11va,d3d11va2,dxva2} | tr ' ' ,)"
      --enable-encoder=h264_amf,hevc_amf,av1_amf --enable-filter=scale_d3d11)
    LIBS="-static -static-libgcc -static-libstdc++"
    ;;
  linux-x86_64)
    # Without VAAPI's library the program must still start, so it is only opened when somebody asks for it.
    open_source implib
    for library in va va-drm; do
      python3 implib-gen.py --target x86_64-linux-gnu --outdir "$WORK" \
        "/usr/lib/x86_64-linux-gnu/lib$library.so.2"
      gcc -c -fPIC -O2 -o "$WORK/$library-init.o" "$WORK/lib$library.so.2.init.c"
      gcc -c -fPIC -o "$WORK/$library-tramp.o" "$WORK/lib$library.so.2.tramp.S"
      ar rcs "$PREFIX/lib/lib$library.a" "$WORK/$library-init.o" "$WORK/$library-tramp.o"
      sed -e "s|^libdir=.*|libdir=$PREFIX/lib|" -e "/^Requires.private/d" -e "s|^Libs:.*|Libs: -L$PREFIX/lib -l$library -ldl|" \
        "/usr/lib/x86_64-linux-gnu/pkgconfig/lib$library.pc" > "$PREFIX/lib/pkgconfig/lib$library.pc"
    done
    cp -r /usr/include/va "$PREFIX/include/"
    HARDWARE+=(--enable-vaapi --enable-hwaccel="$(echo {h264,hevc,av1,vp9}_vaapi | tr ' ' ,)"
      --enable-encoder=h264_vaapi,hevc_vaapi,av1_vaapi --enable-filter=scale_vaapi)
    LIBS="-static-libgcc -static-libstdc++ -ldl"
    ;;
  macos-*)
    HARDWARE+=(--enable-videotoolbox --enable-encoder=h264_videotoolbox,hevc_videotoolbox
      --enable-hwaccel="$(echo {h264,hevc,av1,vp9}_videotoolbox | tr ' ' ,)" --enable-filter=scale_vt)
    CROSS=(--cc=clang --cxx=clang++)
    ;;
esac

list() { tr -s ' \n' ',' <<< "$*" | sed 's/^,//; s/,$//'; }

DECODERS=$(list h264 hevc vp8 vp9 libdav1d av1 mpeg4 mpeg1video mpeg2video h263 flv msmpeg4v2 msmpeg4v3 wmv1 wmv2 wmv3 \
  vc1 theora prores dnxhd ffv1 huffyuv utvideo qtrle cfhd rawvideo mjpeg png apng gif webp bmp tiff \
  aac aac_latm mp3float mp3 opus vorbis flac alac ac3 eac3 dca truehd wmav1 wmav2 wmapro amrnb amrwb \
  adpcm_ima_wav adpcm_ima_qt adpcm_ms \
  pcm_s16le pcm_s16be pcm_s24le pcm_s24be pcm_s32le pcm_f32le pcm_f64le pcm_u8 pcm_alaw pcm_mulaw wrapped_avframe)
ENCODERS=$(list libx264 libsvtav1 aac libopus libmp3lame mjpeg png libwebp rawvideo wrapped_avframe \
  flac pcm_s16le pcm_f32le)
DEMUXERS=$(list mov matroska avi flv mpegts mpegps asf ogg wav w64 aiff mp3 aac flac ac3 eac3 amr caf \
  h264 hevc av1 obu ivf mjpeg gif apng image2 image2pipe image_png_pipe image_jpeg_pipe image_webp_pipe \
  image_bmp_pipe image_tiff_pipe rawvideo pcm_f32le pcm_s16le concat)
MUXERS=$(list mp4 mov ipod matroska webm mp3 ogg opus wav flac adts image2 image2pipe webp rawvideo \
  pcm_f32le pcm_s16le framecrc null)
PARSERS=$(list h264 hevc vp8 vp9 av1 mpeg4video mpegvideo h263 vc1 mjpeg png webp gif bmp \
  aac aac_latm mpegaudio opus vorbis flac ac3 dca amr)
BSFS=$(list h264_mp4toannexb hevc_mp4toannexb aac_adtstoasc extract_extradata vp9_superframe \
  vp9_superframe_split av1_frame_merge av1_frame_split av1_metadata h264_metadata hevc_metadata null)
# Some of these are never named in the code: FFmpeg adds them by itself to cut, to turn and to convert.
FILTERS=$(list scale fps format setsar setpts trim atrim concat split asplit select ssim xpsnr libvmaf hstack \
  tile tpad crop pad overlay transpose hflip vflip rotate setparams null anull color testsrc2 anullsrc sine \
  showinfo hwupload hwdownload hwmap \
  aresample aformat asetpts volume amix alimiter pan atempo adelay apad aselect silencedetect)

# Two of the libraries are C++ and do not always say so.
RUNTIME=-lstdc++
[ "${SYSTEM%%-*}" = macos ] && RUNTIME=-lc++
for name in libvmaf vpl; do
  file=$PREFIX/lib/pkgconfig/$name.pc
  if [ -f "$file" ] && ! grep -q -- "$RUNTIME" "$file"; then
    grep -q '^Libs.private:' "$file" || echo 'Libs.private:' >> "$file"
    sed "s|^Libs.private:|Libs.private: $RUNTIME|" "$file" > "$file.new" && mv "$file.new" "$file"
  fi
done
if [ "${SYSTEM%%-*}" = linux ]; then
  # Where only this one is found, the C++ library becomes a part of the program.
  ln -sf "$(g++ -print-file-name=libstdc++.a)" "$PREFIX/lib/libstdc++.a"
fi

SHRINK=-Wl,--gc-sections
[ "${SYSTEM%%-*}" = macos ] && SHRINK=-Wl,-dead_strip

open_source ffmpeg
FFMPEG=$VERSION
./configure --prefix="$PREFIX" ${CROSS[@]+"${CROSS[@]}"} \
  --enable-gpl --enable-version3 --enable-static --disable-shared --pkg-config-flags=--static \
  --extra-version=snapclutch --disable-autodetect --disable-everything --disable-network --disable-doc \
  --disable-debug --disable-ffplay --disable-ffprobe \
  --extra-cflags="-I$PREFIX/include $CFLAGS" --extra-ldflags="-L$PREFIX/lib $SHRINK" --extra-libs="$LIBS" \
  --enable-zlib --enable-libx264 --enable-libsvtav1 --enable-libdav1d --enable-libvmaf --enable-libopus \
  --enable-libmp3lame --enable-libwebp --enable-protocol=file,pipe,fd --enable-indev=lavfi \
  --enable-decoder="$DECODERS" --enable-encoder="$ENCODERS" --enable-demuxer="$DEMUXERS" \
  --enable-muxer="$MUXERS" --enable-parser="$PARSERS" --enable-bsf="$BSFS" --enable-filter="$FILTERS" \
  "${HARDWARE[@]}" || { tail -40 ffbuild/config.log; exit 1; }

# A wrong name in the lists above is only a warning for configure.
missing=0
for encoder in ${ENCODERS//,/ }; do
  grep -qi "^#define CONFIG_${encoder}_ENCODER 1" config_components.h || { echo "no encoder $encoder"; missing=1; }
done
for decoder in ${DECODERS//,/ }; do
  grep -qi "^#define CONFIG_${decoder}_DECODER 1" config_components.h || { echo "no decoder $decoder"; missing=1; }
done
for filter in ${FILTERS//,/ }; do
  grep -qi "^#define CONFIG_${filter}_FILTER 1" config_components.h || { echo "no filter $filter"; missing=1; }
done
for part in "${HARDWARE[@]}"; do
  case $part in
    --enable-encoder=* | --enable-filter=* | --enable-hwaccel=*)
      kind=${part#--enable-} && kind=${kind%%=*}
      for name in $(tr ',' ' ' <<< "${part#*=}"); do
        grep -qi "^#define CONFIG_${name}_$kind 1" config_components.h || { echo "no $kind $name"; missing=1; }
      done
      ;;
  esac
done
[ $missing = 0 ] || exit 1

make -j "$JOBS" ffmpeg$([ "$SYSTEM" = windows-x86_64 ] && echo .exe)

PROGRAM=ffmpeg
[ "$SYSTEM" = windows-x86_64 ] && PROGRAM=ffmpeg.exe
case $SYSTEM in
  windows-*) $TOOLS-strip "$PROGRAM" ;;
  *) strip "$PROGRAM" ;;
esac
# Apple's own chips refuse programs without a signature. This one needs no certificate.
case $SYSTEM in macos-*) codesign --force --sign - "$PROGRAM" ;; esac

ARCHIVE=$DIST/ffmpeg-$SYSTEM.zip
rm -f "$ARCHIVE"
zip -9 -j "$ARCHIVE" "$PROGRAM"
echo "$FFMPEG" > "$DIST/version.txt"
echo "$(checksum "$ARCHIVE")  $(basename "$ARCHIVE")" > "$ARCHIVE.sha256"
ls -l "$PROGRAM" "$ARCHIVE"
