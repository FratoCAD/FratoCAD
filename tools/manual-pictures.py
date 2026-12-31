"""Takes the pictures of the manual again: python tools/manual-pictures.py fratocad.exe [name ...]

How each picture is made stands in docs/specs/manual.md, section "Pictures"; this script only reads it. It is a tool
for the authors of the manual and no part of the program. It needs Pillow, and for a drawing sheet Edge or Chrome.
"""

import concurrent.futures
import html
import io
import os
import pathlib
import re
import shutil
import subprocess
import sys
import tempfile

from PIL import Image, ImageDraw, ImageFont

ROOT = pathlib.Path(__file__).resolve().parent.parent
PAGES = ROOT / "docs/handbuch"
PICTURES = PAGES / "bilder"
FONT = ROOT / "crates/frato-ui/assets/fonts/IBMPlexSans-Variable.ttf"
LARGEST = 300_000
BROWSERS = (
    "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe",
    "C:/Program Files/Microsoft/Edge/Application/msedge.exe",
    "C:/Program Files/Google/Chrome/Application/chrome.exe",
)


def recipes():
    text = (ROOT / "docs/specs/manual.md").read_text(encoding="utf-8")
    found = {}
    for head, body in re.findall(r"^```picture (.+)\n((?:.*\n)*?)```$", text, re.M):
        name, size, *options = head.split()
        options = dict(option.split("=", 1) for option in options)
        found[name] = (tuple(map(int, size.split("x"))), options, body.splitlines())
    return found


def lines_of(all_recipes, lines):
    """The lines to type: `= name` stands for those of another picture, `= page.md 1-3` for the examples of a page."""
    typed = []
    for line in lines:
        page = re.fullmatch(r"= (\S+\.md) (\d+)-(\d+)", line)
        if page:
            text = (PAGES / page[1]).read_text(encoding="utf-8")
            blocks = re.findall(r"^```\n((?:.*\n)*?)```$", text, re.M)
            for block in blocks[int(page[2]) - 1 : int(page[3])]:
                typed += block.splitlines()
        elif line.startswith("= "):
            typed += lines_of(all_recipes, all_recipes[line[2:]][2])
        elif line.startswith("@"):
            typed += (PAGES / "dateien" / (line[1:] + ".txt")).read_text(encoding="utf-8").splitlines()
        else:
            typed.append(line)
    return [line for line in typed if line.strip()]


def window(program, folder, size, typed):
    """A picture of the window of so many points, whatever the scale of the screen is."""
    settings = [line[10:-1] for line in typed if line.startswith("{settings ")]
    typed = [line for line in typed if not line.startswith("{settings ")]
    if settings:
        (folder / "profile").mkdir(exist_ok=True)
        (folder / "profile/settings.json").write_text(settings[0], encoding="utf-8")
        shutil.copy(folder / "logo.svg", folder / "profile/logo.png")
    picture = folder / "window.png"
    call = [program, "--german", "--light", "--size", "%dx%d" % size, "--profile-folder", folder / "profile"]
    again = [i for i, line in enumerate(typed) if line.startswith("{again ")]
    drawing = []
    for start, end in zip([-1, *again], [*again, len(typed)]):
        lines = typed[start + 1 : end]
        if end < len(typed):
            opened = typed[end][7:-1] + ".frato"
            lines = [*lines, "speichern " + opened]
        # Enter follows each line, but for a click or a key and for words that are only to stand there.
        text = "".join(line.removeprefix("> ") + ("" if line.startswith(("{", "> ")) else "\\n") for line in lines)
        picture.unlink(missing_ok=True)
        run = [*call[:1], *drawing, *call[1:], "--picture", picture, "--picture-timeout", "300", "--type", text]
        run = subprocess.run(run, cwd=folder, capture_output=True, timeout=300)
        if run.returncode or not picture.exists():
            raise RuntimeError(run.stderr.decode("utf-8", "replace") or "no picture")
        if end < len(typed):
            if not (folder / opened).exists():
                raise RuntimeError("a line before {again} was refused")
            drawing = [opened]
            previews(program, folder)
    return Image.open(io.BytesIO(picture.read_bytes())).convert("RGB")


def previews(program, folder):
    """The pictures of the parts in the catalogue. A run that takes a picture does not write them itself."""
    for part in (folder / "profile/catalogue").glob("*/*.frato"):
        own = part.with_suffix(".png")
        if not own.exists():
            call = [program, part, "--light", "--size", "1280x800", "--picture", own, "--picture-timeout", "300"]
            subprocess.run(call, cwd=folder, capture_output=True, timeout=300, check=True)
            seen = Image.open(io.BytesIO(own.read_bytes())).convert("RGB")
            cut(seen, 1280, "242,75,632,632").resize((264, 264), Image.LANCZOS).save(own)


