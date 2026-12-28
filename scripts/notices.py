"""Collect notices for the resolved Windows build from local Cargo sources."""
import json, pathlib, subprocess
P=pathlib.Path
m=json.loads(subprocess.check_output(["cargo","metadata","--locked","--format-version","1","--filter-platform","x86_64-pc-windows-msvc"]))
with P("dist/THIRD-PARTY.txt").open("w",encoding="utf-8") as o:
    for pkg in sorted(m["packages"],key=lambda p:p["name"]):
        if pkg["name"]=="notewiz": continue
        print("\n",pkg["name"],pkg["version"],pkg["license"],pkg["repository"],file=o)
        root=P(pkg["manifest_path"]).parent
        files=set()
        for d in [root,root/"licenses",root/"fonts"]:
            if d.is_dir():
                files.update(f for f in d.iterdir() if f.is_file() and f.name.lower().startswith(("license","copying","notice","ofl","copyright","unlicense","mit","apache")))
        if pkg["name"]=="wiz-ui":
            files.update(root.parent.parent.glob("LICENSE*"))
        for f in sorted(files):
            print(f.name,f.read_text(encoding="utf-8",errors="replace"),file=o)
