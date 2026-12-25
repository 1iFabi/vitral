"""Prepares what the lock screen loads: the font at its three weights, the wallpaper with its blurred copy, the photo.
python make.py <wallpaper> <photo> <name> <city> <out folder>   (needs fonttools, brotli and pillow)
The city goes once to open-meteo.com, to find where it is; it can also be "latitude longitude"."""
import json
import sys
import urllib.parse
import urllib.request
from pathlib import Path
from PIL import Image, ImageEnhance, ImageFilter
from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont

wall, photo, name, city, out = sys.argv[1:]
wall, photo, out = Path(wall), Path(photo), Path(out)
out.mkdir(parents=True, exist_ok=True)
for w in (400, 500, 650):
    f = instantiateVariableFont(TTFont(Path(__file__).parent.parent / "src/assets/gsf-lite.woff2"), {"wght": w, "ROND": 100})
    f.flavor = None
    del f["STAT"]  # with it XAML does not find the family
    family = f"Vitral Lock {w}"
    for i in (16, 17, 21, 22, 25): f["name"].removeNames(nameID=i)
    for i, s in {1: family, 2: "Regular", 3: family, 4: family, 6: family.replace(" ", "")}.items():
        f["name"].removeNames(nameID=i)
        f["name"].setName(s, i, 3, 1, 0x409)
    f["OS/2"].usWeightClass = 400  # each weight is a family of its own, so XAML never has to choose
    f["OS/2"].fsSelection = 0x40 | (f["OS/2"].fsSelection & 0x80)
    f["head"].macStyle = 0
    f.save(out / f"vitral-{w}.ttf")
im = Image.open(wall).convert("RGB")
im.thumbnail((3840, 2160))
ImageEnhance.Brightness(im).enhance(.9).save(out / "vitral-wall.jpg", quality=93)
k = im.height / 1440
ImageEnhance.Brightness(im.filter(ImageFilter.GaussianBlur(20 * k))).enhance(.68).resize((im.width // 2, im.height // 2)).save(out / "vitral-blur.jpg", quality=95)
im = Image.open(photo).convert("RGB")
im.save(out / "vitral-face.jpg", quality=93)
(out / "vitral-name.txt").write_text(name, encoding="utf8")
if len(city.split()) == 2 and all(p.replace("-", "").replace(".", "").isdigit() for p in city.split()):
    place = city  # "latitude longitude", for a town open-meteo does not list
else:
    with urllib.request.urlopen("https://geocoding-api.open-meteo.com/v1/search?" + urllib.parse.urlencode({"count": 1, "name": city}), timeout=20) as r:
        at = json.load(r)["results"][0]
    place = f"{at['latitude']} {at['longitude']}"
    print("weather of", at["name"], at.get("admin1", ""), at.get("country", ""))
(out / "vitral-place.txt").write_text(place)
