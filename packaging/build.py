"""Build the Windows x64 MSI from the repository root with Python 3.10+."""
from pathlib import Path
import hashlib
import json
import os
import subprocess
import sys
import urllib.request
import zipfile

root = Path(__file__).resolve().parents[1]
os.chdir(root)
out = Path("target/packaging")
out.mkdir(parents=True, exist_ok=True)
version = next(x.split('"')[1] for x in Path("Cargo.toml").read_text().splitlines() if x.startswith("version ="))
url = "https://github.com/wilkker69/ScultaStudio"
archive = out / "wix.zip"
if not archive.exists():
    urllib.request.urlretrieve("https://github.com/wixtoolset/wix3/releases/download/wix3141rtm/wix314-binaries.zip", archive)
if hashlib.sha256(archive.read_bytes()).hexdigest() != "6ac824e1642d6f7277d0ed7ea09411a508f6116ba6fae0aa5f2c7daa2ff43d31":
    sys.exit("Unexpected WiX archive hash")
wix = out / "wix"
with zipfile.ZipFile(archive) as z:
    z.extractall(wix)

env = dict(os.environ, RUSTFLAGS=f"--remap-path-prefix={Path.home()}=/home/build --remap-path-prefix={root}=/sculta")
subprocess.run(["cargo","build","--locked","--release","--bin","sculta-studio"],env=env,check=True)
meta = json.loads(subprocess.check_output(["cargo","metadata","--locked","--format-version","1","--filter-platform","x86_64-pc-windows-msvc"]))
notices = {}
index = []
for pkg in meta["packages"]:
    if not pkg["source"]:
        continue
    name = pkg["name"] + " " + pkg["version"]
    index.append(f"{name} | {pkg['license']} | https://crates.io/crates/{pkg['name']}/{pkg['version']}")
    base = Path(pkg["manifest_path"]).parent
    files = [f for f in base.iterdir() if f.is_file() and f.name.lower().startswith(("license","licence","copying","notice","copyright"))]
    if pkg["name"] == "epaint_default_fonts":
        files.extend((base / "fonts").glob("*.txt"))
    for f in sorted(files):
        body = f.read_text("utf8",errors="replace").strip()
        notices.setdefault(body, []).append(name)
for key in ("BSL-1.0","CC0-1.0","Apache-2.0"):
    link = "https://raw.githubusercontent.com/spdx/license-list-data/v3.26.0/text/" + key + ".txt"
    with urllib.request.urlopen(link,timeout=30) as r:
        notices[r.read().decode("utf8")] = [key]
(out / "Notices.txt").write_text("\n".join(index)+"\n\n"+"\n\n".join(", ".join(names)+"\n"+body for body,names in notices.items()),"utf8")
start = f"Sculta Studio {version}  |  Windows x64\nSource / Codigo-fonte: {url}/tree/v{version}\nHelp / Suporte: {url}/blob/v{version}/SUPPORT.md\n"
(out / "Start.txt").write_text(start,"utf8")
license_text = start + "\n" + Path("LICENSE").read_text("utf8")
rtf = "".join("\\par\n" if c=="\n" else "\\"+c if c in "\\{}" else c if ord(c)<128 else "\\u"+str(ord(c))+"?" for c in license_text)
(out / "License.rtf").write_text("{\\rtf1\\ansi\\uc1\\fs19 "+rtf+"}","ascii")
obj = out / "Studio.wixobj"
msi = out / f"ScultaStudio-{version}-win64.msi"
subprocess.run([wix/"candle.exe","-arch","x64","-dVersion="+version,"-out",obj,"packaging/Studio.wxs"],check=True)
subprocess.run([wix/"light.exe","-ext",wix/"WixUIExtension.dll","-out",msi,obj],check=True)
digest = hashlib.sha256(msi.read_bytes()).hexdigest()
msi.with_suffix(".msi.sha256").write_text(digest+"  "+msi.name+"\n","ascii")
print(msi,digest)
