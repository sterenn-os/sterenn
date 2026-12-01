#!/usr/bin/python3
"""Write the Sterenn OS logo as terminal art for fastfetch.

Writes system_files/usr/share/ublue-os/fastfetch/sterenn-{dark,light}.txt
(24-bit color art, shown by `fastfetch` through ublue-fastfetch). The light
version uses the mark's colors for light backgrounds (branding/logo/mark.py),
where its palest blue would fade away.

The art is text: each cell that holds part of the mark is one glyph of the
Sterenn Prompt font (branding/prompt-font), which draws the mark's exact
shape inside that cell, in the cell's color. So the disc is as round and its
edges as smooth as text, at any zoom. Cells keep the terminal's own
background (no background colors): the Sterenn OS terminal is translucent,
and an opaque background would show as dark squares around the shapes.

Needs fontTools: python3 branding/fastfetch/build.py
"""

import importlib.util
import pathlib
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "branding/logo"))
import mark  # noqa: E402

OUT = ROOT / "system_files/usr/share/ublue-os/fastfetch"
spec = importlib.util.spec_from_file_location("prompt_font", ROOT / "branding/prompt-font/build.py")
prompt_font = importlib.util.module_from_spec(spec)
spec.loader.exec_module(prompt_font)


def sgr(color: str, first: bool) -> str:
    """The escape sequence giving a color. The first one of a line also turns
    off bold: fastfetch starts logo lines in bold (display.brightColor), and
    some terminals draw bold by thickening the glyphs."""
    r, g, b = (int(color[i:i + 2], 16) for i in (1, 3, 5))
    return f"\x1b[{'22;' if first else ''}38;2;{r};{g};{b}m"


def render(colors, out: pathlib.Path) -> None:
    _, layout = prompt_font.logo_glyphs()
    lines = []
    for cells in layout:
        while cells and cells[-1] is None:  # no trailing empty cells
            cells = cells[:-1]
        line, current = "", None
        for cell in cells:
            if cell is None:
                line += " "
                continue
            band, code = cell
            if colors[band] != current:
                line += sgr(colors[band], current is None)
                current = colors[band]
            line += chr(code)
        lines.append(line + "\x1b[0m")
    out.write_text("".join(f"{line}\n" for line in lines))
    print(f"{out.relative_to(ROOT)}: {len(lines)} lines")


def main() -> None:
    OUT.mkdir(parents=True, exist_ok=True)
    render(mark.COLORS, OUT / "sterenn-dark.txt")
    render(mark.COLORS_LIGHT, OUT / "sterenn-light.txt")


if __name__ == "__main__":
    main()
