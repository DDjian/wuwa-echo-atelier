#!/usr/bin/env python3
"""Generate the application icon set from ui/assets/echo-mark.svg.

Only Pillow and the Python standard library are required.  Every size is
rasterized independently from the relative-path master SVG; no letterboxed
frame is resized from a larger PNG.
"""

from __future__ import annotations

import argparse
import math
import re
import struct
import xml.etree.ElementTree as ET
from pathlib import Path
from typing import Callable, Iterable, Sequence

from PIL import Image, ImageDraw


ROOT = Path(__file__).resolve().parent.parent
MASTER = ROOT / "ui" / "assets" / "echo-mark.svg"
SMALL_SVG = ROOT / "ui" / "assets" / "echo-mark-small.svg"
ICON_DIR = ROOT / "src-tauri" / "icons"

# The small icons use a separate optical treatment from the large master.
# Values are final-pixel measurements except ``rows`` and ``clearance``:
# ``rows`` is the intended opaque silhouette height on the output pixel grid,
# and ``clearance`` is the dark gap kept between each waveform end and the
# inner edge of the hex frame.
SMALL_VARIANTS = {
    16: {"frame": 1.00, "wave": 0.65, "rows": 15, "clearance": 1.00},
    24: {"frame": 1.25, "wave": 0.85, "rows": 23, "clearance": 1.00},
    32: {"frame": 1.10, "wave": 0.90, "rows": 30, "clearance": 1.00},
    48: {"frame": 1.30, "wave": 1.00, "rows": 46, "clearance": 1.00},
    64: {"frame": 1.35, "wave": 1.00, "rows": 61, "clearance": 1.00},
}

# Keep the frame on the master's established antique gold and lift the five
# central peaks to a warm, nearly white gold.  The near-white value gives the
# waveform an opaque bright core even after it is anti-aliased against navy.
SMALL_HIGHLIGHT = (0xFF, 0xF4, 0xD0)

Token = str
Point = tuple[float, float]
Command = tuple[str, tuple[float, ...]]
Transform = Callable[[Point], Point]


def tokenize_path(value: str) -> list[Token]:
    number = r"[-+]?(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][-+]?\d+)?"
    return re.findall(rf"[MmLlHhVvQqCcZz]|{number}", value)


def parse_path(value: str) -> list[Command]:
    """Parse the absolute M/L/H/V/Q/C/Z subset used by the master."""
    tokens = tokenize_path(value)
    commands: list[Command] = []
    index = 0
    current = "M"
    x = y = 0.0
    start = (0.0, 0.0)

    def take(count: int) -> tuple[float, ...]:
        nonlocal index
        values = tuple(float(v) for v in tokens[index : index + count])
        index += count
        return values

    while index < len(tokens):
        token = tokens[index]
        if token.isalpha():
            current = token
            index += 1
            if current in "Zz":
                commands.append(("Z", ()))
                x, y = start
                current = "M"
                continue
            if current not in "MLHVQC":
                raise ValueError(f"unsupported path command: {current}")

        if current == "M":
            x, y = take(2)
            start = (x, y)
            commands.append(("M", (x, y)))
            current = "L"
        elif current == "L":
            x, y = take(2)
            commands.append(("L", (x, y)))
        elif current == "H":
            (x,) = take(1)
            commands.append(("L", (x, y)))
        elif current == "V":
            (y,) = take(1)
            commands.append(("L", (x, y)))
        elif current == "Q":
            x1, y1, x, y = take(4)
            commands.append(("Q", (x1, y1, x, y)))
        elif current == "C":
            x1, y1, x2, y2, x, y = take(6)
            commands.append(("C", (x1, y1, x2, y2, x, y)))
        else:
            raise ValueError(f"invalid path command state: {current}")
    return commands


def transform_commands(commands: Sequence[Command], fn: Transform) -> list[Command]:
    result: list[Command] = []
    for name, values in commands:
        points: list[float] = []
        for offset in range(0, len(values), 2):
            x, y = fn((values[offset], values[offset + 1]))
            points.extend((x, y))
        result.append((name, tuple(points)))
    return result


