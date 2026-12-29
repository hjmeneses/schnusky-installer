"""Arma index.json: data/items.json (a mano) + la última release de cada repo.

Uso: python tools/make-index.py [--out data/index.json]
Necesita gh con sesión (o GH_TOKEN en una Action).

Si un repo falla se conserva lo que decía la lista anterior y se avisa. Si es nuevo y falla, se
detiene sin escribir. Si nada cambió, no toca el archivo.
"""

import argparse
import datetime
import hashlib
import json
import pathlib
import re
import subprocess
import sys
import urllib.request

ROOT = pathlib.Path(__file__).resolve().parent.parent
CATALOG = "https://raw.githubusercontent.com/hjmeneses/schnusky-plugin-catalog/data/v1/catalog.json"
SELF = "hjmeneses/schnusky-installer"
RAW = "https://raw.githubusercontent.com"
MIN_OBS = "33.0.2"  # para los que el catálogo aún no conoce

# Lo que se instala de un pack: español en la raíz, inglés en en/. Pruebas, imágenes y herramientas no.
PACK = re.compile(r"(en/)?[A-Za-z0-9_-]+\.(shader|lua)|sounds/[A-Za-z0-9_-]+\.wav|LICENSE")


def fetch(url):
    with urllib.request.urlopen(url, timeout=60) as r:
        return r.read()


def api(path):
    out = subprocess.run(["gh", "api", path], capture_output=True)
    if out.returncode:
        raise ValueError(out.stderr.decode("utf8", "replace").strip())
    return json.loads(out.stdout.decode("utf8"))


def plugin(repo, release, catalog):
    zips = [a for a in release["assets"] if a["name"].endswith("-windows-x64.zip")]
    if len(zips) != 1 or not (zips[0].get("digest") or "").startswith("sha256:"):
        raise ValueError("falta el zip de Windows o su suma")
    return {
        "minObs": catalog.get(f"github:{repo}", {}).get("minObs") or MIN_OBS,
        "zip": {
            "url": zips[0]["browser_download_url"],
            "size": zips[0]["size"],
            "sha256": zips[0]["digest"].removeprefix("sha256:"),
        },
    }


def shaders(repo, release):
    # Con el commit y no con el tag: un tag se puede mover y la suma dejaría de coincidir
    commit = api(f"repos/{repo}/commits/{release['tag_name']}")["sha"]
    tree = api(f"repos/{repo}/git/trees/{commit}?recursive=1")
    if tree["truncated"]:
        raise ValueError("el repo es demasiado grande")
    files = []
    for path in sorted(e["path"] for e in tree["tree"] if e["type"] == "blob"):
        if PACK.fullmatch(path):
            url = f"{RAW}/{repo}/{commit}/{path}"
            data = fetch(url)
            files.append({"path": path, "url": url, "size": len(data), "sha256": hashlib.sha256(data).hexdigest()})
    if not any(f["path"].endswith(".shader") for f in files):
        raise ValueError("no trae ningún .shader")
    return {"files": files}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--out", type=pathlib.Path, default=ROOT / "data/index.json")
    out = parser.parse_args().out
    items = json.loads((ROOT / "data/items.json").read_text("utf8"))["items"]
    old = json.loads(out.read_text("utf8")) if out.exists() else {"items": []}
    before = {i["id"]: i for i in old["items"]}
    catalog = json.loads(fetch(CATALOG))["plugins"]
    result = []
    for item in items:
        repo = item["repo"]
        try:
            release = api(f"repos/{repo}/releases/latest")
            item["version"] = release["tag_name"].removeprefix("v")
            item["date"] = release["published_at"][:10]
            item["page"] = release["html_url"]
            item |= plugin(repo, release, catalog) if item["kind"] == "plugin" else shaders(repo, release)
        except (ValueError, KeyError, OSError) as e:
            if item["id"] not in before:
                sys.exit(f"{repo}: {e}")
            print(f"::warning::{repo}: {e}; se queda la versión anterior")
            item = before[item["id"]]
        result.append(item)
        print(f"{item['id']:26}{item['version']}")
    index = {"schema": 1, "generated": "", "items": result}
    # El programa avisa si hay una versión nueva de sí mismo
    try:
        release = api(f"repos/{SELF}/releases/latest")
        index["installer"] = {"version": release["tag_name"].removeprefix("v"), "page": release["html_url"]}
    except ValueError as e:
        print(f"{SELF}: {e}")
        if "installer" in old:
            index["installer"] = old["installer"]
    if index == old | {"generated": ""}:
        print("Sin cambios")
        return
    index["generated"] = datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    text = json.dumps(index, ensure_ascii=False, indent=2) + "\n"
    out.write_text(text, "utf8", newline="\n")


main()
