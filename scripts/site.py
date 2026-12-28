"""Check the BuildWiz site and show installers only when their artifacts exist.

For offline review, run from the NoteWiz checkout:
    python scripts/site.py --buildwiz PATH --designwiz PATH --out PATH [--archive PATH]
"""

from argparse import ArgumentParser
import html
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
from tempfile import TemporaryDirectory
import tomllib

ROOT = Path(__file__).resolve().parents[1]
GITHUB = "https://github.com/BatchRouter/NoteWiz"
PACKAGES = "<!-- packages -->"


def installers(site, links, instructions=""):
    page = site / "index.html"
    source = page.read_text(encoding="utf-8")
    if source.count(PACKAGES) != 1:
        raise ValueError("Expected one package list in the install section")
    buttons = "\n".join(f'<a class="button" href="{html.escape(url)}">{label}</a>' for label, url in links)
    panel = f'<div class="downloads">{buttons}</div>{instructions}'
    page.write_text(source.replace(PACKAGES, panel), encoding="utf-8")


def release(site):
    version = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))["package"]["version"]
    result = subprocess.run(
        ["gh", "release", "view", f"v{version}", "--repo", "BatchRouter/NoteWiz",
         "--json", "assets,isDraft,isPrerelease,url"],
        capture_output=True, text=True, check=False,
    )
    if result.returncode:
        print(result.stderr, file=sys.stderr)
        Path(os.environ["HOLD"]).write_text("Awaiting the NoteWiz release", encoding="utf-8")
        return
    info = json.loads(result.stdout)
    if info["isDraft"] or info["isPrerelease"]:
        Path(os.environ["HOLD"]).write_text("Awaiting public packages", encoding="utf-8")
        return
    assets = {asset["name"]: asset["url"] for asset in info["assets"] if asset["size"] > 0}
    packages = [
        ("Windows x64", "notewiz-windows-x64-setup.exe"),
        ("Windows ARM64", "notewiz-windows-arm64-setup.exe"),
        ("macOS", "notewiz-macos-universal.dmg"),
        ("Linux x64", "notewiz-linux-x64.deb"),
        ("Linux ARM64", "notewiz-linux-arm64.deb"),
        ("Universal .ewz", "NoteWiz-Setup.ewz"),
        ("Checksums", "SHA256SUMS"),
    ]
    links = [(label, assets[name]) for label, name in packages]
    installers(site, [*links, (f"All v{version} downloads", info["url"])])


def offline_demo(site):
    # Keep typing in the demo private, including on the hosted page.
    for page in site.glob("*.html"):
        source = page.read_text(encoding="utf-8")
        lines = [line for line in source.splitlines() if "wiz-analytics." not in line]
        page.write_text("\n".join(lines) + "\n", encoding="utf-8")


def local(site, archive):
    # The shared shell normally links to the product's public repository.
    for file in ("README.md", "CLOUD.md", "LICENSE"):
        shutil.copyfile(ROOT / file, site / (file + ".txt"))
    for page in site.glob("*.html"):
        source = page.read_text(encoding="utf-8")
        prefix = "./" if page.name == "index.html" else "../NoteWiz/"
        for file in ("README.md", "CLOUD.md", "LICENSE"):
            source = source.replace(f"{GITHUB}/blob/main/{file}", f"{prefix}{file}.txt")
        source = source.replace(f'<a href="{GITHUB}/issues">Report an issue</a>', "")
        source = source.replace(f'<a href="{GITHUB}">Source</a>', "")
        source = source.replace(f'<a href="{GITHUB}">GitHub</a>', '<a href="#sync">Sync</a>' if page.name == "index.html" else "")
        for app in ("StartWiz", "StoreWiz"):
            source = source.replace(f"https://batchrouter.github.io/{app}/", f"../{app}/index.html")
        source = source.replace('href="./"', 'href="./index.html"')
        page.write_text(source, encoding="utf-8")
    if archive:
        shutil.copyfile(archive, site / archive.name)
        installers(site, [("Download Windows x64 ZIP", archive.name)],
                   "<p>Extract the ZIP and open <code>NoteWiz.exe</code>.</p>")


def preview():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--buildwiz", type=Path, required=True)
    parser.add_argument("--designwiz", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--archive", type=Path)
    args = parser.parse_args()
    os.chdir(ROOT)
    with TemporaryDirectory() as temp:
        site = Path(temp) / "NoteWiz"
        subprocess.run(
            [sys.executable, "-B", str(args.buildwiz / "scripts/website.py"), str(args.designwiz), str(site)],
            env={**os.environ, "PRODUCT": "NoteWiz", "CHECK": "", "PUBLISH": "false"},
            check=True,
        )
        offline_demo(site)
        local(site, args.archive)
        shutil.copytree(site, args.out, dirs_exist_ok=True)
    print(f"Open {(args.out / 'index.html').resolve()}")


if __name__ == "__main__":
    if "SITE" in os.environ and "HOLD" in os.environ:
        offline_demo(Path(os.environ["SITE"]))
        if os.environ.get("PUBLISH") == "true":
            release(Path(os.environ["SITE"]))
    else:
        preview()
