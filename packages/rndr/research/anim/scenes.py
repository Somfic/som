"""Explanatory animations for RENDERING-PHILOSOPHY.md (original illustrations of general rendering concepts).

Render all:  ./render.sh
"""
import numpy as np
from manim import *

BG = "#14161a"
GOOD = "#4cc38a"
BAD = "#e5534b"
WARN = "#e0a33c"
INFO = "#58a6ff"
DIM = "#3a3f47"
config.background_color = BG


def title(scene, text, sub=None):
    t = Text(text, font_size=34, weight=BOLD).to_edge(UP, buff=0.35)
    grp = VGroup(t)
    if sub:
        s = Text(sub, font_size=20, color=GRAY_B).next_to(t, DOWN, buff=0.15)
        grp.add(s)
    scene.play(FadeIn(grp, shift=DOWN * 0.2), run_time=0.6)
    return grp


def pixel_grid(cols, rows, size, origin=ORIGIN):
    sq = VGroup(*[
        Square(size, stroke_width=1, stroke_color=DIM, fill_opacity=0)
        .move_to(origin + RIGHT * (c - (cols - 1) / 2) * size + DOWN * (r - (rows - 1) / 2) * size)
        for r in range(rows) for c in range(cols)
    ])
    return sq


def inside_tri(p, a, b, c):
    def s(p1, p2, p3):
        return (p1[0] - p3[0]) * (p2[1] - p3[1]) - (p2[0] - p3[0]) * (p1[1] - p3[1])
    d1, d2, d3 = s(p, a, b), s(p, b, c), s(p, c, a)
    neg = d1 < 0 or d2 < 0 or d3 < 0
    pos = d1 > 0 or d2 > 0 or d3 > 0
    return not (neg and pos)


