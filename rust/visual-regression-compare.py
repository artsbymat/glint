#!/usr/bin/env python3
"""Compare Stage 1 visual-regression captures for Quartz and quartz-rs.

Similarity = 1 - mean(abs(RGB_quartz - RGB_rust)) / 255, over a union canvas
padded with each side's page background when dimensions differ.
All artifacts stay in the git-ignored output directory.
"""

from __future__ import annotations

import argparse
import base64
import html
import json
import math
import os
import sys
from collections import Counter, defaultdict
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFont

TRACKED_TYPES = (
    "katex-display",
    "katex-inline",
    "shiki",
    "code-plain",
    "bases",
    "canvas",
)
CATEGORY_TYPES = {
    "katex": ("katex-display", "katex-inline"),
    "shiki": ("shiki",),
    "plain-code": ("code-plain",),
    "bases": ("bases",),
    "canvas": ("canvas",),
}
CATEGORY_LABELS = {
    "katex": "KaTeX (display + inline)",
    "shiki": "Shiki",
    "plain-code": "Kode biasa",
    "bases": "Bases",
    "canvas": "Canvas",
}
FEATURE_PAGES = (
    "features/latex.html",
    "features/syntax-highlighting.html",
    "features/bases.html",
    "features/canvas.html",
)
BLANK_CONTENT_RATIO = 0.002
DEFAULT_THRESHOLD = 0.99


def parse_args(argv):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--capture-dir",
        action="append",
        required=True,
        help="Directory containing capture.json, screenshots/ and repeat/ (repeatable)",
    )
    parser.add_argument("--out", required=True, help="Output directory for diffs, crops and reports")
    parser.add_argument("--threshold", type=float, default=DEFAULT_THRESHOLD)
    parser.add_argument("--top-pages", type=int, default=20)
    parser.add_argument("--top-components", type=int, default=25)
    return parser.parse_args(argv)


def pct(value):
    if value is None:
        return "-"
    return f"{value * 100:.4f}%"


def safe_name(text):
    return "".join(ch if ch.isalnum() or ch in "._-" else "_" for ch in text)


def page_stem(rel):
    return rel[:-5] if rel.endswith(".html") else rel


def relposix(path, root):
    return Path(os.path.relpath(path, root)).as_posix()


def load_rgb(path):
    with Image.open(path) as image:
        return np.asarray(image.convert("RGB"), dtype=np.uint8).copy()


def crop_region(arr, comp):
    h, w = arr.shape[:2]
    x0 = max(0, min(w, int(round(comp["x"]))))
    y0 = max(0, min(h, int(round(comp["y"]))))
    x1 = max(0, min(w, int(round(comp["x"] + comp["width"]))))
    y1 = max(0, min(h, int(round(comp["y"] + comp["height"]))))
    if x1 <= x0 or y1 <= y0:
        return None
    return arr[y0:y1, x0:x1]


def compare_arrays(a, b, bg_a, bg_b):
    """Return sim, mean_abs, padded_a, padded_b, amplified_diff_u8."""
    h = max(a.shape[0], b.shape[0])
    w = max(a.shape[1], b.shape[1])
    if a.shape[0] != h or a.shape[1] != w:
        aa = np.empty((h, w, 3), dtype=np.uint8)
        aa[:, :] = bg_a
        aa[: a.shape[0], : a.shape[1]] = a
    else:
        aa = a
    if b.shape[0] != h or b.shape[1] != w:
        bb = np.empty((h, w, 3), dtype=np.uint8)
        bb[:, :] = bg_b
        bb[: b.shape[0], : b.shape[1]] = b
    else:
        bb = b
    diff = np.abs(aa.astype(np.int16) - bb.astype(np.int16))
    mean_abs = float(diff.mean())
    similarity = 1.0 - mean_abs / 255.0
    vis = np.clip(diff.max(axis=2).astype(np.int16) * 8, 0, 255).astype(np.uint8)
    return similarity, mean_abs, aa, bb, vis


