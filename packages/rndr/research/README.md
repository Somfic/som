# Rendering research for rndr

Notes on what to change in rndr, distilled from graphics YouTubers, frame-analysis blogs and SIGGRAPH talks. Quotes are short paraphrases with timestamped links to the original videos; no transcripts are stored here.

- **[RNDR-ROADMAP.md](RNDR-ROADMAP.md)**: what to change in rndr, ordered, drawing on every source below
- [TRIA-COMPARISON.md](TRIA-COMPARISON.md): rndr pass by pass against Threat Interactive's positions
- [RENDERING-PHILOSOPHY.md](RENDERING-PHILOSOPHY.md): Threat Interactive's rendering philosophy, phase by phase
- [acerola/PHILOSOPHY.md](acerola/PHILOSOPHY.md): Acerola
- [simondev/PHILOSOPHY.md](simondev/PHILOSOPHY.md): SimonDev
- [sources/adrian-courreges.md](sources/adrian-courreges.md): Adrian Courrèges' graphics studies
- [sources/behind-the-pretty-frames.md](sources/behind-the-pretty-frames.md): Behind the Pretty Frames
- [sources/fabien-sanglard.md](sources/fabien-sanglard.md): Fabien Sanglard
- [sources/siggraph-advances-2006-2015.md](sources/siggraph-advances-2006-2015.md) · [2016–2026](sources/siggraph-advances-2016-2025.md): SIGGRAPH Advances in Real-Time Rendering

## Explainer videos

`RENDERING-PHILOSOPHY.md` links to Manim animations in `videos/`, which isn't checked in. To render them (needs `manim` and `ffmpeg`):

```sh
pip install manim
anim/render.sh            # all scenes, plus videos/all-explainers.mp4
anim/render.sh MSAACoverage
```

Nothing here has been measured in rndr yet; the roadmap says what to time before and after each change.
