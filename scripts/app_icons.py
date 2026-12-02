#!/usr/bin/env python3
"""CtrlGit's mark and app icons, from one geometry.

The mark is a planet with a ring: the planet is a commit (HEAD: a ring with a dot), the ring is a
lane with commits in orbit. This script writes, in apps/ctrlgit/assets/:

- logo.svg        the mark alone, on a transparent background (README, website, the splash's
                  reference: crates/ctrlgit-ui/src/splash/emblem.rs draws the same geometry);
- icon.svg        the mark on the app's rounded tile (Windows and Linux: it fills its square);
- icon-small.svg  the tile for 16-32 px: a solid planet and a thicker ring, no commits;
- icon.png (256), 32x32.png, 128x128.png, 128x128@2x.png, icon.ico from those two;
- icon.icns and icon-macos.png (256, the Dock icon of a running CtrlGit) from the same tiles
  on Apple's grid: inset in their square, the mark smaller.

Needs rsvg-convert (librsvg). Run from anywhere:
    python3 scripts/app_icons.py
"""

import math
import pathlib
import struct
import subprocess
import tempfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
ASSETS = ROOT / "apps" / "ctrlgit" / "assets"

# The lanes 0 and 2 of the Classic graph palette (crates/ctrlgit-ui/src/theme.rs).
BLUE = "#4c9df3"
GREEN = "#3fb68b"
# The app icon's tile.
TILE = "#1f2228"
TILE_EDGE = "#2c3038"

# The geometry, in a 100 x 100 box centered on the planet. Mirrored by splash/emblem.rs.
TILT = -20.0          # degrees: the ring rises to the right
RING_RX, RING_RY = 45.0, 13.0
RING_W = 4.6
PLANET_R = 19.5       # the planet is a commit: a ring (its stroke's middle here)...
PLANET_W = 8.0
HEAD_R = 6.6          # ...with HEAD's dot in its middle
GAP = 3.4             # the background kept around the planet where the ring passes
COMMITS = [(152.0, False), (34.0, True)]  # angle on the ring (0 = right, 90 = front), filled
COMMIT_R = 5.6        # the middle of a hollow commit's stroke
COMMIT_W = 3.8


def ring_point(t_deg, cx=50.0, cy=50.0):
    t = math.radians(t_deg)
    x, y = RING_RX * math.cos(t), RING_RY * math.sin(t)
    a = math.radians(TILT)
    return (cx + x * math.cos(a) - y * math.sin(a), cy + x * math.sin(a) + y * math.cos(a))


def mark(bg, small=False):
    """The mark's shapes. `bg` is the color the ring is knocked out with around the planet and
    inside a hollow commit; None draws on a transparent background (with masks)."""
    ring_w = 7.0 if small else RING_W
    front = f"M {50 - RING_RX} 50 A {RING_RX} {RING_RY} 0 0 0 {50 + RING_RX} 50"
    rot = f'transform="rotate({TILT} 50 50)"'
    commits = [] if small else [(ring_point(angle), filled) for angle, filled in COMMITS]
    holes = "".join(
        f'<circle cx="{x:.2f}" cy="{y:.2f}" r="{COMMIT_R - COMMIT_W / 2}" fill="black"/>'
        for (x, y), filled in commits
        if not filled
    )
    planet_out = PLANET_R + PLANET_W / 2
    if small:
        # 16-32 px: a solid planet, the hole and the dot would blur into a smudge.
        planet = f'<circle cx="50" cy="50" r="{planet_out}" fill="{BLUE}"/>'
    else:
        planet = (
            f'<circle cx="50" cy="50" r="{PLANET_R}" fill="none" stroke="{BLUE}" stroke-width="{PLANET_W}"/>'
            f'<circle cx="50" cy="50" r="{HEAD_R}" fill="{BLUE}"/>'
        )
    back = f'<ellipse cx="50" cy="50" rx="{RING_RX}" ry="{RING_RY}" fill="none" stroke="{GREEN}" stroke-width="{ring_w}" {rot}/>'
    front_ring = f'<path d="{front}" fill="none" stroke="{GREEN}" stroke-width="{ring_w}" {rot}/>'
    nodes = "".join(
        f'<circle cx="{x:.2f}" cy="{y:.2f}" r="{COMMIT_R + COMMIT_W / 2}" fill="{GREEN}"/>'
        for (x, y), _ in commits
    )
    out = []
    if bg:
        # The back of the ring, the background around the planet, the planet, the background
        # around the front of the ring, the front of the ring and its commits.
        out.append(back)
        out.append(f'<circle cx="50" cy="50" r="{planet_out + GAP}" fill="{bg}"/>')
        out.append(planet)
        # The background around the front of the ring only over the planet: past it, where the
        # ring turns at its tips, the band's ends would bite the back of the ring.
        out.append(
            f'<clipPath id="ctrlgit-planet"><circle cx="50" cy="50" r="{planet_out + GAP}"/></clipPath>'
            f'<path d="{front}" fill="none" stroke="{bg}" stroke-width="{ring_w + 2 * GAP}" {rot} clip-path="url(#ctrlgit-planet)"/>'
        )
        out.append(front_ring)
        out.append(nodes)
        out.append(holes.replace('fill="black"', f'fill="{bg}"'))
    else:
        full = '<rect x="-10" y="-10" width="120" height="120" fill="white"/>'
        # The masks cover the whole box: by default they would cover each shape's bounding box
        # without its stroke, and shave the planet's outline.
        area = 'maskUnits="userSpaceOnUse" x="-10" y="-10" width="120" height="120"'
        out.append(
            f'<mask id="ctrlgit-behind" {area}>{full}<circle cx="50" cy="50" r="{planet_out + GAP}" fill="black"/>{holes}</mask>'
            f'<mask id="ctrlgit-front" {area}>{full}<path d="{front}" fill="none" stroke="black" stroke-width="{ring_w + 2 * GAP}" {rot}/></mask>'
            f'<mask id="ctrlgit-holes" {area}>{full}{holes}</mask>'
        )
        out.append(f'<g mask="url(#ctrlgit-behind)">{back}</g>')
        out.append(f'<g mask="url(#ctrlgit-front)">{planet}</g>')
        out.append(f'<g mask="url(#ctrlgit-holes)">{front_ring}{nodes}</g>')
    return "".join(out)


