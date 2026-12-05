"""Land of the Earth avatar: Natural Earth 1:50m land (public domain,
https://www.naturalearthdata.com) drawn on a plate carrée map, blurred a
little so that the shader cuts a smooth coast.
Usage: python3 landmask.py ne_50m_land.geojson land.png
"""
import json
import sys

from PIL import Image, ImageDraw, ImageFilter

WIDTH, HEIGHT = 2048, 1024


def main(source, out):
    image = Image.new("L", (WIDTH, HEIGHT), 0)
    draw = ImageDraw.Draw(image)

    def points(ring):
        return [((lon + 180) / 360 * WIDTH, (90 - lat) / 180 * HEIGHT) for lon, lat in ring]

    for feature in json.load(open(source))["features"]:
        geometry = feature["geometry"]
        polygons = geometry["coordinates"] if geometry["type"] == "MultiPolygon" else [geometry["coordinates"]]
        for outline, *lakes in polygons:
            draw.polygon(points(outline), fill=255)
            for lake in lakes:
                draw.polygon(points(lake), fill=0)
    image.filter(ImageFilter.GaussianBlur(1.1)).save(out, optimize=True)


if __name__ == "__main__":
    main(*sys.argv[1:3])
