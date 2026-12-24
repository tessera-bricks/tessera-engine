#!/usr/bin/env python3
"""Fetch inspiration images for scene themes and keep only their COLOURS.

    refs.py <theme>... | --all   [--count N]
    refs.py --local <theme> <image>...   (your own images: copied to <theme>/reference/, palette written;
                                        the theme need not be in themes.json)
    refs.py --keep <theme> 1 2 5       (palette again from those local images only, e.g. after
                                        dropping off-topic ones)

For each theme in ../themes.json: searches Wikimedia Commons, downloads a few photographs into
<theme>/reference/ (git-ignored, never shipped, for looking at while building the scene), and
writes <theme>/palette.json: hex colours only (overall, sky band, ground band, mean luminance).
Nothing from the images is reused, so no licence applies to what is committed.
"""
import io, json, sys, time, urllib.parse, urllib.request
from pathlib import Path
from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
UA = {"User-Agent": "tessera-scene-refs/0.1 (palette extraction)"}

def get(url, tries=4):
    for i in range(tries):
        try:
            return urllib.request.urlopen(urllib.request.Request(url, headers=UA), timeout=40).read()
        except Exception as e:
            if i == tries - 1:
                raise
            time.sleep(2 + 3 * i)

def search(query, limit=12):
    q = urllib.parse.urlencode({
        "action": "query", "generator": "search", "gsrnamespace": 6, "gsrsearch": query + " filetype:bitmap",
        "gsrlimit": limit, "prop": "imageinfo", "iiprop": "url|size|mime", "iiurlwidth": 800, "format": "json"})
    data = json.loads(get("https://commons.wikimedia.org/w/api.php?" + q))
    out = []
    for p in (data.get("query", {}).get("pages", {})).values():
        ii = (p.get("imageinfo") or [{}])[0]
        if ii.get("mime") == "image/jpeg" and ii.get("width", 0) >= 1000 and ii.get("thumburl"):
            out.append((p["index"], p["title"], ii["thumburl"]))
    return [t[1:] for t in sorted(out)]

def hexes(img, n):
    q = img.convert("RGB").quantize(n, method=Image.Quantize.MEDIANCUT)
    pal = q.getpalette()[: 3 * n]
    counts = sorted(q.getcolors(), reverse=True)
    return [("#%02x%02x%02x" % tuple(pal[3 * i : 3 * i + 3]), round(c / sum(k for k, _ in counts), 3)) for c, i in counts]

def strip(images, box):
    """The `box` band (fractions of the height) of every image, side by side."""
    bands = []
    for im in images:
        w, h = im.size
        bands.append(im.crop((0, int(box[0] * h), w, int(box[1] * h))).resize((96, 48)))
    s = Image.new("RGB", (96 * len(bands), 48))
    for i, b in enumerate(bands):
        s.paste(b, (96 * i, 0))
    return s

def make_palette(theme, images):
    whole = strip(images, (0, 1))
    lum = sum(sum(p) / 3 for p in whole.resize((32, 16)).get_flattened_data()) / 512 / 255
    return {
        "theme": theme,
        "images": len(images),
        "overall": hexes(whole, 8),
        "sky": hexes(strip(images, (0, 0.28)), 4),
        "ground": hexes(strip(images, (0.72, 1)), 4),
        "mean_luminance": round(lum, 3),
        "note": "colours only; extracted from local reference images that are not committed",
    }

def run(theme, spec, count):
    ref = ROOT / theme / "reference"
    ref.mkdir(parents=True, exist_ok=True)
    found, seen = [], set()
    for q in spec["queries"]:
        for title, url in search(q):
            if title not in seen:
                seen.add(title)
                found.append((title, url))
        if len(found) >= count * 2:
            break
    images, kept = [], []
    for title, url in found:
        if len(images) >= count:
            break
        try:
            im = Image.open(io.BytesIO(get(url))).convert("RGB")
        except Exception as e:
            print("  skip", title, e)
            continue
        im.save(ref / f"{len(images) + 1:02d}.jpg", quality=88)
        images.append(im)
        kept.append(title)
        time.sleep(1)
    if not images:
        print(f"{theme}: no image")
        return
    palette = make_palette(theme, images)
    (ROOT / theme / "palette.json").write_text(json.dumps(palette, indent=1) + "\n")
    (ref / "sources.txt").write_text("\n".join(kept) + "\n")
    print(f"{theme}: {len(images)} images, palette written")

def local(theme, files):
    """Your own images as the references of a theme: copied (git-ignored) and their palette written."""
    ref = ROOT / theme / "reference"
    ref.mkdir(parents=True, exist_ok=True)
    images = []
    for n, f in enumerate(files, 1):
        im = Image.open(f).convert("RGB")
        im.save(ref / f"{n:02d}.jpg", quality=90)
        images.append(im)
    (ROOT / theme / "palette.json").write_text(json.dumps(make_palette(theme, images), indent=1) + "\n")
    (ref / "sources.txt").write_text("\n".join(str(Path(f).resolve()) for f in files) + "\n")
    print(f"{theme}: {len(images)} image(s) copied to {ref}, palette written")

def main():
    themes = json.loads((ROOT / "themes.json").read_text())
    args = sys.argv[1:]
    if args[:1] == ["--local"]:
        if len(args) < 3:
            sys.exit("usage: refs.py --local <theme> <image>...")
        local(args[1], args[2:])
        return
    if args[:1] == ["--keep"]:
        theme, idx = args[1], [int(i) for i in args[2:]]
        images = [Image.open(ROOT / theme / "reference" / f"{i:02d}.jpg").convert("RGB") for i in idx]
        (ROOT / theme / "palette.json").write_text(json.dumps(make_palette(theme, images), indent=1) + "\n")
        print(f"{theme}: palette from images {idx}")
        return
    count = 6
    if "--count" in args:
        i = args.index("--count"); count = int(args[i + 1]); del args[i : i + 2]
    names = list(themes) if args == ["--all"] else args
    for n in names:
        if n not in themes:
            sys.exit(f"unknown theme {n}")
    for n in names:
        run(n, themes[n], count)

main()