class QuadOverdraw(Scene):
    """GPUs shade 2x2 quads: thin triangles pay for pixels they don't cover."""

    def show_case(self, grid, cols, rows, tris, label, shift_tex):
        polys = VGroup(*[Polygon(*t, stroke_color=WHITE, stroke_width=2, fill_opacity=0) for t in tris])
        self.play(Create(polys), run_time=0.8)
        covered = set()
        for i, sq in enumerate(grid):
            ctr = sq.get_center()
            if any(inside_tri(ctr, *t) for t in tris):
                covered.add(i)
        quads = {((i % cols) // 2, (i // cols) // 2) for i in covered}
        helpers = [i for i in range(len(grid))
                   if ((i % cols) // 2, (i // cols) // 2) in quads and i not in covered]
        # each triangle is rasterized on its own, so a quad shared by k triangles is shaded k times
        shaded = 0
        for t in tris:
            own = {((i % cols) // 2, (i // cols) // 2) for i, sq in enumerate(grid) if inside_tri(sq.get_center(), *t)}
            shaded += 4 * len(own)
        self.play(*[grid[i].animate.set_fill(GOOD, 0.75) for i in covered], run_time=0.7)
        self.play(*[grid[i].animate.set_fill(BAD, 0.6) for i in helpers], run_time=0.7)
        waste = 100 * (shaded - len(covered)) / shaded
        stats = VGroup(
            Text(label, font_size=24, weight=BOLD),
            Text(f"triangles: {len(tris)}", font_size=20),
            Text(f"pixels covered: {len(covered)}", font_size=20, color=GOOD),
            Text(f"pixel shader invocations: {shaded}", font_size=20),
            Text(f"wasted work: {waste:.0f}%", font_size=20, color=BAD),
        ).arrange(DOWN, aligned_edge=LEFT, buff=0.15).next_to(grid, RIGHT, buff=0.6).shift(shift_tex)
        self.play(FadeIn(stats), run_time=0.6)
        self.wait(1.6)
        return polys, stats

    def construct(self):
        title(self, "Quad overdraw", "Pixel shaders run in 2×2 quads — every quad a triangle touches is fully shaded")
        cols, rows, size = 12, 8, 0.55
        grid = pixel_grid(cols, rows, size, LEFT * 2.2 + DOWN * 0.4)
        quad_lines = VGroup()
        for c in range(0, cols + 1, 2):
            x = grid[0].get_left()[0] + c * size
            quad_lines.add(Line([x, grid[0].get_top()[1], 0], [x, grid[-1].get_bottom()[1], 0], stroke_width=3, color=GRAY))
        for r in range(0, rows + 1, 2):
            y = grid[0].get_top()[1] - r * size
            quad_lines.add(Line([grid[0].get_left()[0], y, 0], [grid[-1].get_right()[0], y, 0], stroke_width=3, color=GRAY))
        self.play(FadeIn(grid), Create(quad_lines), run_time=0.8)

        L, R = grid[0].get_left()[0], grid[-1].get_right()[0]
        T, B = grid[0].get_top()[1], grid[-1].get_bottom()[1]

        def P(u, v):
            return np.array([L + u * (R - L), T - v * (T - B), 0])

        # Case 1: a fan of thin sliver triangles (zigzag / micro-triangle mesh)
        # same rectangle, built as a zigzag strip of thin slivers
        slivers, us = [], np.linspace(0.05, 0.98, 9)
        for u0, u1 in zip(us[:-1], us[1:]):
            slivers += [[P(u0, 0.2), P(u0, 0.62), P(u1, 0.2)], [P(u0, 0.62), P(u1, 0.62), P(u1, 0.2)]]
        polys, stats = self.show_case(grid, cols, rows, slivers, "Zigzag strip of thin triangles", UP * 0.6)
        self.play(FadeOut(polys), FadeOut(stats), *[s.animate.set_fill(opacity=0) for s in grid], run_time=0.6)

        # Case 2: the same region covered by two large "max area" triangles
        big = [[P(0.05, 0.2), P(0.98, 0.2), P(0.05, 0.62)], [P(0.98, 0.2), P(0.98, 0.62), P(0.05, 0.62)]]
        polys, stats = self.show_case(grid, cols, rows, big, "Two large \"max area\" triangles", UP * 0.6)
        note = Text("Same surface, same pixels — far fewer shader invocations", font_size=22, color=GOOD).to_edge(DOWN, buff=0.3)
        self.play(FadeIn(note))
        self.wait(2)


class PartialPrepass(Scene):
    """A depth-only prepass of big occluders lets hardware Z reject hidden pixels before shading."""

    def construct(self):
        title(self, "Partial depth prepass", "Draw only big, simple occluders to depth first — then hidden pixels are never shaded")
        cols, rows, size = 16, 9, 0.42
        origin = DOWN * 0.45
        grid = pixel_grid(cols, rows, size, origin)
        self.play(FadeIn(grid), run_time=0.5)

        def region(c0, r0, c1, r1):
            return [r * cols + c for r in range(r0, r1) for c in range(c0, c1)]

        wall = set(region(3, 0, 10, 9))         # big close occluder
        building = set(region(6, 1, 15, 8))      # expensive material, mostly behind the wall
        foliage = set(region(0, 5, 4, 9))        # alpha-tested, small: not prepassed

        def cost_bar(label, value, maxv, color, y):
            lab = Text(label, font_size=18).move_to([-5.2, y, 0], aligned_edge=LEFT)
            bar = Rectangle(width=0.001 + 5 * value / maxv, height=0.28, fill_color=color, fill_opacity=0.85, stroke_width=0)
            bar.move_to([-1.3, y, 0], aligned_edge=LEFT)
            num = Text(f"{value} px shaded", font_size=16).next_to(bar, RIGHT, buff=0.15)
            return VGroup(lab, bar, num)

        # Without prepass: building drawn first, then wall overwrites it -> overdraw.
        step = Text("Without prepass (back-to-front worst case)", font_size=22, color=WARN).next_to(grid, UP, buff=0.15)
        self.play(FadeIn(step))
        self.play(*[grid[i].animate.set_fill(INFO, 0.7) for i in building], run_time=0.6)
        self.play(*[grid[i].animate.set_fill(GRAY_B, 0.8) for i in wall], run_time=0.6)
        over = building & wall
        self.play(*[Indicate(grid[i], color=BAD, scale_factor=1.0) for i in over], run_time=0.8)
        self.play(*[grid[i].animate.set_fill(GOOD, 0.7) for i in foliage - wall], run_time=0.5)
        no_pp = len(building) + len(wall) + len(foliage - wall)
        self.wait(0.6)
        self.play(FadeOut(step), *[s.animate.set_fill(opacity=0) for s in grid], run_time=0.5)

        # With partial prepass
        s1 = Text("1 · Prepass: wall → depth only (no textures, vertex-only)", font_size=22, color=WARN).next_to(grid, UP, buff=0.15)
        self.play(FadeIn(s1))
        self.play(*[grid[i].animate.set_fill(DIM, 0.9) for i in wall], run_time=0.6)
        s2 = Text("2 · Base pass: hidden building pixels fail the Z-test — skipped", font_size=22, color=WARN).move_to(s1)
        self.play(ReplacementTransform(s1, s2))
        visible_b = building - wall
        self.play(*[grid[i].animate.set_fill(INFO, 0.7) for i in visible_b],
                  *[grid[i].animate.set_stroke(BAD, 2) for i in over], run_time=0.7)
        s3 = Text("3 · Foliage (alpha-tested) only in base pass; wall shaded last", font_size=22, color=WARN).move_to(s2)
        self.play(ReplacementTransform(s2, s3))
        self.play(*[grid[i].animate.set_fill(GOOD, 0.7) for i in foliage - wall], run_time=0.5)
        self.play(*[grid[i].animate.set_fill(GRAY_B, 0.8) for i in wall], run_time=0.5)
        with_pp = len(visible_b) + len(wall) + len(foliage - wall)
        self.wait(0.5)

        self.play(FadeOut(grid), FadeOut(s3))
        bars = VGroup(
            cost_bar("No prepass", no_pp, no_pp, BAD, 0.3),
            cost_bar("Partial prepass", with_pp, no_pp, GOOD, -0.4),
        )
        self.play(FadeIn(bars, shift=UP * 0.2))
        note = Text("Prepassing alpha-tested foliage would sample textures twice — keep it out",
                    font_size=20, color=GRAY_B).to_edge(DOWN, buff=0.6)
        self.play(FadeIn(note))
        self.wait(2.2)


class TemporalGhosting(Scene):
    """Long-history accumulation leaves ghost trails; a two-frame blend does not."""

    def construct(self):
        title(self, "Temporal accumulation & ghosting", "A bright object moves one pixel per frame (no reprojection, for illustration)")
        n = 18
        size = 0.5

        def row(y):
            return VGroup(*[Square(size, stroke_width=1, stroke_color=DIM, fill_color=WHITE, fill_opacity=0)
                            .move_to([(i - (n - 1) / 2) * size + 1.1, y, 0]) for i in range(n)])

        rows = [row(1.2), row(0.0), row(-1.2)]
        labels = VGroup(
            Text("Current frame", font_size=20),
            Text("Long history (blend 10%)", font_size=20, color=BAD),
            Text("Two-frame blend", font_size=20, color=GOOD),
        )
        for lab, r in zip(labels, rows):
            lab.next_to(r, LEFT, buff=0.3)
        self.play(*[FadeIn(r) for r in rows], FadeIn(labels))
        frame_txt = Text("frame 0", font_size=20, color=GRAY_B).to_edge(DOWN, buff=0.5)
        self.add(frame_txt)

        hist = np.zeros(n)
        prev = np.zeros(n)
        for f in range(14):
            cur = np.zeros(n)
            cur[f + 2] = 1.0
            hist = cur.copy() if f == 0 else 0.1 * cur + 0.9 * hist
            two = cur if f == 0 else 0.5 * (cur + prev)
            prev = cur
            anims = []
            for r, vals in zip(rows, [cur, hist, two]):
                anims += [sq.animate.set_fill(opacity=float(min(1, v))) for sq, v in zip(r, vals)]
            new_txt = Text(f"frame {f}", font_size=20, color=GRAY_B).move_to(frame_txt)
            self.play(*anims, Transform(frame_txt, new_txt), run_time=0.35)
        note = Text("Long histories smear motion into trails; at 60 FPS a two-frame blend can't trail far",
                    font_size=20, color=GRAY_B).to_edge(DOWN, buff=0.5)
        self.play(FadeOut(frame_txt), FadeIn(note))
        self.wait(2.2)


class MSAACoverage(Scene):
    """MSAA tests coverage at several sample points but shades once per pixel."""

    def panel(self, origin, samples, name):
        cols, rows, size = 6, 6, 0.6
        grid = pixel_grid(cols, rows, size, origin)
        L, T = grid[0].get_left()[0], grid[0].get_top()[1]
        span = cols * size
        a = np.array([L - 0.2, T - span * 0.15, 0])
        b = np.array([L + span + 0.2, T - span * 0.85, 0])
        edge = Line(a, b, color=YELLOW, stroke_width=3)

        def below(p):  # surface is below/left of the edge
            return np.cross(b - a, p - a)[2] < 0

        dots, fills = VGroup(), []
        for sq in grid:
            ctr = sq.get_center()
            pts = [ctr + np.array([dx * size, dy * size, 0]) for dx, dy in samples]
            hit = [below(p) for p in pts]
            for p, h in zip(pts, hit):
                dots.add(Dot(p, radius=0.045, color=GOOD if h else GRAY))
            fills.append(sum(hit) / len(hit))
        lab = Text(name, font_size=22, weight=BOLD).next_to(grid, UP, buff=0.2)
        return grid, edge, dots, fills, lab

    def construct(self):
        title(self, "MSAA: more coverage samples, one shade per pixel")
        one = [(0, 0)]
        rg4 = [(-0.125, -0.375), (0.375, -0.125), (0.125, 0.375), (-0.375, 0.125)]  # rotated grid
        left = self.panel(LEFT * 3.3 + DOWN * 0.4, one, "No AA: 1 sample")
        right = self.panel(RIGHT * 3.3 + DOWN * 0.4, rg4, "4× MSAA: 4 samples")
        for g, e, d, f, lab in (left, right):
            self.play(FadeIn(g), FadeIn(lab), Create(e), run_time=0.6)
            self.play(FadeIn(d, lag_ratio=0.01), run_time=0.8)
        self.wait(0.4)
        for g, e, d, f, lab in (left, right):
            self.play(*[sq.animate.set_fill(INFO, v) for sq, v in zip(g, f)], run_time=0.8)
        note = VGroup(
            Text("Left: staircase — each pixel is all-or-nothing", font_size=20, color=BAD),
            Text("Right: edge pixels get partial coverage → smooth gradient;", font_size=20, color=GOOD),
            Text("textures stay sharp because the shader still runs once per pixel", font_size=20, color=GOOD),
        ).arrange(DOWN, buff=0.1).to_edge(DOWN, buff=0.25)
        self.play(FadeIn(note))
        self.wait(2.5)


class StencilLighting(Scene):
    """Stencil-tested light volumes shade only pixels the light can actually reach."""

    def construct(self):
        title(self, "Deferred lighting with stencil volumes", "Which pixels pay for one small point light?")
        cols, rows, size = 20, 11, 0.4
        grid = pixel_grid(cols, rows, size, DOWN * 0.5)
        self.play(FadeIn(grid), run_time=0.5)
        # scene depth: a floor (rows >= 6) and a wall far behind elsewhere
        light_c, light_r, radius = 8, 6, 3.2
        circle = Circle(radius * size, color=YELLOW, stroke_width=3).move_to(grid[light_r * cols + light_c].get_center())

        in_screen_circle = [i for i in range(len(grid))
                            if np.hypot(i % cols - light_c, i // cols - light_r) <= radius]
        # only floor pixels near the light are actually inside the 3D light volume
        in_volume = [i for i in in_screen_circle if i // cols >= 5]

        def show(cells, color, text, count_color):
            msg = Text(text, font_size=22, color=count_color).next_to(grid, UP, buff=0.12)
            self.play(FadeIn(msg), *[grid[i].animate.set_fill(color, 0.65) for i in cells], run_time=0.7)
            self.wait(1.3)
            self.play(FadeOut(msg), *[s.animate.set_fill(opacity=0) for s in grid], run_time=0.4)

        show(range(len(grid)), BAD, f"Full-screen pass: all {len(grid)} pixels evaluate the light", BAD)
        self.play(Create(circle))
        show(in_screen_circle, WARN, f"Light volume, no stencil: {len(in_screen_circle)} pixels", WARN)
        show(in_volume, GOOD, f"Stencil-tested volume: {len(in_volume)} pixels (only surfaces in range)", GOOD)
        note = Text("Step 1: rasterize the volume into stencil (cheap) · Step 2: light only tagged pixels",
                    font_size=20, color=GRAY_B).to_edge(DOWN, buff=0.3)
        self.play(FadeIn(note), *[grid[i].animate.set_fill(GOOD, 0.65) for i in in_volume])
        self.wait(2.2)


class DitherLOD(Scene):
    """Ordered (Bayer) dithering cross-fades two LODs without transparency."""

    def construct(self):
        title(self, "Ordered-dither LOD transition", "Each pixel picks LOD0 or LOD1 by comparing the fade amount to a Bayer threshold")
        bayer4 = np.array([[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]]) / 16 + 1 / 32
        n, size = 12, 0.42
        grid = pixel_grid(n, n, size, LEFT * 2 + DOWN * 0.4)
        self.play(FadeIn(grid), run_time=0.5)
        fade = ValueTracker(0.0)

        def recolor(g):
            t = fade.get_value()
            for i, sq in enumerate(g):
                r, c = divmod(i, n)
                sq.set_fill(WARN if bayer4[r % 4, c % 4] < t else INFO, 0.8)
        grid.add_updater(recolor)
        legend = VGroup(
            VGroup(Square(0.3, fill_color=INFO, fill_opacity=0.8, stroke_width=0), Text("LOD0", font_size=20)).arrange(RIGHT),
            VGroup(Square(0.3, fill_color=WARN, fill_opacity=0.8, stroke_width=0), Text("LOD1", font_size=20)).arrange(RIGHT),
        ).arrange(DOWN, aligned_edge=LEFT).next_to(grid, RIGHT, buff=0.8).shift(UP)
        pct = always_redraw(lambda: Text(f"fade: {fade.get_value() * 100:3.0f}%", font_size=24)
                            .next_to(legend, DOWN, buff=0.5, aligned_edge=LEFT))
        self.add(legend, pct)
        self.play(fade.animate.set_value(1.0), run_time=4, rate_func=linear)
        self.wait(0.5)
        self.play(fade.animate.set_value(0.5), run_time=0.8)
        grid.clear_updaters()

        # Two-position alternation: shift the pattern each frame so 60 Hz persistence blends it
        tip = Text("Alternate between two dither offsets per frame:\nat 60 FPS the eye blends them — no TAA needed",
                   font_size=20, color=GOOD, line_spacing=1.2).next_to(pct, DOWN, buff=0.4, aligned_edge=LEFT)
        self.play(FadeIn(tip))
        for k in range(8):
            off = k % 2
            self.play(*[sq.animate.set_fill(WARN if bayer4[(i // n) % 4, (i % n + off) % 4] < 0.5 else INFO, 0.8)
                        for i, sq in enumerate(grid)], run_time=0.18)
        self.wait(1.5)
