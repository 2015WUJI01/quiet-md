"""光标平滑移动 (Snappy) + 光标呼吸闪烁.

Build with --release --features devtools, then run this file. FDL_BIN selects
another build; CARET_CASES selects comma-separated cases. Every library, script
and log stays in a temporary directory; each run quits the app.

The overlay paints the caret and logs it with the `caretdraw` step
(`caretdraw <x> <y> <w> <h> <opacity>`, window coords), so the breathing can be
followed frame by frame. FDL_NOBLINK forces both off (for the
pixel comparisons), and the `nobl` case checks that.

Cases: instant (with only breathing on, the overlay draws the
caret on the new line at once: no glide), breath (the resting caret fades between
bright and dark on plateaus, and stays lit while it moves), nobl (FDL_NOBLINK switches both off), calm (外观 › 动画 = 克制 leaves both switches working), scroll (a page scrolling under a resting caret moves it with the page: no glide), aligned (an empty centred / right-aligned paragraph keeps its caret there), perf_typing (typing in a ~1M-character page costs the same with both switches on) and perf_idle (a resting caret asks for frames only while it fades).

The glide itself (how long, how it eases) is judged by eye: a click or a wheel step draws
all its frames before it returns, so no step can catch it half way.
"""
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

here = Path(__file__).resolve().parent
work = Path(tempfile.mkdtemp(prefix="quiet-caret-"))
doc_id = "aaaaaaaa-0000-0000-0000-000000000002"
W, H = 1200, 900


def fixture(name, smooth=True, breathing=False, paragraphs=80, appearance="light", motion="high", body=None):
    source = work / (name + "-source")
    (source / "docs").mkdir(parents=True)
    (source / "index.json").write_text(json.dumps({doc_id: {"created": 1, "modified": 1, "opened": 1}}))
    (source / "preferences.json").write_text(json.dumps({
        "theme": "craft", "appearance": appearance, "english": True, "seen_version": "9.9.9",
        "auto_update": False, "quick_hotkey": False, "motion": motion,
        "smooth_caret": smooth, "caret_breathing": breathing,
    }))
    xml = '<title>Caret</title>\n'
    xml += body if body is not None else ''.join(f'<p>Paragraph {i:03d}</p>\n' for i in range(paragraphs))
    (source / "docs" / f"{doc_id}.xml").write_text(xml)
    return source


def run(name, steps, noblink=False, **kw):
    source = fixture(name, **kw)
    folder = work / name
    script = work / (name + ".txt")
    script.write_text(f"resize {W} {H}\nwait 1200\nmove 1150 860\n" + steps + "\nquit\n")
    env = dict(os.environ, FDL_ANIMATE="1")
    if noblink:
        env["FDL_NOBLINK"] = "1"
    subprocess.run([sys.executable, str(here / "run.py"), str(script), str(source), str(folder)],
                   env=env, check=True, timeout=120)
    log = (folder / "log").read_text(errors="replace")
    draws = [(float(x), float(y), float(w), float(h), float(a))
             for x, y, w, h, a in re.findall(
                 r"devtools: caretdraw (-?[\d.]+) (-?[\d.]+) (-?[\d.]+) (-?[\d.]+) ([\d.]+)", log)]
    nons = len(re.findall(r"devtools: caretdraw none", log))
    return draws, nons, log, folder


# One move: click near the top, sample the caret at rest, click near the bottom,
# then sample the overlay frame by frame as the jump settles.
def jump_steps(samples=9):
    s = "click 600 170\nwait 400\ncaretdraw\n"
    s += "click 600 720\n"
    s += "".join("wait 16\ncaretdraw\n" for _ in range(samples))
    s += "wait 400\ncaretdraw\n"
    return s


def ys(draws):
    return [d[1] for d in draws]