def svg(body, size=100):
    return (
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{size}" height="{size}" viewBox="0 0 100 100">'
        f"{body}</svg>\n"
    )


def tile(small=False, mac=False):
    """The app icon: the mark on a rounded tile.

    Windows and Linux: the tile fills its square and the mark fills the tile, as the icons beside
    it on a taskbar or a dock do (a 6% inset and a mark at 78-86% read as a small planet on the
    dark taskbar, where the dark tile disappears). macOS: Apple's grid, a tile inset in its square
    and the mark smaller, as the Dock's other icons."""
    if mac:
        scale = 0.86 if small else 0.78
        inset = 6.0
    else:
        scale = 1.0 if small else 0.94
        inset = 2.0
    shape = f'x="{inset}" y="{inset}" width="{100 - 2 * inset}" height="{100 - 2 * inset}" rx="21"'
    mark_g = f'<g transform="translate(50 50) scale({scale}) translate(-50 -50)">{mark(TILE, small)}</g>'
    if not mac:
        # The mark kept inside the tile: one this full comes close to its rounded corners.
        mark_g = f'<clipPath id="ctrlgit-tile"><rect {shape}/></clipPath><g clip-path="url(#ctrlgit-tile)">{mark_g}</g>'
    body = (
        f'<rect {shape} fill="{TILE}"/>'
        f'<rect x="{inset + 0.5}" y="{inset + 0.5}" width="{99 - 2 * inset}" height="{99 - 2 * inset}" rx="20.5" fill="none" stroke="{TILE_EDGE}" stroke-width="1"/>'
        f"{mark_g}"
    )
    return svg(body)


def render(svg_path, size, out):
    subprocess.run(
        ["rsvg-convert", "-w", str(size), "-h", str(size), "-o", str(out), str(svg_path)], check=True
    )


def ico(pngs, out):
    """An .ico of PNG entries (Windows Vista and later), each the size its PNG says."""
    datas = [pathlib.Path(p).read_bytes() for p in pngs]
    header = struct.pack("<HHH", 0, 1, len(datas))
    offset = len(header) + 16 * len(datas)
    entries, body = b"", b""
    for data in datas:
        width, height = struct.unpack(">II", data[16:24])
        entries += struct.pack(
            "<BBBBHHII", width % 256, height % 256, 0, 0, 1, 32, len(data), offset + len(body)
        )
        body += data
    pathlib.Path(out).write_bytes(header + entries + body)


def icns(pngs, out):
    """An .icns of PNG entries: (OSType, png path)."""
    chunks = b""
    for kind, path in pngs:
        data = pathlib.Path(path).read_bytes()
        chunks += kind.encode() + struct.pack(">I", len(data) + 8) + data
    pathlib.Path(out).write_bytes(b"icns" + struct.pack(">I", len(chunks) + 8) + chunks)


def main():
    (ASSETS / "logo.svg").write_text(svg(mark(None), 512))
    (ASSETS / "icon.svg").write_text(tile())
    (ASSETS / "icon-small.svg").write_text(tile(small=True))
    with tempfile.TemporaryDirectory() as tmp:
        tmp = pathlib.Path(tmp)
        (tmp / "mac.svg").write_text(tile(mac=True))
        (tmp / "mac-small.svg").write_text(tile(small=True, mac=True))

        def sizes(big, small, prefix):
            out = {}
            for size in (16, 20, 24, 32, 40, 48, 64, 128, 256, 512, 1024):
                path = tmp / f"{prefix}{size}.png"
                render(small if size <= 32 else big, size, path)
                out[size] = path
            return out

        app = sizes(ASSETS / "icon.svg", ASSETS / "icon-small.svg", "")
        mac = sizes(tmp / "mac.svg", tmp / "mac-small.svg", "mac")
        for name, size in (("icon.png", 256), ("128x128@2x.png", 256), ("128x128.png", 128), ("32x32.png", 32)):
            (ASSETS / name).write_bytes(app[size].read_bytes())
        # The Dock icon of a running CtrlGit (apps/ctrlgit/src/main.rs): the .icns' own geometry.
        (ASSETS / "icon-macos.png").write_bytes(mac[256].read_bytes())
        # 20 and 40: the title bar's and the taskbar's icons at 125%.
        ico([app[s] for s in (16, 20, 24, 32, 40, 48, 64, 128, 256)], ASSETS / "icon.ico")
        icns(
            [("icp4", mac[16]), ("icp5", mac[32]), ("icp6", mac[64]), ("ic07", mac[128]),
             ("ic08", mac[256]), ("ic09", mac[512]), ("ic10", mac[1024])],
            ASSETS / "icon.icns",
        )


if __name__ == "__main__":
    main()
