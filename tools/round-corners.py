"""Gives a window screenshot smooth rounded corners and a soft rim.

Run:  python tools/round-corners.py <image.png> [--radius N] [--box x0,y0,x1,y1]

Without --box the whole image is the window: the corners become transparent
(RGBA PNG), so the shot sits cleanly on any page background.

With --box the window is embedded in a composed picture (the social preview):
x0,y0,x1,y1 is the window's outer rectangle including a one pixel rim. The
square corners and the hard rim are replaced: the background under the corners
is rebuilt from the pixels just outside the window, then the window is drawn
back with an anti-aliased rounded outline and a soft light rim.

The image is overwritten in place.
"""
import argparse

from PIL import Image, ImageDraw

SS = 4  # supersampling factor for anti-aliased masks
RIM = (255, 255, 255, 46)  # soft light rim, about 18 % white


def aa_mask(size, box, radius, width=0):
    """An anti-aliased rounded-rectangle mask; width > 0 draws only the outline."""
    big = Image.new("L", (size[0] * SS, size[1] * SS), 0)
    x0, y0, x1, y1 = (v * SS for v in box)
    draw = ImageDraw.Draw(big)
    if width:
        draw.rounded_rectangle((x0, y0, x1 + SS - 1, y1 + SS - 1), radius * SS, outline=255, width=width * SS)
    else:
        draw.rounded_rectangle((x0, y0, x1 + SS - 1, y1 + SS - 1), radius * SS, fill=255)
    return big.resize(size, Image.LANCZOS)


def round_whole(img, radius):
    """The whole image is the window: transparent corners plus a soft rim."""
    src = img.convert("RGBA")
    box = (0, 0, src.width - 1, src.height - 1)
    out = Image.new("RGBA", src.size, (0, 0, 0, 0))
    out.paste(src, (0, 0), aa_mask(src.size, box, radius))
    rim = Image.new("RGBA", src.size, RIM)
    out.alpha_composite(Image.composite(rim, Image.new("RGBA", src.size, (0, 0, 0, 0)), aa_mask(src.size, box, radius, 1)))
    return out


def background_guess(img, box, radius):
    """Rebuilds the background under the window's rim and corners from the pixels just outside it."""
    x0, y0, x1, y1 = box
    bg = img.copy()
    px = bg.load()
    src = img.load()
    reach = radius + 2

    def outside(x, y):
        # Inverse-distance blend of the nearest pixels left/right and above/below the window.
        sx = x0 - 1 if x - x0 < x1 - x else x1 + 1
        sy = y0 - 1 if y - y0 < y1 - y else y1 + 1
        dx, dy = abs(x - sx) + 1, abs(y - sy) + 1
        a, b = src[sx, y], src[x, sy]
        wa, wb = 1 / dx, 1 / dy
        return tuple(round((a[i] * wa + b[i] * wb) / (wa + wb)) for i in range(3))

    for y in range(y0, y1 + 1):
        for x in range(x0, x1 + 1):
            near_x = x - x0 < reach or x1 - x < reach
            near_y = y - y0 < reach or y1 - y < reach
            on_rim = x in (x0, x1) or y in (y0, y1)
            if (near_x and near_y) or on_rim:
                if on_rim and not (near_x and near_y):
                    # Straight rim: the background is the pixel just outside it.
                    sx = x0 - 1 if x == x0 else x1 + 1 if x == x1 else x
                    sy = y0 - 1 if y == y0 else y1 + 1 if y == y1 else y
                    px[x, y] = src[sx, sy]
                else:
                    px[x, y] = outside(x, y)
    return bg


def round_boxed(img, box, radius):
    """The window sits inside a composed picture: redraw its corners and rim smoothly."""
    src = img.convert("RGB")
    x0, y0, x1, y1 = box
    bg = background_guess(src, box, radius)
    # The window body: the original pixels inside the rim, the rim itself filled from its inner neighbour.
    body = src.copy()
    bp = body.load()
    for x in range(x0, x1 + 1):
        bp[x, y0] = bp[x, y0 + 1]
        bp[x, y1] = bp[x, y1 - 1]
    for y in range(y0, y1 + 1):
        bp[x0, y] = bp[x0 + 1, y]
        bp[x1, y] = bp[x1 - 1, y]
    # Corner patches still carry the old hard corner; fill them from the same row further in.
    reach = radius + 2
    for y in list(range(y0, y0 + reach)) + list(range(y1 - reach + 1, y1 + 1)):
        for x in range(x0, x0 + reach):
            bp[x, y] = bp[x0 + reach, y]
        for x in range(x1 - reach + 1, x1 + 1):
            bp[x, y] = bp[x1 - reach, y]
    out =Image.composite(body, bg, aa_mask(src.size, box, radius)).convert("RGBA")
    rim = Image.new("RGBA", src.size, RIM)
    out.alpha_composite(Image.composite(rim, Image.new("RGBA", src.size, (0, 0, 0, 0)), aa_mask(src.size, box, radius, 1)))
    return out.convert("RGB")


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("image")
    ap.add_argument("--radius", type=int, default=10)
    ap.add_argument("--box", help="x0,y0,x1,y1 of the embedded window including its rim")
    a = ap.parse_args()
    img = Image.open(a.image)
    if a.box:
        box = tuple(int(v) for v in a.box.split(","))
        out = round_boxed(img, box, a.radius)
    else:
        out = round_whole(img, a.radius)
    out.save(a.image, optimize=True)
    print(a.image, out.size, out.mode)


if __name__ == "__main__":
    main()
