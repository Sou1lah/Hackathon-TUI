#!/usr/bin/env python3
"""Export every frame of the BitHack Certificates Figma file into assets/figma/.

Usage:  FIGMA_TOKEN=<personal access token> python3 figma-export.py [file_key]
Token:  Figma > Settings > Security > Personal access tokens (scope: file content read).
Output: assets/figma/<page>/<frame>.png (2x) and .pdf, one folder per page.
"""
import json, os, re, sys, urllib.request
from pathlib import Path

FILE_KEY = sys.argv[1] if len(sys.argv) > 1 else "JgmNzb83txpSJSuPWsFn6z"
TOKEN = os.environ.get("FIGMA_TOKEN") or sys.exit("Set FIGMA_TOKEN first.")
OUT = Path(__file__).resolve().parent / "assets" / "figma"


def api(path):
    req = urllib.request.Request(f"https://api.figma.com/v1/{path}", headers={"X-Figma-Token": TOKEN})
    with urllib.request.urlopen(req) as r:
        return json.load(r)


def slug(name):
    return re.sub(r"[^\w.-]+", "-", name, flags=re.UNICODE).strip("-") or "untitled"


def frames(page):
    # Sections are just canvas groupings: export what is inside them, not the section itself.
    for node in page.get("children", []):
        if node["type"] == "SECTION":
            yield from (n for n in node.get("children", []) if n.get("visible", True))
        elif node.get("visible", True):
            yield node


def main():
    doc = api(f"files/{FILE_KEY}?depth=3")["document"]
    for page in doc["children"]:
        nodes = {n["id"]: n["name"] for n in frames(page)}
        if not nodes:
            continue
        folder = OUT / slug(page["name"])
        folder.mkdir(parents=True, exist_ok=True)
        for fmt, extra in (("png", "&scale=2"), ("pdf", "")):
            ids = list(nodes)
            for i in range(0, len(ids), 50):
                chunk = ids[i:i + 50]
                urls = api(f"images/{FILE_KEY}?ids={','.join(chunk)}&format={fmt}{extra}")["images"]
                for node_id, url in urls.items():
                    if not url:
                        print(f"skip {nodes[node_id]} ({fmt}): nothing to render")
                        continue
                    dest = folder / f"{slug(nodes[node_id])}.{fmt}"
                    urllib.request.urlretrieve(url, dest)
                    print(dest.relative_to(OUT.parent.parent))


if __name__ == "__main__":
    main()
