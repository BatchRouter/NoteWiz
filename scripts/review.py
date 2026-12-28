"""Build the local Windows preview with a local DesignWiz pin and BuildWiz tooling."""
import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

root = Path(__file__).resolve().parents[1]
os.chdir(root)
args = argparse.ArgumentParser(description=__doc__)
args.add_argument("design", type=Path)
args.add_argument("build", type=Path)
args.add_argument("--check-only", action="store_true")
opts = args.parse_args()
sys.path.insert(0, str(opts.build.resolve() / "scripts"))
import app
import ewz

def run(*words):
    subprocess.run(words, check=True)

# Use the local DesignWiz checkout while preserving Cargo source identities.
# This override is scoped to child processes of this script.
n = int(os.environ.get("GIT_CONFIG_COUNT", "0"))
os.environ.update({
    "CARGO_NET_GIT_FETCH_WITH_CLI": "true",
    "GIT_CONFIG_COUNT": str(n+1),
    f"GIT_CONFIG_KEY_{n}": f"url.{opts.design.resolve().as_uri()}.insteadOf",
    f"GIT_CONFIG_VALUE_{n}": "https://github.com/BatchRouter/DesignWiz.git",
})
cfg = app.settings()
version = app.version()
env = app.environment(cfg,version)
# Keep the already configured host toolchain for local development.
env.pop("RUSTUP_TOOLCHAIN", None)
if "windows-gnu" in subprocess.check_output(["rustc", "-vV"], text=True):
    # BuildWiz forces MSVC static runtime linking on Windows. The GNU host does not use it.
    env.pop("RUSTFLAGS", None)
os.environ.update(env)
run("cargo","fmt","--all","--","--check")
run("cargo","test","--locked")
run("cargo","clippy","--locked","--all-targets","--","-D","warnings")
if opts.check_only:
    sys.exit(0)

target = subprocess.check_output(["rustc","-vV"],text=True).split("host: ")[1].splitlines()[0]
if target not in ("x86_64-pc-windows-gnu","x86_64-pc-windows-msvc"):
    sys.exit("This local preview is for Windows x64 only.")
run("cargo","build","--locked","--release")
programs = Path(os.environ.get("CARGO_TARGET_DIR","target")).resolve() / "release"
dist = root / "dist"
dist.mkdir(exist_ok=True)
assert subprocess.check_output([programs / "notewiz.exe", "--version"],text=True).strip() == f"notewiz {version}"
with tempfile.TemporaryDirectory(dir=dist) as work:
    docs = Path(work) / "documents"
    run(sys.executable,"-B",app.HERE / "notices.py",target,docs)
    (docs / "CLOUD.md").write_bytes((root / "CLOUD.md").read_bytes())
    app.powershell("windows/package.ps1","-Architecture","x64","-Programs",programs,"-Documents",docs,"-Output",dist)
    info = ewz.recipe({**cfg,"systems":["windows-x64"]},version,dist,Path(work))
    recipe = Path(work) / "recipe.json"
    recipe.write_text(json.dumps(info),encoding="utf-8")
    packed = Path(work) / "NoteWiz-Preview.ewz"
    run("ewiz","pack",recipe,"--platform-specific","--test","-o",packed)
    run("pwsh","-NoProfile","-File","scripts/smoke.ps1","-Archive",dist / "notewiz-windows-x64.zip")
    os.replace(packed, dist / packed.name)
    for artifact in docs.iterdir():
        shutil.copyfile(artifact, dist / artifact.name)
    shutil.copyfile(programs / "notewiz.exe", dist / "NoteWiz.exe")
