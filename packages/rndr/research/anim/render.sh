#!/bin/zsh
# Renders every scene to 1080p60 MP4 in ../videos/, then joins them into ../videos/all-explainers.mp4 with chapters.
set -e
cd "${0:A:h}"; mkdir -p ../videos
scenes=(QuadOverdraw PartialPrepass DitherLOD StencilLighting MSAACoverage TemporalGhosting)
for s in ${@:-$scenes}; do
  manim -qh --disable_caching -v WARNING --progress_bar none scenes.py $s
  cp media/videos/scenes/1080p60/$s.mp4 ../videos/$s.mp4
  echo "$s -> videos/$s.mp4"
done
# combined video with one chapter per scene
: > list.txt; meta=";FFMETADATA1"; t=0
for s in $scenes; do
  echo "file '../videos/$s.mp4'" >> list.txt
  d=$(ffprobe -v error -show_entries format=duration -of csv=p=0 ../videos/$s.mp4)
  e=$(printf "%.0f" $(echo "($t+$d)*1000" | bc))
  meta+=$'\n[CHAPTER]\nTIMEBASE=1/1000\n'"START=$(printf "%.0f" $(echo "$t*1000" | bc))"$'\n'"END=$e"$'\n'"title=$s"
  t=$(echo "$t+$d" | bc)
done
print -r -- "$meta" > chapters.txt
ffmpeg -loglevel error -y -f concat -safe 0 -i list.txt -i chapters.txt -map_metadata 1 -c copy ../videos/all-explainers.mp4
rm list.txt chapters.txt
echo "combined -> videos/all-explainers.mp4"
