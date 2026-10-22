#!/usr/bin/env python3
"""Generate the animation test fixtures under src/testdata/.

Run from the repository root:  python3 scratch/make_animation_fixtures.py

Fixtures are tiny (4x4) so they stay in git without bloating the tree.
`image` 0.25 can encode animated GIF but not APNG or animated WebP, so those
two come from Pillow.
"""

from pathlib import Path

from PIL import Image

OUT = Path(__file__).resolve().parent.parent / "src" / "testdata"

RED = (255, 0, 0, 255)
GREEN = (0, 255, 0, 255)
BLUE = (0, 0, 255, 255)


def frames() -> list[Image.Image]:
    return [Image.new("RGBA", (4, 4), c) for c in (RED, GREEN, BLUE)]


def main() -> None:
    OUT.mkdir(parents=True, exist_ok=True)
    images = frames()
    durations = [50, 100, 150]

    # APNG: loop 2 means two total plays (image's LoopCount::Finite(2)).
    images[0].save(
        OUT / "anim_3frame.png",
        format="PNG",
        save_all=True,
        append_images=images[1:],
        duration=durations,
        loop=2,
    )

    # Animated WebP, lossless, looping forever.
    images[0].save(
        OUT / "anim_3frame.webp",
        format="WEBP",
        save_all=True,
        append_images=images[1:],
        duration=durations,
        loop=0,
        lossless=True,
    )

    # GIF with per-frame delays and an infinite loop. Pillow quantises to the
    # palette; the primaries survive.
    images[0].save(
        OUT / "anim_3frame.gif",
        format="GIF",
        save_all=True,
        append_images=images[1:],
        duration=durations,
        loop=0,
    )

    # Static GIF: one frame, so it must not be treated as an animation.
    images[0].save(OUT / "still.gif", format="GIF")

    for path in sorted(OUT.iterdir()):
        print(f"{path.name}: {path.stat().st_size} bytes")


if __name__ == "__main__":
    main()