def case_instant():
    # Only breathing is on, so the overlay owns the caret but never glides: the
    # caret is on the new line from the first frame.
    draws, nons, _, f = run("instant", jump_steps(), smooth=False, breathing=True)
    assert nons == 0 and len(draws) >= 4, f"no overlay caret drawn ({len(draws)} draws); see {f}"
    y = ys(draws)
    start, end = y[0], y[-1]
    assert end > start + 150, f"the jump was too short ({start:.0f} -> {end:.0f}); see {f}"
    after = y[1:-1]
    assert all(v > end - 6 for v in after), f"the caret glided with smooth off ({y}); see {f}"
    print("instant: %.1f -> %.1f at once" % (start, end))


def case_breath():
    # Sit still and sample the opacity for about a period and a half; it must dip
    # well below full and come back. Then a key keeps it lit (~1.0).
    steps = "click 600 300\nwait 900\n" + "".join("wait 120\ncaretdraw\n" for _ in range(16))
    steps += "key right\nwait 16\ncaretdraw\n"
    draws, nons, _, f = run("breath", steps, smooth=False, breathing=True)
    assert nons == 0 and len(draws) >= 16, f"no overlay caret drawn ({len(draws)} draws); see {f}"
    rest = [d[4] for d in draws[:-1]]
    lo, hi = min(rest), max(rest)
    # A trapezoid wave: it rests lit (1.0) and dark (~0.02) on plateaus, so most samples sit at one of the two.
    assert hi > 0.95, f"the caret never came back to full opacity (max {hi:.2f}); see {f}"
    assert lo < 0.08, f"the resting caret never went dark (min {lo:.2f}); see {f}"
    lit = sum(a > 0.95 for a in rest)
    dark = sum(a < 0.08 for a in rest)
    assert lit >= 3 and dark >= 3, f"no plateaus: {lit} lit, {dark} dark samples of {len(rest)}; see {f}"
    assert draws[-1][4] > 0.92, f"the caret wasn't lit while moving (opacity {draws[-1][4]:.2f}); see {f}"
    print("breath: %.2f..%.2f, %d lit / %d dark, moving %.2f" % (lo, hi, lit, dark, draws[-1][4]))


def case_nobl():
    # FDL_NOBLINK must force both off: the overlay paints nothing (the inline
    # caret, which the pixel comparisons are used to, draws as before).
    draws, nons, _, f = run("nobl", jump_steps(samples=4), noblink=True, smooth=True, breathing=True)
    assert len(draws) == 0, f"the overlay drew with FDL_NOBLINK set ({len(draws)} draws); see {f}"
    assert nons >= 6, f"caretdraw never ran; see {f}"
    print("nobl: overlay off, %d caretdraw none" % nons)


def case_scroll():
    # A page scrolling under a resting caret is no caret move: the drawn caret follows the
    # page (the same shift every wheel step) and no glide starts. The steps draw their frames
    # before returning, so a glide can't be caught half way; the probe's glide count can.
    steps = "click 600 300\nwait 400\ncaretdraw\n"
    steps += "".join("wheel 600 500 30\nwait 16\ncaretdraw\n" for _ in range(6))
    steps += "wait 400\ncaretdraw\n"
    draws, nons, log, f = run("scroll", steps, smooth=True, breathing=False)
    assert nons == 0 and len(draws) == 8, f"expected 8 overlay samples, got {len(draws)} ({nons} none); see {f}"
    glides = [int(g) for g in re.findall(r"caretdraw [^\n]* glides=(\d+)", log)]
    assert glides and glides[-1] == glides[0], f"scrolling started a glide ({glides}); see {f}"
    y = ys(draws)
    d = [b - a for a, b in zip(y, y[1:])]
    assert abs(d[0]) >= 10, f"the caret did not follow the first wheel step ({y}); see {f}"
    assert all(abs(v - d[0]) < 1.5 for v in d[:6]), f"the caret lagged while the page scrolled ({y}); see {f}"
    assert abs(d[6]) < 1, f"the caret kept moving after the wheel stopped ({y}); see {f}"
    print("scroll: y %s, step %.1f, glides %s" % ([round(v) for v in y], d[0], glides))


