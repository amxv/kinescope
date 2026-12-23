"""Draws the pictures in the README from the numbers of compare.py: docs/images/*.svg.
GitHub shows no HTML in a README, but it does show SVG, one for its light and one for its dark theme."""

import pathlib

images = pathlib.Path(__file__).resolve().parent.parent / "docs/images"

# Percent of one core for 10 seconds, with kine 0.1.0 and ffmpeg at 60 fps, ultrafast.
CPU = [
    ("Idle", 0.3, 63.3),
    ("Blinking caret", 1.6, 63.6),
    ("Small moving square", 19.0, 63.6),
    ("Every pixel changing", 115.5, 78.1),
]
# When kine stored a frame of the blinking caret, in seconds.
CARET = [0, 0.291, 0.792, 1.292, 1.792, 2.293, 2.793, 3.293, 3.794, 4.294, 4.794, 5.295, 5.795, 6.295, 6.795,
         7.296, 7.796, 8.296, 8.796, 9.297, 9.797]

THEMES = {
    "light": {"ink": "#1f2328", "soft": "#59636e", "line": "#d1d9e0", "kine": "#257de0", "ffmpeg": "#f47230"},
    "dark": {"ink": "#f0f6fc", "soft": "#9198a1", "line": "#3d444d", "kine": "#338ced", "ffmpeg": "#e76624"},
}
WIDTH, LEFT, RIGHT = 800, 190, 730


def text(x, y, words, color, size=14, weight=400, anchor="start"):
    return (f'<text x="{x:.1f}" y="{y:.1f}" fill="{color}" font-size="{size}" font-weight="{weight}" '
            f'text-anchor="{anchor}">{words}</text>')


def page(height, title, about, body, t):
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {WIDTH} {height}" width="{WIDTH}" height="{height}" role="img" '
            f'aria-label="{title}. {about}" font-family="-apple-system, BlinkMacSystemFont, \'Segoe UI\', \'Noto Sans\', Helvetica, Arial, sans-serif">\n'
            + "\n".join([text(0, 22, title, t["ink"], 18, 600), text(0, 45, about, t["soft"]), *body]) + "\n</svg>\n")


def bar(y, value, color, scale, height=16):
    end = LEFT + max(value * scale, 2)
    r = min(4, (end - LEFT) / 2)
    return (f'<path d="M{LEFT} {y}H{end - r:.1f}Q{end:.1f} {y} {end:.1f} {y + r}V{y + height - r}'
            f'Q{end:.1f} {y + height} {end - r:.1f} {y + height}H{LEFT}Z" fill="{color}"/>'), end


def cpu(t):
    scale, top, step = (RIGHT - LEFT) / 140, 104, 58
    bottom = top + step * len(CPU) - 14
    body = []
    for i, name in enumerate(["kine", "ffmpeg"]):
        x = LEFT + i * 80
        body += [f'<rect x="{x}" y="65" width="12" height="12" rx="3" fill="{t[name]}"/>', text(x + 18, 76, name, t["ink"], 13)]
    for tick in range(0, 126, 25):
        x = LEFT + tick * scale
        body += [f'<path d="M{x:.1f} {top - 8}V{bottom}" stroke="{t["line"]}"/>',
                 text(x, bottom + 18, f"{tick}%", t["soft"], 12, anchor="middle")]
    for i, (scene, *values) in enumerate(CPU):
        y = top + i * step
        body.append(text(LEFT - 14, y + 22, scene, t["ink"], anchor="end"))
        for j, (name, value) in enumerate(zip(["kine", "ffmpeg"], values)):
            shape, end = bar(y + j * 18, value, t[name], scale)
            body += [shape, text(end + 7, y + j * 18 + 13, f"{value}%", t["ink"], 13, 600 if name == "kine" else 400)]
    return page(bottom + 26, "The less that changes, the less kine works",
                "Processor time while recording, in percent of one core. Shorter is better.", body, t)


def frames(t):
    scale, top, step = (RIGHT - LEFT) / 10, 68, 50
    every = [i / 60 for i in range(600)]
    rows = [("kine", "Idle", [0]), ("kine", "Blinking caret", CARET), ("ffmpeg", "Either of them", every)]
    body = []
    for i, (tool, scene, times) in enumerate(rows):
        y = top + i * step
        body += [text(LEFT - 14, y + 13, tool, t["ink"], 14, 600, "end"), text(LEFT - 14, y + 30, scene, t["soft"], 13, anchor="end"),
                 f'<path d="M{LEFT} {y + 32}H{RIGHT}" stroke="{t["line"]}"/>']
        width = 0.65 if len(times) > 100 else 2
        marks = "".join(f"M{LEFT + at * scale + width / 2:.2f} {y}v32" for at in times)
        body += [f'<path d="{marks}" stroke="{t[tool]}" stroke-width="{width}"/>', text(RIGHT + 12, y + 21, str(len(times)), t["ink"], 16, 600)]
    y = top + step * len(rows)
    body += [text(LEFT + s * scale, y, f"{s} s", t["soft"], 12, anchor="middle") for s in range(0, 11, 2)]
    return page(y + 10, "kine stores a frame only when something changes",
                "Every frame stored in 10 seconds of recording, and how many there are.", body, t)


images.mkdir(parents=True, exist_ok=True)
for theme, colors in THEMES.items():
    for draw in (cpu, frames):
        (images / f"{draw.__name__}-{theme}.svg").write_text(draw(colors))
