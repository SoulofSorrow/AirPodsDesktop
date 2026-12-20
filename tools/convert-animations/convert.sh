#!/usr/bin/env bash
# Converts the chroma-matte AVI renders and still pictures of the Qt version into the web assets
# under public/. See docs/assets.md.
#
#   tools/convert-animations/convert.sh SOURCE_RESOURCE_DIR PUBLIC_DIR
set -euo pipefail

if [[ $# -ne 2 ]]; then
    echo "usage: $0 SOURCE_RESOURCE_DIR PUBLIC_DIR" >&2
    exit 2
fi
source_dir="$(cd "$1" && pwd)"
public_dir="$2"
tool_dir="$(cd "$(dirname "$0")" && pwd)"

for tool in ffmpeg ffprobe pkg-config g++; do
    command -v "$tool" >/dev/null || { echo "ERROR: $tool is required" >&2; exit 1; }
done

# Height of the rendered videos. The popup shows them about 150 px high, so this covers 2x DPI.
readonly HEIGHT=300
# VP9 quality (lower is better and bigger).
readonly CRF=42

knockout="$(mktemp -d)/knockout"
trap 'rm -rf "$(dirname "$knockout")"' EXIT
# shellcheck disable=SC2046 # pkg-config prints several flags
g++ -std=c++20 -O2 -fPIC "$tool_dir/knockout.cpp" -o "$knockout" $(pkg-config --cflags --libs Qt6Gui)

mkdir -p "$public_dir/animations" "$public_dir/stills"

while IFS= read -r -d '' video; do
    relative="${video#"$source_dir/Video/"}"
    name="${relative%.avi}"
    output="$public_dir/animations/$name.webm"
    poster="$public_dir/animations/$name.webp"
    mkdir -p "$(dirname "$output")"

    size="$(ffprobe -v error -select_streams v:0 -show_entries stream=width,height -of csv=p=0 "$video")"
    width="${size%,*}"
    height="${size#*,}"
    echo "$name (${width}x$height)"

    ffmpeg -nostdin -v error -i "$video" -f rawvideo -pix_fmt rgba - \
        | "$knockout" "$width" "$height" \
        | ffmpeg -v error -y -f rawvideo -pix_fmt rgba -s "${width}x$height" -r 60 -i - \
            -vf "scale=-2:$HEIGHT:flags=lanczos" -c:v libvpx-vp9 -pix_fmt yuva420p \
            -b:v 0 -crf "$CRF" -deadline good -cpu-used 4 -row-mt 1 -auto-alt-ref 0 "$output"
    # The first frame, shown until the video plays.
    ffmpeg -nostdin -v error -y -c:v libvpx-vp9 -i "$output" -frames:v 1 -c:v libwebp -quality 80 "$poster"
done < <(find "$source_dir/Video" -name '*.avi' -print0 | sort -z)

while IFS= read -r -d '' picture; do
    relative="${picture#"$source_dir/Image/Still/"}"
    output="$public_dir/stills/${relative%.png}.webp"
    mkdir -p "$(dirname "$output")"
    ffmpeg -nostdin -v error -y -i "$picture" -c:v libwebp -quality 85 "$output"
done < <(find "$source_dir/Image/Still" -name '*.png' -print0 | sort -z)

echo "Done: $(du -sh "$public_dir/animations" | cut -f1) animations, $(du -sh "$public_dir/stills" | cut -f1) stills."