def case_aligned():
    # An empty centred / right-aligned paragraph keeps its caret at the centre / right edge, as
    # the inline caret draws it, not at the left edge.
    body = '<p>first</p>\n<p align="center"></p>\n<p align="right"></p>\n<p>last</p>\n'
    steps = "click 600 170\nwait 300\ncaretdraw\nkey down\nwait 100\ncaretdraw\nkey down\nwait 100\ncaretdraw\n"
    draws, nons, _, f = run("aligned", steps, smooth=False, breathing=True, body=body)
    assert nons == 0 and len(draws) == 3, f"expected 3 overlay samples, got {len(draws)} ({nons} none); see {f}"
    left, centre, right = (d[0] for d in draws)
    assert centre > left + 100, f"the centred empty paragraph's caret sits at the left ({left:.0f} -> {centre:.0f}); see {f}"
    assert right > centre + 100, f"the right-aligned empty paragraph's caret is not at the right ({centre:.0f} -> {right:.0f}); see {f}"
    print("aligned: x %.0f (left) -> %.0f (centre) -> %.0f (right)" % (left, centre, right))


LONG = "".join(f"<p>{'A long paragraph that wraps over several lines of the page so the document is heavy. ' * 6} {i:03d}</p>\n" for i in range(2000))


def bench_mean(log):
    m = re.findall(r'bench "type a" x\d+: frame mean ([\d.]+)', log)
    assert m, "no bench line"
    return float(m[-1])


def case_perf_typing():
    # ~1M characters: a keystroke with both switches on costs what it costs off.
    steps = "click 600 300\nwait 600\ntype x\nwait 600\nbench 40 type a\n"
    off = bench_mean(run("perf-off", steps, smooth=False, breathing=False, body=LONG)[2])
    on = bench_mean(run("perf-on", steps, smooth=True, breathing=True, body=LONG)[2])
    print(f"perf_typing: frame mean {on:.2f}ms on, {off:.2f}ms off")
    assert on < max(off * 1.5, off + 4), f"typing is slower with the caret switches on: {on:.2f} vs {off:.2f} ms"


def case_perf_idle():
    # A resting, breathing caret asks for animation frames only while it fades (about a fifth of
    # the time), not on every frame. The probe counts the frames the overlay asked for.
    steps = "click 600 300\nwait 600\ncaretdraw\nwait 5000\ncaretdraw\n"
    _, nons, log, f = run("perf-idle", steps, smooth=False, breathing=True)
    n = [int(v) for v in re.findall(r"caretdraw [^\n]* frames=(\d+)", log)]
    assert nons == 0 and len(n) == 2, f"expected 2 overlay samples; see {f}"
    asked, every = n[1] - n[0], 5000 / 16
    print(f"perf_idle: {asked} frames asked in 5s (asking on every frame would be ~{every:.0f})")
    assert asked < every * 0.4, f"a resting caret asked for {asked} frames in 5s; see {f}"


def case_calm():
    # The two switches are the user's own choice: 外观 › 动画 = 克制 does not turn them off.
    draws, nons, _, f = run("calm", jump_steps(samples=4), smooth=False, breathing=True, motion="")
    assert nons == 0 and len(draws) >= 4, f"no overlay caret under 克制 motion ({len(draws)} draws, {nons} none); see {f}"
    n_breath = len(draws)
    draws, nons, _, f = run("calm-glide", jump_steps(samples=4), smooth=True, breathing=False, motion="")
    assert nons == 0 and len(draws) >= 4, f"no overlay caret under 克制 motion with smooth on ({len(draws)} draws, {nons} none); see {f}"
    print("calm: overlay drew under 克制 motion, %d (breathing) + %d (smooth) draws" % (n_breath, len(draws)))


CASES = {n[5:]: f for n, f in globals().items() if n.startswith("case_")}

if __name__ == "__main__":
    picked = [c for c in os.environ.get("CARET_CASES", ",".join(CASES)).split(",") if c]
    for name in picked:
        CASES[name]()
        print("ok", name)
    print("all passed;", work)
