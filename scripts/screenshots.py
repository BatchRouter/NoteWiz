"""Exercise the actual debug desktop UI against temporary Markdown documents."""

import os
from pathlib import Path
import shutil
import struct
import subprocess
import sys
import tempfile

out = Path(sys.argv[1]).resolve()
binary = "notewiz.exe" if os.name == "nt" else "notewiz"
program = Path(os.environ.get("CARGO_TARGET_DIR", "target")).resolve() / "debug" / binary
scenes = (
    "workspace appearance editor sync github vault shortcuts about commands new graph reading"
).split()
notes = {
    "Projects/Studio garden": """# Studio garden

A small space to grow herbs, take a break and watch the seasons change.

## This weekend

- [x] Sketch the layout in [[Garden plan]]
- [ ] Pick up soil and terracotta pots
- [ ] Add watering days to [[Weekly rhythm]]

## Planting notes

Start with basil, mint and rosemary. Leave room for the tomatoes along the south wall.

**Next visit**  Bring the camera and update [[Field journal]].

#garden  #projects  #spring
""",
    "Projects/Garden plan": "# Garden plan\n\nSee [[Studio garden]] for the planting list.\n",
    "Projects/Reading nook": "# Reading nook\n\nChoose a lamp.",
    "Journal/Field journal": "# Field journal\n\nVisit the [[Studio garden]] after lunch.\n",
    "Journal/Weekly rhythm": "# Weekly rhythm\n\nMonday and Thursday are watering days.",
    "Ideas/Books to read": "# Books to read\n\n- A guide to urban gardens",
    "Ideas/Weekend trips": "# Weekend trips",
    "Ideas/Workshop": "# Workshop",
    "Welcome": "# Welcome\n\nOpen [[Studio garden]] for this week's project."
}


with tempfile.TemporaryDirectory() as tmp:
    root = Path(tmp) / "Documents" / "Notebook"
    for title, text in notes.items():
        path = root / (title + ".md")
        path.parent.mkdir(exist_ok=True, parents=True)
        path.write_text(text, encoding="utf-8")
    (root / ".notewiz-screenshot-fixture").touch()

    for mode in ("Desktop", "Compact"):
        dest = out / mode
        dest.mkdir(exist_ok=True, parents=True)
        # Fresh output prevents an old screenshot from making a failed run pass.
        capture = Path(tmp) / mode
        capture.mkdir()
        env = dict(os.environ, NOTEWIZ_PREVIEW=mode, NOTEWIZ_SHOTS=str(capture))
        startup = None
        if os.name == "nt":
            startup = subprocess.STARTUPINFO()
            startup.dwFlags |= subprocess.STARTF_USESHOWWINDOW
            startup.wShowWindow = subprocess.SW_HIDE
        subprocess.run(
            [program, root.relative_to(tmp)], cwd=tmp, env=env, check=True,
            timeout=150, startupinfo=startup,
        )
        for name in scenes:
            path = capture / (name + ".png")
            with path.open("rb") as file:
                header = file.read(24)
            if not header.startswith(b"\x89PNG\r\n\x1a\n") or path.stat().st_size < 10000:
                raise ValueError(f"Invalid screenshot for {mode}/{name}")
            width, height = struct.unpack(">II", header[16:24])
            print(f"{mode}/{name} {width}x{height}", flush=True)
            shutil.copyfile(path, dest / path.name)