def clamp_wave_x(
    commands: Sequence[Command], left: float, right: float
) -> list[Command]:
    def clamp_point(point: Point) -> Point:
        return min(max(point[0], left), right), point[1]

    result = transform_commands(commands, clamp_point)
    # Keep the two horizontal endpoints at the optical limit while leaving all
    # five peaks and their connecting curves intact.
    return result


def flatten_commands(commands: Sequence[Command], curve_steps: int = 32) -> list[list[Point]]:
    paths: list[list[Point]] = []
    points: list[Point] = []
    current = (0.0, 0.0)
    start = current

    for name, values in commands:
        if name == "M":
            if points:
                paths.append(points)
            current = (values[0], values[1])
            start = current
            points = [current]
        elif name == "L":
            current = (values[0], values[1])
            points.append(current)
        elif name == "Q":
            x0, y0 = current
            x1, y1, x2, y2 = values
            for step in range(1, curve_steps + 1):
                t = step / curve_steps
                u = 1.0 - t
                points.append(
                    (
                        u * u * x0 + 2.0 * u * t * x1 + t * t * x2,
                        u * u * y0 + 2.0 * u * t * y1 + t * t * y2,
                    )
                )
            current = (x2, y2)
        elif name == "C":
            x0, y0 = current
            x1, y1, x2, y2, x3, y3 = values
            for step in range(1, curve_steps + 1):
                t = step / curve_steps
                u = 1.0 - t
                points.append(
                    (
                        u**3 * x0 + 3 * u * u * t * x1 + 3 * u * t * t * x2 + t**3 * x3,
                        u**3 * y0 + 3 * u * u * t * y1 + 3 * u * t * t * y2 + t**3 * y3,
                    )
                )
            current = (x3, y3)
        elif name == "Z" and points:
            if points[-1] != start:
                points.append(start)
            current = start

    if points:
        paths.append(points)
    return paths


def offset_polygon(points: Sequence[Point], distance: float) -> list[Point]:
    """Offset a simple closed polygon with exact miter intersections."""
    count = len(points)
    area = sum(
        points[i][0] * points[(i + 1) % count][1]
        - points[(i + 1) % count][0] * points[i][1]
        for i in range(count)
    ) / 2.0
    orientation = 1.0 if area > 0 else -1.0
    lines: list[tuple[float, float, float, float]] = []

    for i in range(count):
        ax, ay = points[i]
        bx, by = points[(i + 1) % count]
        dx, dy = bx - ax, by - ay
        length = math.hypot(dx, dy)
        if length == 0:
            continue
        nx, ny = dy / length * orientation, -dx / length * orientation
        lines.append((ax + nx * distance, ay + ny * distance, dx, dy))

    result: list[Point] = []
    for i in range(len(lines)):
        x1, y1, dx1, dy1 = lines[i - 1]
        x2, y2, dx2, dy2 = lines[i]
        denominator = dx1 * dy2 - dy1 * dx2
        if abs(denominator) < 1e-9:
            result.append((x2, y2))
            continue
        t = ((x2 - x1) * dy2 - (y2 - y1) * dx2) / denominator
        result.append((x1 + t * dx1, y1 + t * dy1))
    return result


def map_master(viewbox: tuple[float, float, float, float], size: int) -> Transform:
    vx, vy, vw, _ = viewbox
    scale = size / vw
    return lambda point: ((point[0] - vx) * scale, (point[1] - vy) * scale)


def downsample_mask(image: Image.Image, size: int) -> Image.Image:
    return image.resize((size, size), Image.Resampling.BOX)