def diff_heatmap(vis):
    out = np.zeros((vis.shape[0], vis.shape[1], 3), dtype=np.uint8)
    out[:, :, 0] = vis
    out[:, :, 1] = (vis // 3).astype(np.uint8)
    return out


def content_ratio(arr, max_samples=20000):
    h, w = arr.shape[:2]
    n = h * w
    if n <= 0:
        return 0.0, [0, 0, 0]
    step = 1 if n <= max_samples else max(1, int(math.ceil(math.sqrt(n / max_samples))))
    sample = arr[::step, ::step].reshape(-1, 3)
    packed = (
        (sample[:, 0].astype(np.uint32) << 16)
        | (sample[:, 1].astype(np.uint32) << 8)
        | sample[:, 2].astype(np.uint32)
    )
    values, counts = np.unique(packed, return_counts=True)
    index = int(counts.argmax())
    dominant = int(values[index])
    background = [(dominant >> 16) & 255, (dominant >> 8) & 255, dominant & 255]
    return 1.0 - float(counts[index]) / float(len(sample)), background


def save_png(arr, path):
    path.parent.mkdir(parents=True, exist_ok=True)
    if arr.ndim == 2:
        Image.fromarray(arr, mode="L").save(path, compress_level=6)
    else:
        Image.fromarray(arr, mode="RGB").save(path, compress_level=6)


def save_diff(vis, path):
    if not np.any(vis):
        return False
    save_png(diff_heatmap(vis), path)
    return True


def font_for(size):
    try:
        return ImageFont.load_default(size=size)
    except TypeError:
        return ImageFont.load_default()


def resize_panel(image, max_w, max_h):
    if image.width <= max_w and image.height <= max_h:
        return image
    scale = min(max_w / image.width, max_h / image.height)
    new_w = max(1, int(round(image.width * scale)))
    new_h = max(1, int(round(image.height * scale)))
    return image.resize((new_w, new_h), Image.Resampling.LANCZOS)


def side_by_side(q_arr, r_arr, vis, out_path, max_w=620, max_h=1100):
    panels = [
        ("Quartz (asli)", Image.fromarray(q_arr, mode="RGB")),
        ("quartz-rs", Image.fromarray(r_arr, mode="RGB")),
        ("Diff x8", Image.fromarray(diff_heatmap(vis), mode="RGB")),
    ]
    panels = [(label, resize_panel(img, max_w, max_h)) for label, img in panels]
    gap = 8
    header = 24
    total_w = sum(img.width for _, img in panels) + gap * (len(panels) - 1)
    total_h = header + max(img.height for _, img in panels)
    canvas = Image.new("RGB", (total_w, total_h), (245, 245, 245))
    draw = ImageDraw.Draw(canvas)
    font = font_for(14)
    x = 0
    for label, img in panels:
        draw.text((x + 4, 5), label, fill=(20, 20, 20), font=font)
        canvas.paste(img, (x, header))
        x += img.width + gap
    out_path.parent.mkdir(parents=True, exist_ok=True)
    canvas.save(out_path, compress_level=6)
    return out_path


def load_index(capture_dir):
    data = json.loads((capture_dir / "capture.json").read_text())
    index = {}
    for rec in data["records"]:
        key = (rec["run"], rec["side"], rec["viewport"], rec["theme"], rec["page"])
        index[key] = rec
    return data["meta"], index


def summarize_values(values):
    if not values:
        return {}
    arr = np.asarray(values, dtype=np.float64)
    return {
        "count": int(len(arr)),
        "min": float(arr.min()),
        "p10": float(np.percentile(arr, 10)),
        "median": float(np.median(arr)),
        "mean": float(arr.mean()),
        "max": float(arr.max()),
    }


def record_path(capture_dir, rec):
    return capture_dir / rec["screenshot"]


def box_of(comp):
    return {
        "x": comp["x"],
        "y": comp["y"],
        "width": comp["width"],
        "height": comp["height"],
    }


def compare_components(qrec, rrec, qarr, rarr, out_root, profile, save_crops, threshold):
    """Compare all recorded components for one primary scenario pair."""
    rows = []
    qmap = {comp["key"]: comp for comp in qrec.get("components", [])}
    rmap = {comp["key"]: comp for comp in rrec.get("components", [])}
    keys = sorted(set(qmap) | set(rmap))
    viewport, theme, page = qrec["viewport"], qrec["theme"], qrec["page"]
    for key in keys:
        qcomp = qmap.get(key)
        rcomp = rmap.get(key)
        ctype = (qcomp or rcomp)["type"]
        row = {
            "profile": profile,
            "page": page,
            "viewport": viewport,
            "theme": theme,
            "key": key,
            "type": ctype,
            "qPresent": qcomp is not None,
            "rPresent": rcomp is not None,
            "qBox": box_of(qcomp) if qcomp else None,
            "rBox": box_of(rcomp) if rcomp else None,
            "qCrop": None,
            "rCrop": None,
        }
        if qcomp is None or rcomp is None:
            row.update(
                {
                    "similarity": 0.0,
                    "similarityPct": 0.0,
                    "meanAbsRgb": None,
                    "status": "missing-quartz" if qcomp is None else "missing-rust",
                    "pass": False,
                    "blankQ": None,
                    "blankR": None,
                    "contentRatioQ": None,
                    "contentRatioR": None,
                    "boxDelta": None,
                }
            )
            if save_crops and ctype in TRACKED_TYPES:
                side = "quartz" if qcomp is not None else "rust"
                comp = qcomp or rcomp
                arr = qarr if side == "quartz" else rarr
                crop = crop_region(arr, comp)
                if crop is not None:
                    base = out_root / profile / "crops" / viewport / theme / page_stem(page) / safe_name(key)
                    path = base / f"{side}.png"
                    save_png(crop, path)
                    row[f"{side[0]}Crop"] = relposix(path, out_root)
            rows.append(row)
            continue

        qcrop = crop_region(qarr, qcomp)
        rcrop = crop_region(rarr, rcomp)
        box_delta = {
            "dx": round(rcomp["x"] - qcomp["x"], 2),
            "dy": round(rcomp["y"] - qcomp["y"], 2),
            "dw": round(rcomp["width"] - qcomp["width"], 2),
            "dh": round(rcomp["height"] - qcomp["height"], 2),
        }
        if qcrop is None and rcrop is None:
            # Both sides position the component entirely outside the screenshot
            # (e.g. hidden sidebars on the canvas layout); no visible difference.
            row.update(
                {
                    "similarity": 1.0,
                    "similarityPct": 100.0,
                    "meanAbsRgb": 0.0,
                    "status": "offscreen",
                    "pass": True,
                    "blankQ": None,
                    "blankR": None,
                    "contentRatioQ": None,
                    "contentRatioR": None,
                    "boxDelta": box_delta,
                }
            )
            rows.append(row)
            continue
        if qcrop is None or rcrop is None:
            row.update(
                {
                    "similarity": 0.0,
                    "similarityPct": 0.0,
                    "meanAbsRgb": None,
                    "status": "offscreen-mismatch",
                    "pass": False,
                    "blankQ": None,
                    "blankR": None,
                    "contentRatioQ": None,
                    "contentRatioR": None,
                    "boxDelta": box_delta,
                }
            )
            rows.append(row)
            continue

        sim, mean_abs, _, _, _ = compare_arrays(qcrop, rcrop, qrec["bodyBg"], rrec["bodyBg"])
        crq, _ = content_ratio(qcrop)
        crr, _ = content_ratio(rcrop)
        blank_q = crq < BLANK_CONTENT_RATIO
        blank_r = crr < BLANK_CONTENT_RATIO
        blank_mismatch = blank_q != blank_r
        blank_both = blank_q and blank_r
        blank_relevant = ctype in TRACKED_TYPES
        blank_fail = blank_mismatch or (blank_both and blank_relevant)
        ok = sim >= threshold and not blank_fail
        if blank_mismatch:
            status = "blank-mismatch"
        elif blank_both and blank_relevant:
            status = "blank-both"
        elif sim >= threshold:
            status = "pass"
        else:
            status = "diff"
        row.update(
            {
                "similarity": sim,
                "similarityPct": sim * 100.0,
                "meanAbsRgb": mean_abs,
                "status": status,
                "pass": ok,
                "blankQ": bool(blank_q),
                "blankR": bool(blank_r),
                "contentRatioQ": crq,
                "contentRatioR": crr,
                "blankRelevant": bool(blank_relevant),
                "boxDelta": box_delta,
            }
        )
        if save_crops and ctype in TRACKED_TYPES:
            base = out_root / profile / "crops" / viewport / theme / page_stem(page) / safe_name(key)
            qpath = base / "quartz.png"
            rpath = base / "rust.png"
            save_png(qcrop, qpath)
            save_png(rcrop, rpath)
            row["qCrop"] = relposix(qpath, out_root)
            row["rCrop"] = relposix(rpath, out_root)
        rows.append(row)
    return rows


def load_component_crops_for_row(row, index, capture_dir, out_root):
    qrec = index.get(("primary", "quartz", row["viewport"], row["theme"], row["page"]))
    rrec = index.get(("primary", "rust", row["viewport"], row["theme"], row["page"]))
    if not qrec or not rrec or not row.get("qPresent") or not row.get("rPresent"):
        return None
    if row.get("qCrop") and (out_root / row["qCrop"]).exists():
        qcrop = load_rgb(out_root / row["qCrop"])
    else:
        qarr = load_rgb(record_path(capture_dir, qrec))
        qcrop = crop_region(qarr, row["qBox"])
    if row.get("rCrop") and (out_root / row["rCrop"]).exists():
        rcrop = load_rgb(out_root / row["rCrop"])
    else:
        rarr = load_rgb(record_path(capture_dir, rrec))
        rcrop = crop_region(rarr, row["rBox"])
    if qcrop is None or rcrop is None:
        return None
    return qcrop, rcrop, qrec["bodyBg"], rrec["bodyBg"]


def render_component_comparison(row, index, capture_dir, out_root, pdir):
    loaded = load_component_crops_for_row(row, index, capture_dir, out_root)
    if loaded is None:
        return None
    qcrop, rcrop, qbg, rbg = loaded
    _, _, qpad, rpad, vis = compare_arrays(qcrop, rcrop, qbg, rbg)
    path = (
        pdir
        / "comparisons"
        / "components"
        / row["viewport"]
        / row["theme"]
        / page_stem(row["page"])
        / f"{safe_name(row['key'])}.png"
    )
    side_by_side(qpad, rpad, vis, path, max_w=520, max_h=950)
    return relposix(path, out_root)


def process_profile(capture_dir, out_root, threshold, top_pages, top_components):
    capture_dir = Path(capture_dir).resolve()
    out_root = Path(out_root).resolve()
    meta, index = load_index(capture_dir)
    profile = meta["profile"]
    pdir = out_root / profile
    for sub in ("diffs", "diffs-variation", "crops", "comparisons/pages", "comparisons/components"):
        (pdir / sub).mkdir(parents=True, exist_ok=True)

    pages = meta.get("pages", [])
    viewports = meta.get("viewports", ["desktop", "mobile"])
    themes = meta.get("themes", ["light", "dark"])
    page_rows = []
    component_rows = []
    capture_errors = []
    size_errors = []

    for page in pages:
        for viewport in viewports:
            for theme in themes:
                qrec = index.get(("primary", "quartz", viewport, theme, page))
                rrec = index.get(("primary", "rust", viewport, theme, page))
                if not qrec or not rrec:
                    capture_errors.append(
                        {"page": page, "viewport": viewport, "theme": theme, "error": "missing primary record"}
                    )
                    continue
                try:
                    qarr = load_rgb(record_path(capture_dir, qrec))
                    rarr = load_rgb(record_path(capture_dir, rrec))
                except Exception as exc:  # noqa: BLE001
                    capture_errors.append(
                        {
                            "page": page,
                            "viewport": viewport,
                            "theme": theme,
                            "error": f"screenshot load failed: {exc}",
                        }
                    )
                    continue
                if [qarr.shape[1], qarr.shape[0]] != [qrec["width"], qrec["height"]]:
                    size_errors.append(
                        {
                            "side": "quartz",
                            "page": page,
                            "viewport": viewport,
                            "theme": theme,
                            "record": [qrec["width"], qrec["height"]],
                            "actual": [int(qarr.shape[1]), int(qarr.shape[0])],
                        }
                    )
                if [rarr.shape[1], rarr.shape[0]] != [rrec["width"], rrec["height"]]:
                    size_errors.append(
                        {
                            "side": "rust",
                            "page": page,
                            "viewport": viewport,
                            "theme": theme,
                            "record": [rrec["width"], rrec["height"]],
                            "actual": [int(rarr.shape[1]), int(rarr.shape[0])],
                        }
                    )
                sim, mean_abs, qpad, rpad, vis = compare_arrays(
                    qarr, rarr, qrec["bodyBg"], rrec["bodyBg"]
                )
                diff_rel = None
                if np.any(vis):
                    diff_path = pdir / "diffs" / viewport / theme / f"{page_stem(page)}.png"
                    save_diff(vis, diff_path)
                    diff_rel = relposix(diff_path, out_root)
                page_row = {
                    "profile": profile,
                    "page": page,
                    "viewport": viewport,
                    "theme": theme,
                    "similarity": sim,
                    "similarityPct": sim * 100.0,
                    "meanAbsRgb": mean_abs,
                    "pass": sim >= threshold,
                    "qSize": [int(qarr.shape[1]), int(qarr.shape[0])],
                    "rSize": [int(rarr.shape[1]), int(rarr.shape[0])],
                    "sizeDelta": {
                        "dw": int(rarr.shape[1] - qarr.shape[1]),
                        "dh": int(rarr.shape[0] - qarr.shape[0]),
                    },
                    "qScrollSize": [qrec.get("scrollWidth"), qrec.get("scrollHeight")],
                    "rScrollSize": [rrec.get("scrollWidth"), rrec.get("scrollHeight")],
                    "qBg": qrec.get("bodyBg"),
                    "rBg": rrec.get("bodyBg"),
                    "bgMatch": qrec.get("bodyBg") == rrec.get("bodyBg"),
                    "savedThemeQ": qrec.get("savedTheme"),
                    "savedThemeR": rrec.get("savedTheme"),
                    "bodyClassQ": qrec.get("bodyClass"),
                    "bodyClassR": rrec.get("bodyClass"),
                    "diff": diff_rel,
                    "qScreenshot": relposix(record_path(capture_dir, qrec), out_root),
                    "rScreenshot": relposix(record_path(capture_dir, rrec), out_root),
                    "comparison": None,
                }
                page_rows.append(page_row)
                comps = compare_components(qrec, rrec, qarr, rarr, out_root, profile, True, threshold)
                component_rows.extend(comps)

    # Run-to-run variation: primary vs repeat for the same side/page/scenario.
    variation_rows = []
    component_variation_rows = []
    repeat_pages = [p for p in meta.get("repeatPages", []) if p in pages]
    for side in ("quartz", "rust"):
        for page in repeat_pages:
            for viewport in viewports:
                for theme in themes:
                    prim = index.get(("primary", side, viewport, theme, page))
                    rep = index.get(("repeat", side, viewport, theme, page))
                    if not prim or not rep:
                        continue
                    try:
                        parr = load_rgb(record_path(capture_dir, prim))
                        rarr = load_rgb(record_path(capture_dir, rep))
                    except Exception:  # noqa: BLE001
                        continue
                    sim, mean_abs, par, rr, vis = compare_arrays(
                        parr, rarr, prim["bodyBg"], rep["bodyBg"]
                    )
                    diff_rel = None
                    if np.any(vis):
                        diff_path = (
                            pdir
                            / "diffs-variation"
                            / side
                            / viewport
                            / theme
                            / f"{page_stem(page)}.png"
                        )
                        save_diff(vis, diff_path)
                        diff_rel = relposix(diff_path, out_root)
                    variation_rows.append(
                        {
                            "profile": profile,
                            "side": side,
                            "page": page,
                            "viewport": viewport,
                            "theme": theme,
                            "similarity": sim,
                            "similarityPct": sim * 100.0,
                            "meanAbsRgb": mean_abs,
                            "diff": diff_rel,
                            "qScreenshot": relposix(record_path(capture_dir, prim), out_root),
                            "qRepeatScreenshot": relposix(record_path(capture_dir, rep), out_root),
                        }
                    )
                    pmap = {c["key"]: c for c in prim.get("components", [])}
                    rmap = {c["key"]: c for c in rep.get("components", [])}
                    for key in sorted(set(pmap) & set(rmap)):
                        pc = crop_region(parr, pmap[key])
                        rc = crop_region(rarr, rmap[key])
                        if pc is None or rc is None:
                            continue
                        csim, cmean, _, _, _ = compare_arrays(pc, rc, prim["bodyBg"], rep["bodyBg"])
                        component_variation_rows.append(
                            {
                                "type": pmap[key]["type"],
                                "page": page,
                                "viewport": viewport,
                                "theme": theme,
                                "side": side,
                                "key": key,
                                "similarity": csim,
                                "meanAbsRgb": cmean,
                            }
                        )

    # Comparison previews for worst pages and tracked/required component categories.
    page_row_map = {(r["page"], r["viewport"], r["theme"]): r for r in page_rows}
    sorted_pages = sorted(page_rows, key=lambda r: (r["similarity"], r["page"], r["viewport"], r["theme"]))
    selected_pages = []
    seen_page_keys = set()
    for row in sorted_pages[:8]:
        k = (row["page"], row["viewport"], row["theme"])
        if k not in seen_page_keys:
            selected_pages.append(row)
            seen_page_keys.add(k)
    for feature_page in FEATURE_PAGES:
        candidates = [r for r in page_rows if r["page"] == feature_page]
        if candidates:
            worst = min(candidates, key=lambda r: r["similarity"])
            k = (worst["page"], worst["viewport"], worst["theme"])
            if k not in seen_page_keys:
                selected_pages.append(worst)
                seen_page_keys.add(k)
    for row in selected_pages:
        qrec = index.get(("primary", "quartz", row["viewport"], row["theme"], row["page"]))
        rrec = index.get(("primary", "rust", row["viewport"], row["theme"], row["page"]))
        if not qrec or not rrec:
            continue
        qarr = load_rgb(record_path(capture_dir, qrec))
        rarr = load_rgb(record_path(capture_dir, rrec))
        _, _, qpad, rpad, vis = compare_arrays(qarr, rarr, qrec["bodyBg"], rrec["bodyBg"])
        out_path = (
            pdir
            / "comparisons"
            / "pages"
            / row["viewport"]
            / row["theme"]
            / f"{page_stem(row['page'])}.png"
        )
        side_by_side(qpad, rpad, vis, out_path, max_w=460, max_h=900)
        row["comparison"] = relposix(out_path, out_root)

    selected_components = []
    seen_comp_keys = set()

    def add_comp_candidates(rows, limit):
        matched = [r for r in rows if r.get("qPresent") and r.get("rPresent")]
        for row in sorted(matched, key=lambda r: (r["similarity"], r["page"], r["key"]))[:limit]:
            k = (row["page"], row["viewport"], row["theme"], row["key"])
            if k not in seen_comp_keys:
                selected_components.append(row)
                seen_comp_keys.add(k)

    for cat, types in CATEGORY_TYPES.items():
        add_comp_candidates([r for r in component_rows if r["type"] in types], 6)
    add_comp_candidates(component_rows, 5)
    for row in selected_components:
        comparison = render_component_comparison(row, index, capture_dir, out_root, pdir)
        if comparison:
            row["comparison"] = comparison
    for row in component_rows:
        row.setdefault("comparison", None)

    # Summaries and report data (continued in build_profile_report).
    return build_profile_report(
        profile,
        meta,
        index,
        capture_dir,
        out_root,
        pdir,
        threshold,
        top_pages,
        top_components,
        page_rows,
        component_rows,
        variation_rows,
        component_variation_rows,
        capture_errors,
        size_errors,
    )


def brief_page(row):
    keys = (
        "page", "viewport", "theme", "similarity", "similarityPct", "meanAbsRgb",
        "pass", "qSize", "rSize", "sizeDelta", "diff", "comparison",
    )
    return {k: row.get(k) for k in keys}


def brief_comp(row):
    keys = (
        "page", "viewport", "theme", "key", "type", "similarity", "similarityPct",
        "meanAbsRgb", "status", "pass", "blankQ", "blankR", "contentRatioQ",
        "contentRatioR", "boxDelta", "qCrop", "rCrop", "comparison",
    )
    return {k: row.get(k) for k in keys}


def build_diagnostics(meta):
    qdir = Path(meta.get("quartzDir", ""))
    rdir = Path(meta.get("rustDir", ""))
    result = {"available": bool(qdir.is_dir() and rdir.is_dir())}
    if not result["available"]:
        return result
    def inventory(directory):
        return {
            p.relative_to(directory).as_posix(): p
            for p in directory.rglob("*")
            if p.is_file()
        }
    qfiles, rfiles = inventory(qdir), inventory(rdir)
    common = sorted(qfiles.keys() & rfiles.keys())
    identical = [p for p in common if qfiles[p].read_bytes() == rfiles[p].read_bytes()]
    html_common = [p for p in common if p.endswith(".html")]
    html_identical = [p for p in html_common if qfiles[p].read_bytes() == rfiles[p].read_bytes()]
    result.update(
        {
            "filesCommon": len(common),
            "filesIdenticalBytes": len(identical),
            "onlyQuartz": len(qfiles.keys() - rfiles.keys()),
            "onlyRust": len(rfiles.keys() - qfiles.keys()),
            "htmlCommon": len(html_common),
            "htmlIdenticalBytes": len(html_identical),
            "realPages": len(meta.get("pages", [])),
        }
    )
    try:
        from bs4 import BeautifulSoup
    except Exception as exc:  # noqa: BLE001
        result["domNote"] = f"BeautifulSoup unavailable: {exc}"
        return result
    counts = Counter()
    totals = 0
    for rel in meta.get("pages", []):
        qp, rp = qdir / rel, rdir / rel
        if not qp.exists() or not rp.exists():
            continue
        totals += 1
        try:
            x = BeautifulSoup(qp.read_bytes().decode("utf-8", "replace"), "html.parser")
            y = BeautifulSoup(rp.read_bytes().decode("utf-8", "replace"), "html.parser")
        except Exception:  # noqa: BLE001
            continue
        nx = x.select_one("[data-quartz-plugin$='-page'], main article")
        ny = y.select_one("[data-quartz-plugin$='-page'], main article")
        if nx is None or ny is None:
            continue
        counts["domSerializedEqual"] += int(str(nx) == str(ny))
        counts["textEqual"] += int(" ".join(nx.get_text().split()) == " ".join(ny.get_text().split()))
        sx = [(tag.name, len(tag.find_all(recursive=False))) for tag in nx.find_all(True)]
        sy = [(tag.name, len(tag.find_all(recursive=False))) for tag in ny.find_all(True)]
        counts["structureEqual"] += int(sx == sy)
        ax = Counter(n["href"] for n in nx.select("a[href]"))
        ay = Counter(n["href"] for n in ny.select("a[href]"))
        counts["anchorsEqual"] += int(ax == ay)
        tx = (x.title.get_text() if x.title else "", str(x.footer))
        ty = (y.title.get_text() if y.title else "", str(y.footer))
        counts["titleFooterEqual"] += int(tx == ty)
    result["domPagesCompared"] = totals
    result["dom"] = {k: int(v) for k, v in counts.items()}
    return result


def build_profile_report(
    profile,
    meta,
    index,
    capture_dir,
    out_root,
    pdir,
    threshold,
    top_pages,
    top_components,
    page_rows,
    component_rows,
    variation_rows,
    component_variation_rows,
    capture_errors,
    size_errors,
):
    page_rows_sorted = sorted(
        page_rows, key=lambda r: (r["similarity"], r["page"], r["viewport"], r["theme"])
    )
    page_map = {(r["page"], r["viewport"], r["theme"]): r for r in page_rows}
    page_sims = [r["similarity"] for r in page_rows]
    page_stats = summarize_values(page_sims)
    page_summary = {
        "pages": len({r["page"] for r in page_rows}),
        "scenarios": len(page_rows),
        "passThreshold": sum(r["similarity"] >= threshold for r in page_rows),
        "failThreshold": sum(r["similarity"] < threshold for r in page_rows),
        "stats": page_stats,
    }
    page_aggregates = []
    for page in sorted({r["page"] for r in page_rows}):
        rows = [r for r in page_rows if r["page"] == page]
        worst = min(rows, key=lambda r: r["similarity"])
        page_aggregates.append(
            {
                "page": page,
                "scenarios": len(rows),
                "minSimilarity": min(r["similarity"] for r in rows),
                "meanSimilarity": sum(r["similarity"] for r in rows) / len(rows),
                "maxSimilarity": max(r["similarity"] for r in rows),
                "failScenarios": sum(r["similarity"] < threshold for r in rows),
                "worst": brief_page(worst),
            }
        )
    page_aggregates.sort(key=lambda r: (r["minSimilarity"], r["meanSimilarity"], r["page"]))

    # Component type statistics.
    type_summary = []
    for ctype in sorted({r["type"] for r in component_rows}):
        rows = [r for r in component_rows if r["type"] == ctype]
        matched = [r for r in rows if r.get("qPresent") and r.get("rPresent")]
        worst = min(rows, key=lambda r: (r["similarity"], r["page"]))
        entry = {
            "type": ctype,
            "count": len(rows),
            "matched": len(matched),
            "missing": sum(not r["pass"] and r["status"].startswith("missing") for r in rows),
            "pass": sum(bool(r["pass"]) for r in rows),
            "fail": sum(not r["pass"] for r in rows),
            "blankMismatch": sum(r["status"] == "blank-mismatch" for r in rows),
            "blankBoth": sum(r["status"] == "blank-both" for r in rows),
            "allStats": summarize_values([r["similarity"] for r in rows]),
            "matchedStats": summarize_values([r["similarity"] for r in matched]),
            "worst": brief_comp(worst),
        }
        type_summary.append(entry)
    type_summary.sort(key=lambda e: (e["allStats"]["mean"], e["type"]))

    # Required categories: KaTeX, Shiki, plain code, Bases, Canvas.
    cat_summary = {}
    for cat, types in CATEGORY_TYPES.items():
        rows = [r for r in component_rows if r["type"] in types]
        matched = [r for r in rows if r.get("qPresent") and r.get("rPresent")]
        cpage_keys = sorted({(r["page"], r["viewport"], r["theme"]) for r in rows})
        cpages = [page_map[k] for k in cpage_keys if k in page_map]
        worst_comp = min(rows, key=lambda r: (r["similarity"], r["page"])) if rows else None
        worst_page = min(cpages, key=lambda r: r["similarity"]) if cpages else None
        comparisons = sorted(
            {r["comparison"] for r in rows if r.get("comparison")}
        )
        cat_summary[cat] = {
            "types": list(types),
            "instances": len(rows),
            "matched": len(matched),
            "missing": sum(r["status"].startswith("missing") for r in rows),
            "pass": sum(bool(r["pass"]) for r in rows),
            "fail": sum(not r["pass"] for r in rows),
            "blankMismatch": sum(r["status"] == "blank-mismatch" for r in rows),
            "blankBoth": sum(r["status"] == "blank-both" for r in rows),
            "stats": summarize_values([r["similarity"] for r in rows]),
            "pageScenarios": len(cpages),
            "pageFailScenarios": sum(r["similarity"] < threshold for r in cpages),
            "pageStats": summarize_values([r["similarity"] for r in cpages]),
            "worstComponent": brief_comp(worst_comp) if worst_comp else None,
            "worstPage": brief_page(worst_page) if worst_page else None,
            "comparisons": comparisons[:8],
            "cropDirs": sorted(
                {str(Path(r["qCrop"]).parent.as_posix()) for r in rows if r.get("qCrop")}
            )[:8],
        }

    worst_components = [brief_comp(r) for r in sorted(
        component_rows, key=lambda r: (r["similarity"], r["type"], r["page"], r["key"])
    )[:top_components]]

    # Run-to-run variation.
    var_sims = [r["similarity"] for r in variation_rows]
    if variation_rows:
        worst_var = min(variation_rows, key=lambda r: r["similarity"])
        var_summary = {
            "rows": len(variation_rows),
            "pages": len({r["page"] for r in variation_rows}),
            "stats": summarize_values(var_sims),
            "maxLoss": 1.0 - min(var_sims),
            "worst": worst_var,
            "bySide": {
                side: summarize_values([r["similarity"] for r in variation_rows if r["side"] == side])
                for side in ("quartz", "rust")
            },
        }
    else:
        var_summary = {
            "rows": 0, "pages": 0, "stats": {}, "maxLoss": None, "worst": None, "bySide": {}
        }
    comp_var_groups = defaultdict(list)
    for row in component_variation_rows:
        comp_var_groups[row["type"]].append(row)
    comp_var_summary = []
    for ctype, rows in comp_var_groups.items():
        worst = min(rows, key=lambda r: r["similarity"])
        comp_var_summary.append(
            {
                "type": ctype,
                "count": len(rows),
                "stats": summarize_values([r["similarity"] for r in rows]),
                "worst": worst,
            }
        )
    comp_var_summary.sort(key=lambda e: (e["stats"]["mean"], e["type"]))
    if variation_rows:
        var_summary["components"] = {
            "rows": len(component_variation_rows),
            "stats": summarize_values([r["similarity"] for r in component_variation_rows]),
            "types": comp_var_summary,
        }

    # Capture integrity.
    all_records = list(index.values())
    blocked_hosts = Counter()
    blocked_examples = []
    blocked_documents = Counter()
    for rec in all_records:
        for failure in rec.get("externalFailures", []) or []:
            blocked_hosts[failure["host"]] += 1
            if len(blocked_examples) < 20:
                blocked_examples.append(
                    {
                        "host": failure["host"],
                        "path": failure["path"],
                        "resourceType": failure.get("resourceType"),
                        "page": rec["page"],
                        "side": rec["side"],
                    }
                )
        for host in rec.get("blockedExternalDocuments", []) or []:
            blocked_documents[host] += 1
    bg_by_theme = defaultdict(Counter)
    failed_local_errors = Counter()
    for rec in all_records:
        bg_by_theme[(rec["side"], rec["theme"])][json.dumps(rec.get("bodyBg"))] += 1
        for failure in rec.get("failedLocalRequests", []) or []:
            failed_local_errors[failure.get("error", "unknown")] += 1
    integrity = {
        "captures": len(all_records),
        "layoutRetries": sum(int(r.get("layoutRetries", 0) or 0) for r in all_records),
        "navigationErrors": [
            {
                "side": r["side"], "run": r["run"], "page": r["page"],
                "viewport": r["viewport"], "theme": r["theme"], "error": r["navigationError"],
            }
            for r in all_records if r.get("navigationError")
        ],
        "screenshotErrors": [
            {
                "side": r["side"], "run": r["run"], "page": r["page"],
                "viewport": r["viewport"], "theme": r["theme"], "error": r["screenshotError"],
            }
            for r in all_records if r.get("screenshotError")
        ],
        "captureErrors": capture_errors,
        "screenshotSizeErrors": size_errors,
        "failedLocalRequests": sum(len(r.get("failedLocalRequests", []) or []) for r in all_records),
        "failedLocalErrors": dict(failed_local_errors),
        "badLocalRequests": sum(len(r.get("badLocalRequests", []) or []) for r in all_records),
        "pageErrorCount": sum(len(r.get("pageErrors", []) or []) for r in all_records),
        "consoleErrorCount": sum(len(r.get("consoleErrors", []) or []) for r in all_records),
        "blockedExternalHosts": dict(blocked_hosts),
        "blockedExternalExamples": blocked_examples,
        "blockedExternalDocuments": dict(blocked_documents),
        "bodyBackgroundBySideTheme": {
            f"{side}/{theme}": dict(counter)
            for (side, theme), counter in sorted(bg_by_theme.items())
        },
        "backgroundMismatches": [
            brief_page(r) for r in page_rows if not r.get("bgMatch")
        ],
        "savedThemeMismatches": [
            {
                "side": r["side"], "page": r["page"], "viewport": r["viewport"],
                "theme": r["theme"], "run": r["run"], "savedTheme": r.get("savedTheme"),
            }
            for r in all_records if r.get("savedTheme") != r.get("theme")
        ],
        "onlyQuartz": meta.get("onlyQuartz", []),
        "onlyRust": meta.get("onlyRust", []),
        "externalRouting": meta.get("externalRouting"),
    }
    diagnostics = build_diagnostics(meta)
    return {
        "profile": profile,
        "threshold": threshold,
        "meta": meta,
        "pageSummary": page_summary,
        "pageStats": page_stats,
        "pageRows": page_rows_sorted,
        "pageRowsByPage": page_aggregates,
        "componentTypes": type_summary,
        "categories": cat_summary,
        "componentRows": component_rows,
        "worstComponents": worst_components,
        "variation": var_summary,
        "variationRows": variation_rows,
        "integrity": integrity,
        "diagnostics": diagnostics,
    }


def render_markdown(profiles, threshold):
    lines = [
        "# Visual parity", "",
        f"Similarity threshold: {threshold:.2%}.", "",
        "| Profile | Scenarios | Passed | Minimum | Median |",
        "| --- | ---: | ---: | ---: | ---: |",
    ]
    for data in profiles:
        summary = data["pageSummary"]
        stats = summary["stats"]
        lines.append(
            f"| {data['profile']} | {summary['scenarios']} | {summary['passThreshold']} "
            f"| {pct(stats.get('min'))} | {pct(stats.get('median'))} |"
        )
    lines.extend(["", "See report.json for page, component, and repeat-capture results.", ""])
    return "\n".join(lines)


def main(argv=None):
    args = parse_args(argv if argv is not None else sys.argv[1:])
    out_root = Path(args.out).resolve()
    out_root.mkdir(parents=True, exist_ok=True)
    profiles = []
    seen = set()
    for cap in args.capture_dir:
        capture_dir = Path(cap).resolve()
        meta, _ = load_index(capture_dir)
        name = meta["profile"]
        if name in seen:
            raise SystemExit(f"Duplicate profile capture: {name}")
        seen.add(name)
        data = process_profile(
            capture_dir, out_root, args.threshold, args.top_pages, args.top_components
        )
        profiles.append(data)
        ps = data["pageSummary"]
        print(
            f"[compare] {name}: {ps['scenarios']} scenarios, passed {ps['passThreshold']}, "
            f"min {pct(ps['stats'].get('min'))}, median {pct(ps['stats'].get('median'))}"
        )
    import datetime
    payload = {
        "generatedAt": datetime.datetime.now(datetime.timezone.utc).isoformat(),
        "threshold": args.threshold,
        "similarityFormula": "1 - mean(abs(RGB_quartz - RGB_rust)) / 255",
        "blankContentRatio": BLANK_CONTENT_RATIO,
        "profiles": {data["profile"]: data for data in profiles},
    }
    (out_root / "report.json").write_text(json.dumps(payload, indent=2) + "\n")
    summary = render_markdown(profiles, args.threshold)
    (out_root / "report.md").write_text(summary)
    (out_root / "report.html").write_text(
        '<!doctype html><html lang="en"><meta charset="utf-8">'
        f"<title>Visual parity</title><pre>{html.escape(summary)}</pre></html>"
    )
    print(f"[compare] wrote {out_root / 'report.json'}, report.md, report.html")
    return 0


if __name__ == "__main__":
    sys.exit(main())
