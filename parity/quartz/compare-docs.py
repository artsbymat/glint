"""Compare two staged Quartz documentation builds. Run via compare-docs.sh."""
import json
import xml.etree.ElementTree as ET
from collections import Counter
from pathlib import Path

from bs4 import BeautifulSoup
from PIL import Image, ImageChops, ImageStat


def inventory(directory):
    return {p.relative_to(directory).as_posix(): p for p in Path(directory).rglob("*") if p.is_file()}


def read_index(files):
    return json.loads(files["static/contentIndex.json"].read_bytes())


def body(html):
    return html.select_one("[data-quartz-plugin$='-page'], main article")


def metrics(page):
    node = body(page)
    if node is None:
        raise ValueError(f"Missing page body: {page.title}")
    return {
        "structure": [(tag.name, len(tag.find_all(recursive=False)))
                      for tag in node.find_all(True)],
        "list_items": len(node.select(".section-li")),
        "title": page.title.get_text(),
        "footer": str(page.footer),
        "sidebar": [n.get("data-sidebar-mode") for n in page.select("aside.sidebar")],
        "text": " ".join(node.get_text().split()),
        "dom": str(node),
        "anchors": Counter(n["href"] for n in node.select("a[href]")),
        "broken": len(page.select(".is-broken")),
        "preview_locks": sum(len(n.select(".encrypted-page")) + int("encrypted-page" in n.get("class", []))
                             for n in page.select(".popover-hint")),
    }


def compare(a, b, left_label="quartz", right_label="rust"):
    only_left, only_right = f"only_{left_label}", f"only_{right_label}"
    common = sorted(a.keys() & b.keys())
    identical = [p for p in common if a[p].read_bytes() == b[p].read_bytes()]
    def counts(paths):
        return Counter(Path(p).suffix or "other" for p in paths)
    result = {
        "counts": {k: counts(v) for k, v in [
            (left_label, a), (right_label, b), ("shared", common), ("identical", identical)]},
        only_left: sorted(a.keys() - b.keys()),
        only_right: sorted(b.keys() - a.keys()),
    }
    pages = {}
    redirects = []
    visual = {}
    for p in common:
        if p.endswith(".html"):
            x, y = [BeautifulSoup(files[p].read_bytes().decode(), "html.parser") for files in (a,b)]
            if not x.body and not y.body and x.select_one('link[rel="canonical"]'):
                redirects.append(p)
                continue
            u, v = metrics(x), metrics(y)
            pages[p] = [k for k in u if u[k] != v[k]]
            if u["list_items"] != v["list_items"]:
                result.setdefault("listing_counts", {})[p] = [u["list_items"], v["list_items"]]
            if u["preview_locks"] or v["preview_locks"]:
                result.setdefault("preview_locks", {})[p] = [u["preview_locks"], v["preview_locks"]]
        if p.endswith("-og-image.webp"):
            x, y = [Image.open(files[p]).convert("RGB") for files in (a,b)]
            if x.size != y.size or x.size != (1200,630):
                raise ValueError(f"Unexpected OG dimensions on {p}")
            visual[p] = sum(ImageStat.Stat(ImageChops.difference(x,y)).mean) / (3*255)
    result["redirects"] = len(redirects)
    result["pages"] = len(pages)
    result["html_differences"] = {k: [p for p in pages if k in pages[p]]
                                  for k in sorted(set().union(*pages.values()))}
    if visual:
        outside = {fixture: distance for fixture, distance in visual.items() if distance >= .08}
        result["og"] = dict(n=len(visual), below=len(visual) - len(outside),
                            mean=sum(visual.values())/len(visual), maximum=max(visual.values()),
                            worst=max(visual, key=visual.get))
        if outside:
            result["og"]["outside"] = outside
    u,v = map(read_index,(a,b))
    result["index"] = {left_label: len(u), right_label: len(v), "unmatched": sorted(u.keys() ^ v.keys())}
    delta = {}
    for p in sorted(u.keys() & v.keys()):
        for key in sorted(u[p].keys() | v[p].keys()):
            if key not in u[p] or key not in v[p] or u[p][key]!=v[p][key]:
                delta.setdefault(key, []).append(p)
        if set(u[p].get("links", [])) != set(v[p].get("links", [])):
            delta.setdefault("link_set", []).append(p)
    result["index"]["different"] = delta
    result["index"]["identical_rows"] = sum(u[p] == v[p] for p in u.keys() & v.keys())
    result["encrypted_index"] = []
    for files in (a, b):
        enc = json.loads(files["static/encryptedContentIndex.json"].read_bytes())
        result["encrypted_index"].append([enc["version"], len(enc["entries"])])
    result["feature_counts"] = {}
    for feature, marker in [("plausible", b"plausible.io"), ("shortlink", b"short-permalink-label")]:
        result["feature_counts"][feature] = [sum(marker in f.read_bytes() for p, f in files.items() if p.endswith(".js")) for files in (a,b)]
    for filename, nodes in [("sitemap.xml",".//{*}loc"),("index.xml",".//item/link")]:
        left,right = [[n.text for n in ET.parse(files[filename]).findall(nodes)] for files in (a,b)]
        result[filename] = {
            left_label: len(left), right_label: len(right), "common": len(set(left) & set(right)),
            "same_order": left == right, only_left: sorted(set(left) - set(right)),
            only_right: sorted(set(right) - set(left)),
        }
    dates = [{n.findtext("{*}loc"): n.findtext("{*}lastmod")
              for n in ET.parse(files["sitemap.xml"]).getroot()} for files in (a,b)]
    result["sitemap.xml"]["same_dates"] = dates[0] == dates[1]
    if not pages or not visual or not u or not v:
        raise ValueError("Incomplete documentation builds")
    return result


if __name__ == "__main__":
    report = compare(inventory("js"), inventory("rs"))
    Path("comparison.json").write_text(json.dumps(report,indent=2)+"\n")
    for key,value in report.items():
        if key=="html_differences":
            value = {k: len(v) for k,v in value.items()}
        print(key,value)