def compose_premultiplied(
    silhouette: Image.Image, gold: Image.Image, background: tuple[int, int, int]
) -> Image.Image:
    """Turn box-filtered coverage masks into straight sRGB RGBA."""
    width, height = silhouette.size
    output = Image.new("RGBA", (width, height))
    source_silhouette = iter(silhouette.getdata())
    source_gold = iter(gold.getdata())
    pixels: list[tuple[int, int, int, int]] = []
    bg = background
    foreground = (0xD7, 0xBB, 0x81)

    for alpha_i, gold_i in zip(source_silhouette, source_gold):
        if alpha_i == 0:
            pixels.append((0, 0, 0, 0))
            continue
        alpha = alpha_i / 255.0
        gold_fraction = min(gold_i / 255.0, alpha)
        ratio = gold_fraction / alpha
        rgb = tuple(
            int(round(bg[channel] + (foreground[channel] - bg[channel]) * ratio))
            for channel in range(3)
        )
        pixels.append((*rgb, alpha_i))

    output.putdata(pixels)
    return output


Config = tuple[int, tuple[float, float, float, float], float, float | None, int]


def render_icon(
    commands_hex: Sequence[Command],
    commands_wave: Sequence[Command],
    size: int,
    transform_hex: Transform,
    transform_wave: Transform,
    frame_width: float,
    wave_width: float,
    supersample: int,
    background: tuple[int, int, int],
) -> tuple[Image.Image, Image.Image]:
    """Rasterize with premultiplied coverage; return RGBA and master gold mask."""
    big = size * supersample
    centerline = flatten_commands(transform_commands(commands_hex, transform_hex))[0]
    if centerline[-1] == centerline[0]:
        centerline = centerline[:-1]
    outer_polygon = offset_polygon(centerline, frame_width / 2.0)
    inner_polygon = offset_polygon(centerline, -frame_width / 2.0)
    wave_paths = flatten_commands(transform_commands(commands_wave, transform_wave))

    def scaled(points: Iterable[Point]) -> list[tuple[float, float]]:
        return [(x * supersample, y * supersample) for x, y in points]

    silhouette = Image.new("L", (big, big), 0)
    gold = Image.new("L", (big, big), 0)
    ImageDraw.Draw(silhouette).polygon(scaled(outer_polygon), fill=255)

    gold_draw = ImageDraw.Draw(gold)
    gold_draw.polygon(scaled(outer_polygon), fill=255)
    gold_draw.polygon(scaled(inner_polygon), fill=0)

    line_width = max(1, int(round(wave_width * supersample)))
    for wave in wave_paths:
        closed = wave + [wave[0]]
        gold_draw.polygon(scaled(wave), fill=255)
        if wave_width > 0:
            gold_draw.line(
                scaled(closed),
                fill=255,
                width=line_width,
                joint="curve",
            )
            radius = line_width / 2.0
            for x, y in scaled(wave):
                gold_draw.ellipse(
                    (x - radius, y - radius, x + radius, y + radius), fill=255
                )

    silhouette_small = downsample_mask(silhouette, size)
    gold_small = downsample_mask(gold, size)
    rgba = compose_premultiplied(silhouette_small, gold_small, background)
    return rgba, gold_small


def svg_path(commands: Sequence[Command]) -> str:
    parts: list[str] = []
    for name, values in commands:
        if name == "Z":
            parts.append("Z")
            continue
        nums = " ".join(
            f"{value:.3f}".rstrip("0").rstrip(".") for value in values
        )
        parts.append(f"{name}{nums}")
    return " ".join(parts)


def optical_spec(
    size: int,
) -> tuple[float, float, tuple[float, float, float, float], float, float]:
    """Return viewBox, frame stroke, wave stroke and x limits in master units."""
    if size <= 32:
        viewbox = (64.0, 64.0, 896.0, 896.0)
        frame_target = {24: 1.25, 28: 1.15, 32: 1.10}[size]
        frame_stroke = viewbox[2] * frame_target / size
        wave_stroke = max(0.0, viewbox[2] / size - 14.0)
        wave_radius = wave_stroke / 2.0
        one_pixel = 1.25 * viewbox[2] / size
        inner_left = 178.0 + frame_stroke / 2.0
        inner_right = 846.0 - frame_stroke / 2.0
        wave_left = math.ceil(inner_left + one_pixel + wave_radius)
        wave_right = math.floor(inner_right - one_pixel - wave_radius)
        return viewbox, frame_stroke, wave_stroke, float(wave_left), float(wave_right)
    if size == 48:
        return (0.0, 0.0, 1024.0, 1024.0), 1024.0 * 1.30 / 48.0, 8.0, 0.0, 1024.0
    if size == 64:
        return (0.0, 0.0, 1024.0, 1024.0), 1024.0 * 1.35 / 64.0, 4.0, 0.0, 1024.0
    return (0.0, 0.0, 1024.0, 1024.0), 14.0, 0.0, 0.0, 1024.0