def cut(image, points, crop):
    """The part `x,y,width,height` in points of a window that is `points` wide."""
    scale = image.width / points
    x, y, width, height = (float(value) * scale for value in crop.split(","))
    return image.crop((round(x), round(y), round(x + width), round(y + height)))


def sheet(folder, file, size):
    """A drawing sheet that the program wrote as SVG, on white."""
    browser = next(path for path in BROWSERS if os.path.exists(path))
    page = folder / "sheet.html"
    drawing = re.sub(r"^<\?xml.*?\?>", "", (folder / file).read_text(encoding="utf-8"))
    style = (
        "@font-face{font-family:'IBM Plex Sans';font-weight:100 700;src:url('%s')}" % FONT.as_uri()
        + "body{margin:0;background:#fff}svg{display:block;width:%dpx;height:%dpx}" % size
    )
    page.write_text("<!doctype html><meta charset=utf-8><style>%s</style>%s" % (style, drawing), encoding="utf-8")
    picture = folder / "sheet.png"
    call = [browser, "--headless", "--disable-gpu", "--hide-scrollbars", "--allow-file-access-from-files"]
    call += ["--force-device-scale-factor=2", "--window-size=%d,%d" % size, "--user-data-dir=%s" % (folder / "browser")]
    subprocess.run([*call, "--screenshot=%s" % picture, page.as_uri()], capture_output=True, timeout=120, check=True)
    return Image.open(io.BytesIO(picture.read_bytes())).convert("RGB")


def take(program, all_recipes, name):
    size, options, lines = all_recipes[name]
    points = tuple(map(int, options["window"].split("x"))) if "window" in options else size
    with tempfile.TemporaryDirectory(prefix="fratocad-manual-", ignore_cleanup_errors=True) as folder:
        folder = pathlib.Path(folder)
        for file in (PAGES / "dateien").iterdir():
            shutil.copy(file, folder)
        captions = [i for i, line in enumerate(lines) if line.startswith("-- ")]
        if captions:
            image = Image.new("RGB", size, "white")
            write = ImageDraw.Draw(image)
            font = ImageFont.truetype(FONT, 18)
            wide, high = size[0] // 2, size[1] // 2
            start = lines_of(all_recipes, lines[: captions[0]])
            for number, at in enumerate(captions):
                end = captions[number + 1] if number + 1 < len(captions) else len(lines)
                view = window(program, folder, points, start + lines[at + 1 : end])
                x, y = number % 2 * wide, number // 2 * high
                view = cut(view, points[0], options["crop"]).resize((wide - 8, high - 40), Image.LANCZOS)
                image.paste(view, (x + 4, y + 34))
                write.text((x + 6, y + 6), lines[at][3:], "black", font)
        else:
            image = window(program, folder, points, lines_of(all_recipes, lines))
            if "sheet" in options:
                image = sheet(folder, options["sheet"], size)
            elif "crop" in options:
                image = cut(image, points[0], options["crop"])
            if abs(image.width / image.height - size[0] / size[1]) > 0.01:
                raise RuntimeError("%dx%d does not have the shape of %dx%d" % (*image.size, *size))
            image = image.resize(size, Image.LANCZOS)
    data = small(image)
    (PICTURES / (name + ".png")).write_bytes(data)
    return len(data)


def small(image):
    """As PNG with 256 colours, and with fewer until it is small enough.

    Two thirds of them follow the areas, so that the background has no steps, the rest covers all that occurs, so that a
    small red or blue mark stays red or blue.
    """
    for colours in (256, 216, 180, 150):
        areas = colours * 2 // 3
        marks = colours - areas
        palette = Image.new("P", (1, 1))
        palette.putpalette(
            image.quantize(areas, Image.Quantize.MEDIANCUT).getpalette()[: areas * 3]
            + image.quantize(marks, Image.Quantize.FASTOCTREE).getpalette()[: marks * 3]
        )
        out = io.BytesIO()
        image.quantize(palette=palette, dither=Image.Dither.NONE).save(out, "PNG", optimize=True)
        if out.tell() < LARGEST:
            return out.getvalue()
    raise RuntimeError("still %d bytes" % out.tell())


def main():
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    program = pathlib.Path(sys.argv[1]).resolve()
    all_recipes = recipes()
    names = sys.argv[2:] or list(all_recipes)
    failed = False
    with concurrent.futures.ThreadPoolExecutor(3) as pool:
        jobs = {name: pool.submit(take, program, all_recipes, name) for name in names}
        for name, job in jobs.items():
            try:
                print("%-22s %7d bytes" % (name, job.result()), flush=True)
            except Exception as error:
                failed = True
                print("%-22s failed: %s" % (name, error), flush=True)
    sys.exit(failed)


main()
