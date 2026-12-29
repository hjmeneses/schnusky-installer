"""Arma data/index.json: data/items.json (a mano) + la última release de cada repo.

Uso: python tools/make-index.py      Necesita gh con sesión (o GH_TOKEN en una Action).
Si un repo falla o su release no trae el zip esperado, se detiene sin escribir nada.
"""

import datetime
import json
import pathlib
import subprocess
import sys
import urllib.request

ROOT = pathlib.Path(__file__).resolve().parent.parent
CATALOG = "https://raw.githubusercontent.com/hjmeneses/schnusky-plugin-catalog/data/v1/catalog.json"
MIN_OBS = "33.0.2"  # para los que el catálogo aún no conoce


def latest(repo):
    out = subprocess.run(["gh", "api", f"repos/{repo}/releases/latest"], capture_output=True, check=True)
    return json.loads(out.stdout.decode("utf8"))


def main():
    items = json.loads((ROOT / "data/items.json").read_text("utf8"))["items"]
    with urllib.request.urlopen(CATALOG, timeout=30) as r:
        catalog = json.load(r)["plugins"]
    for item in items:
        release = latest(item["repo"])
        zips = [a for a in release["assets"] if a["name"].endswith("-windows-x64.zip")]
        if len(zips) != 1 or not (zips[0].get("digest") or "").startswith("sha256:"):
            sys.exit(f"{item['repo']} {release['tag_name']}: falta el zip de Windows o su suma")
        item["version"] = release["tag_name"].removeprefix("v")
        item["date"] = release["published_at"][:10]
        item["page"] = release["html_url"]
        item["minObs"] = catalog.get(f"github:{item['repo']}", {}).get("minObs") or MIN_OBS
        item["zip"] = {
            "url": zips[0]["browser_download_url"],
            "size": zips[0]["size"],
            "sha256": zips[0]["digest"].removeprefix("sha256:"),
        }
        print(f"{item['id']:26}{item['version']}")
    now = datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    index = {"schema": 1, "generated": now, "items": items}
    text = json.dumps(index, ensure_ascii=False, indent=2) + "\n"
    (ROOT / "data/index.json").write_text(text, "utf8", newline="\n")


main()