def render_16(
    commands_hex: Sequence[Command],
    commands_wave: Sequence[Command],
    background: tuple[int, int, int],
) -> tuple[Image.Image, Image.Image]:
    """Hand-aligned 16 px glyph: 14 px frame, 1 px stroke, 6/3/2 px peaks."""

    def transform_hex(point: Point) -> Point:
        x, y = point
        # The vertical fit is a 14 px optical box; the horizontal sides land on
        # pixels 2 and 14 with a 1 px mitered frame.
        return (
            8.0 + (x - 512.0) * (6.0 / 334.0),
            8.0 + (y - 512.0) * (6.4 / 390.0),
        )

    def transform_wave(point: Point) -> Point:
        x, y = point
        # Slight horizontal compression keeps all five peaks while leaving a
        # complete night-blue pixel between the longest arms and the frame.
        tx = 8.0 + (x - 512.0) * (0.85 / 56.0)
        ty = 8.0 + (y - 512.0) / 56.0
        return min(max(tx, 3.75), 12.25), ty

    image, gold = render_icon(
        commands_hex,
        commands_wave,
        size=16,
        transform_hex=transform_hex,
        transform_wave=transform_wave,
        frame_width=1.0,
        wave_width=0.5,
        supersample=8,
        background=background,
    )
    return image, gold


def render_small_icon(
    commands_hex: Sequence[Command],
    commands_wave: Sequence[Command],
    size: int,
    background: tuple[int, int, int],
    frame_color: tuple[int, int, int],
) -> tuple[Image.Image, Image.Image]:
    """Render an optically enlarged, two-tone small icon directly in pixels."""
    spec = SMALL_VARIANTS[size]
    frame_width = float(spec["frame"])
    wave_width = float(spec["wave"])
    target_rows = float(spec["rows"])
    clearance = float(spec["clearance"])

    centerline = flatten_commands(commands_hex)[0]
    if centerline[-1] == centerline[0]:
        centerline = centerline[:-1]
    unit_centerline = [(x - 512.0, y - 512.0) for x, y in centerline]
    unit_top = min(y for _, y in unit_centerline)
    unit_bottom = max(y for _, y in unit_centerline)
    unit_height = unit_bottom - unit_top

    # offset_polygon adds a fixed number of final pixels after the centerline
    # is transformed.  Measure that frame expansion first, then choose the
    # master scale that makes the complete outer silhouette ``target_rows``
    # pixels tall.  This avoids feeding a viewBox crop into a resize.
    expanded_unit = offset_polygon(unit_centerline, frame_width / 2.0)
    frame_expansion = (
        max(y for _, y in expanded_unit) - min(y for _, y in expanded_unit)
    ) - unit_height
    # Keep the miter tips a tiny distance inside their target pixel
    # boundaries.  A mathematically exact boundary can round to the adjacent
    # supersampled row and add a faint extra alpha row to the final image.
    safe_rows = target_rows - 0.02
    scale = (safe_rows - frame_expansion) / unit_height
    center_x = size / 2.0
    # An odd number of rows on an even pixel canvas has half-pixel bounds.
    # Shifting the center by half a pixel aligns both miter tips to pixel
    # boundaries and prevents one faint row from spoiling the height target.
    center_y = size / 2.0 + (0.5 if int(target_rows) % 2 else 0.0)

    def transform(point: Point) -> Point:
        x, y = point
        return center_x + (x - 512.0) * scale, center_y + (y - 512.0) * scale

    inner_x = 178.0 + (frame_width / 2.0 + clearance) / scale
    inner_right = 846.0 - (frame_width / 2.0 + clearance) / scale
    waveform = clamp_wave_x(commands_wave, inner_x, inner_right)

    supersample = 8
    big = size * supersample
    transformed_hex = transform_commands(commands_hex, transform)
    transformed_wave = transform_commands(waveform, transform)
    transformed_centerline = transform_commands(commands_hex, transform)

    centerline_pixels = flatten_commands(transformed_centerline)[0]
    if centerline_pixels[-1] == centerline_pixels[0]:
        centerline_pixels = centerline_pixels[:-1]
    outer_polygon = offset_polygon(centerline_pixels, frame_width / 2.0)
    inner_polygon = offset_polygon(centerline_pixels, -frame_width / 2.0)

    def scaled(points: Iterable[Point]) -> list[tuple[float, float]]:
        return [(x * supersample, y * supersample) for x, y in points]

    silhouette = Image.new("L", (big, big), 0)
    ImageDraw.Draw(silhouette).polygon(scaled(outer_polygon), fill=255)

    frame_mask = Image.new("L", (big, big), 0)
    frame_draw = ImageDraw.Draw(frame_mask)
    frame_draw.polygon(scaled(outer_polygon), fill=255)
    frame_draw.polygon(scaled(inner_polygon), fill=0)

    highlight = Image.new("L", (big, big), 0)
    highlight_draw = ImageDraw.Draw(highlight)
    line_width = max(1, int(round(wave_width * supersample)))
    wave_paths = flatten_commands(transformed_wave)
    for wave in wave_paths:
        highlight_draw.polygon(scaled(wave), fill=255)
        highlight_draw.line(
            scaled(wave + [wave[0]]),
            fill=255,
            width=line_width,
            joint="curve",
        )
        radius = line_width / 2.0
        for x, y in scaled(wave):
            highlight_draw.ellipse(
                (x - radius, y - radius, x + radius, y + radius), fill=255
            )

    # Downsample premultiplied material channels, then divide by the alpha
    # coverage.  At a transparent fringe this retains the frame/highlight RGB
    # instead of averaging it toward transparent black (which reads as grey).
    alpha_small = downsample_mask(silhouette, size)
    zeros = Image.new("L", (big, big), 0)
    channels_small: list[Image.Image] = []
    for index in range(3):
        channel = Image.new("L", (big, big), background[index])
        channel.paste(frame_color[index], mask=frame_mask)
        channel.paste(SMALL_HIGHLIGHT[index], mask=highlight)
        channel = Image.composite(channel, zeros, silhouette)
        channels_small.append(downsample_mask(channel, size))

    output = Image.new("RGBA", (size, size))
    alpha_pixels = list(alpha_small.getdata())
    red_pixels = list(channels_small[0].getdata())
    green_pixels = list(channels_small[1].getdata())
    blue_pixels = list(channels_small[2].getdata())
    pixels: list[tuple[int, int, int, int]] = []
    for alpha, red, green, blue in zip(
        alpha_pixels, red_pixels, green_pixels, blue_pixels
    ):
        if alpha == 0:
            pixels.append((0, 0, 0, 0))
            continue
        pixels.append(
            (
                min(255, int(round(red * 255 / alpha))),
                min(255, int(round(green * 255 / alpha))),
                min(255, int(round(blue * 255 / alpha))),
                alpha,
            )
        )
    output.putdata(pixels)
    return output, highlight.resize((size, size), Image.Resampling.BOX)


def render_size(
    commands_hex: Sequence[Command],
    commands_wave: Sequence[Command],
    size: int,
    colors: tuple[tuple[int, int, int], str, str],
) -> tuple[Image.Image, Image.Image]:
    background, _, _ = colors
    if size == 16:
        return render_16(commands_hex, commands_wave, background)

    if size == 28:
        viewbox, frame_stroke, wave_stroke, left, right = optical_spec(size)
    else:
        viewbox, frame_stroke, wave_stroke, left, right = optical_spec(size)

    transform = map_master(viewbox, size)
    commands_wave_optical = (
        clamp_wave_x(commands_wave, left, right)
        if left > 0 or right < 1024
        else commands_wave
    )
    wave_width = wave_stroke * size / viewbox[2] if wave_stroke else 0.0
    supersample = 8 if size <= 64 else 6 if size == 128 else 4
    return render_icon(
        commands_hex,
        commands_wave_optical,
        size=size,
        transform_hex=transform,
        transform_wave=transform,
        frame_width=frame_stroke * size / viewbox[2],
        wave_width=wave_width,
        supersample=supersample,
        background=background,
    )


def load_master() -> tuple[list[Command], list[Command], tuple[int, int, int]]:
    root = ET.parse(MASTER).getroot()
    paths = root.findall("{*}path")
    if len(paths) != 2:
        raise ValueError("master SVG must contain exactly two paths")
    hex_path, wave_path = paths
    commands_hex = parse_path(hex_path.attrib["d"])
    commands_wave = parse_path(wave_path.attrib["d"])
    background_hex = hex_path.attrib["fill"]
    gold_hex = hex_path.attrib["stroke"]
    if wave_path.attrib["fill"].upper() != gold_hex.upper():
        raise ValueError("master fill and stroke colors do not match")
    background = tuple(int(background_hex[i : i + 2], 16) for i in (1, 3, 5))
    return commands_hex, commands_wave, background


def write_small_svg(
    commands_hex: Sequence[Command],
    commands_wave: Sequence[Command],
    background_hex: str,
    gold_hex: str,
    frame_stroke: float,
    wave_stroke: float,
) -> None:
    viewbox, _, _, left, right = optical_spec(28)
    wave = clamp_wave_x(commands_wave, left, right)
    vx, vy, vw, vh = (int(value) for value in viewbox)
    wave_stroke_px = wave_stroke
    content = f"""<svg xmlns="http://www.w3.org/2000/svg" width="28" height="28" viewBox="{vx} {vy} {vw} {vh}">
  <path d="{svg_path(commands_hex)}" fill="{background_hex}"
        stroke="{gold_hex}" stroke-width="{frame_stroke:.2f}" stroke-linejoin="miter"/>
  <path fill="{gold_hex}" stroke="{gold_hex}" stroke-width="{wave_stroke_px:.2f}"
        stroke-linejoin="round" d="{svg_path(wave)}"/>
</svg>
"""
    SMALL_SVG.write_text(content, encoding="utf-8")


def png_bytes(image: Image.Image) -> bytes:
    from io import BytesIO

    buffer = BytesIO()
    image.save(buffer, format="PNG", optimize=True)
    return buffer.getvalue()


def bmp_ico_payload(image: Image.Image) -> bytes:
    """Encode an RGBA image as a 32-bit ICO DIB with a legacy AND mask."""
    width, height = image.size
    rgba = image.convert("RGBA")
    xor = bytearray()
    mask_row_bytes = ((width + 31) // 32) * 4
    xor_rows: list[bytes] = []
    and_rows: list[bytes] = []

    for y in range(height - 1, -1, -1):
        row = bytearray()
        mask = bytearray(mask_row_bytes)
        for x in range(width):
            r, g, b, a = rgba.getpixel((x, y))
            row.extend((b, g, r, a))
            if a == 0:
                mask[x // 8] |= 1 << (7 - (x % 8))
        xor_rows.append(bytes(row))
        and_rows.append(bytes(mask))

    for row in xor_rows:
        xor.extend(row)
    for row in and_rows:
        xor.extend(row)

    header = struct.pack(
        "<IIIHHIIIIII",
        40,
        width,
        height * 2,
        1,
        32,
        0,
        len(xor),
        0,
        0,
        0,
        0,
    )
    return header + bytes(xor)


def write_ico(frame_paths: Sequence[tuple[int, Path]], output: Path) -> None:
    """Pack seven independently rendered frames; 256 uses PNG compression."""
    ordered = sorted(frame_paths, key=lambda item: (item[0] != 32, item[0]))
    payloads: list[tuple[int, bytes]] = []
    for size, path in ordered:
        image = Image.open(path).convert("RGBA")
        payloads.append(
            (size, png_bytes(image) if size == 256 else bmp_ico_payload(image))
        )

    header = struct.pack("<HHH", 0, 1, len(payloads))
    offset = 6 + 16 * len(payloads)
    directory = bytearray()
    body = bytearray()
    for size, payload in payloads:
        width = 0 if size == 256 else size
        height = 0 if size == 256 else size
        directory.extend(
            struct.pack(
                "<BBBBHHII",
                width,
                height,
                0,
                0,
                1,
                32,
                len(payload),
                offset,
            )
        )
        body.extend(payload)
        offset += len(payload)
    output.write_bytes(header + directory + body)


def decode_ico_payload(payload: bytes, expected_size: int) -> Image.Image:
    if payload[:8] == b"\x89PNG\r\n\x1a\n":
        from io import BytesIO

        image = Image.open(BytesIO(payload)).convert("RGBA")
        if image.size != (expected_size, expected_size):
            raise AssertionError("PNG ICO payload size mismatch")
        return image

    dib_size, width, doubled_height, planes, depth = struct.unpack_from(
        "<IiiHH", payload, 0
    )
    if (dib_size, planes, depth) != (40, 1, 32):
        raise AssertionError("invalid 32-bit ICO DIB header")
    height = doubled_height // 2
    if width != expected_size or height != expected_size:
        raise AssertionError("BMP ICO payload size mismatch")
    offset = 40
    stride = width * 4
    image = Image.new("RGBA", (width, height))
    pixels = image.load()
    for y in range(height):
        source_row = height - 1 - y
        row = offset + source_row * stride
        for x in range(width):
            b, g, r, a = payload[row + x * 4 : row + x * 4 + 4]
            pixels[x, y] = (r, g, b, a)
    return image


def verify_ico(path: Path, expected: Sequence[int]) -> list[tuple[int, str, int]]:
    data = path.read_bytes()
    reserved, kind, count = struct.unpack_from("<HHH", data, 0)
    if (reserved, kind, count) != (0, 1, len(expected)):
        raise AssertionError("invalid ICO directory")
    result: list[tuple[int, str, int]] = []
    for index, expected_size in enumerate(expected):
        width, height, _, _, planes, depth, length, offset = struct.unpack_from(
            "<BBBBHHII", data, 6 + index * 16
        )
        size = expected_size if width == 0 else width
        if height != width or size != expected_size:
            raise AssertionError(f"ICO frame {index} size mismatch")
        if planes != 1 or depth != 32:
            raise AssertionError("ICO frame is not 32-bit")
        payload = data[offset : offset + length]
        if len(payload) != length:
            raise AssertionError("truncated ICO frame")
        if index == len(expected) - 1 and size == 256:
            if payload[:8] != b"\x89PNG\r\n\x1a\n":
                raise AssertionError("256 frame is not PNG compressed")
            compression = "PNG"
        else:
            if payload[:8] == b"\x89PNG\r\n\x1a\n":
                raise AssertionError("small frame unexpectedly uses PNG")
            dib_size = struct.unpack_from("<I", payload, 0)[0]
            if dib_size != 40:
                raise AssertionError("invalid ICO DIB header")
            compression = "BMP"
        decoded = decode_ico_payload(payload, size)
        alpha = decoded.getchannel("A")
        if alpha.getextrema() != (0, 255):
            raise AssertionError("ICO frame lacks transparency or opacity")
        if decoded.getpixel((0, 0))[3] != 0:
            raise AssertionError("ICO frame corner is not transparent")
        result.append((size, compression, length))
    return result


def verify_assets() -> None:
    expected_files = {
        "16x16.png": 16,
        "24x24.png": 24,
        "32x32.png": 32,
        "48x48.png": 48,
        "64x64.png": 64,
        "128x128.png": 128,
        "128x128@2x.png": 256,
        "icon.png": 512,
    }
    for name, size in expected_files.items():
        image = Image.open(ICON_DIR / name).convert("RGBA")
        if image.size != (size, size):
            raise AssertionError(f"{name} has size {image.size}")
        alpha = image.getchannel("A")
        if alpha.getextrema() != (0, 255):
            raise AssertionError(f"{name} lacks transparent or opaque pixels")
        if image.getpixel((0, 0))[3] != 0:
            raise AssertionError(f"{name} corners are not transparent")
        if size <= 64:
            bbox = alpha.getbbox()
            if bbox is None:
                raise AssertionError(f"{name} has no visible pixels")
            measured_rows = bbox[3] - bbox[1]
            expected_rows = SMALL_VARIANTS[size]["rows"]
            if measured_rows != expected_rows:
                raise AssertionError(
                    f"{name} silhouette height is {measured_rows}px; "
                    f"expected {expected_rows}px"
                )
            bright_pixels = sum(
                1
                for red, green, blue, opacity in image.getdata()
                if opacity == 255 and red >= 235 and green >= 210 and blue >= 160
            )
            if bright_pixels == 0:
                raise AssertionError(f"{name} lacks an opaque gold-white highlight")
    frames = verify_ico(
        ICON_DIR / "icon.ico", expected=[32, 16, 24, 48, 64, 128, 256]
    )
    by_size = {
        16: "16x16.png",
        24: "24x24.png",
        32: "32x32.png",
        48: "48x48.png",
        64: "64x64.png",
        128: "128x128.png",
        256: "128x128@2x.png",
    }
    data = (ICON_DIR / "icon.ico").read_bytes()
    for index, (size, _, length) in enumerate(frames):
        _, _, _, _, _, _, _, offset = struct.unpack_from(
            "<BBBBHHII", data, 6 + index * 16
        )
        embedded = decode_ico_payload(data[offset : offset + length], size)
        source = Image.open(ICON_DIR / by_size[size]).convert("RGBA")
        if embedded.tobytes() != source.tobytes():
            raise AssertionError(f"ICO {size}px frame differs from its PNG render")
    print("ICO frames:", ", ".join(f"{size}px/{kind}" for size, kind, _ in frames))


def generate() -> None:
    commands_hex, commands_wave, background = load_master()
    ICON_DIR.mkdir(parents=True, exist_ok=True)

    root = ET.parse(MASTER).getroot()
    first = root.findall("{*}path")[0]
    background_hex = first.attrib["fill"]
    gold_hex = first.attrib["stroke"]
    _, small_frame_stroke, small_wave_stroke, _, _ = optical_spec(28)
    write_small_svg(
        commands_hex,
        commands_wave,
        background_hex,
        gold_hex,
        small_frame_stroke,
        small_wave_stroke,
    )

    sizes = {
        16: "16x16.png",
        24: "24x24.png",
        32: "32x32.png",
        48: "48x48.png",
        64: "64x64.png",
        128: "128x128.png",
        256: "128x128@2x.png",
        512: "icon.png",
    }
    colors = (background, background_hex, gold_hex)
    gold_rgb = tuple(int(gold_hex[i : i + 2], 16) for i in (1, 3, 5))
    frame_paths: list[tuple[int, Path]] = []
    for size, name in sizes.items():
        if size in SMALL_VARIANTS:
            image, _ = render_small_icon(
                commands_hex, commands_wave, size, background, gold_rgb
            )
        else:
            image, _ = render_size(commands_hex, commands_wave, size, colors)
        path = ICON_DIR / name
        image.save(path, format="PNG", optimize=True)
        if size in {16, 24, 32, 48, 64, 128, 256}:
            frame_paths.append((size, path))
    write_ico(frame_paths, ICON_DIR / "icon.ico")
    verify_assets()


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--verify-only", action="store_true", help="verify generated icon assets"
    )
    args = parser.parse_args()
    if args.verify_only:
        verify_assets()
    else:
        generate()


if __name__ == "__main__":
    main()
