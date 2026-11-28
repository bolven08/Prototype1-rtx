"""Read v29 CPU vertex snapshots; does not edit game/capture files.

Usage: python analyze-particle-input.py CAPTURE_DIR > report.json
Indexed ranges can contain vertices not referenced by that draw's indices.
Colors here are shader INPUT, not final shader output or Remix opacity.
"""
import collections
import json
import math
from pathlib import Path
import re
import struct
import sys


def fields(line):
    return dict(re.findall(r"(\w+)=([^\s]+)", line))


def analyze(directory):
    directory = Path(directory)
    text = (directory / "draws.txt").read_text(errors="replace")
    result = []
    for block in re.split(r"(?m)^(?=DRAW )", text):
        if not block.startswith("DRAW "):
            continue
        draw = fields(block.splitlines()[0])
        found = re.search(r"(?m)^ PARTICLE_INPUT (.*)$", block)
        if not found:
            continue
        probe = fields(found[1])
        item = {k: draw[k] for k in ("frame", "ps", "vs")}
        item.update(probe)
        result.append(item)
        if probe.get("status") != "saved":
            continue
        name = probe.get("file", "")
        if not re.fullmatch(r"particle_\d+\.vb", name):
            raise ValueError(f"Unexpected snapshot filename: {name!r}")
        data = (directory / name).read_bytes()
        if len(data) != int(probe["bytes"]):
            raise ValueError(f"Truncated snapshot: {name}")
        geometry = re.search(r"(?m)^ GEOMETRY(?:_UP)? (.*)$", block)
        stride = int(fields(geometry[1])["stride"]) if geometry else 0
        if not stride or len(data) % stride:
            item["decode_error"] = "missing stride or partial vertex"
            continue
        item["vertices_in_range"] = len(data) // stride
        for decl in re.findall(r"(?m)^ DECL (.*)$", block):
            d = {k: int(v) for k, v in fields(decl).items()}
            if d["stream"] != 0:
                continue
            start, kind = d["offset"], d["type"]
            if d["usage"] == 10 and d["index"] == 0 and kind in (4, 8) and start + 4 <= stride:
                rgba = []
                for at in range(start, len(data), stride):
                    if kind == 4:  # D3DCOLOR is BGRA in memory.
                        b, g, r, a = data[at:at + 4]
                    else:  # UBYTE4N supplies components in memory order.
                        r, g, b, a = data[at:at + 4]
                    rgba.append((r, g, b, a))
                item["input_color_rgba8"] = {
                    "min": [min(c[i] for c in rgba) for i in range(4)],
                    "max": [max(c[i] for c in rgba) for i in range(4)],
                    "zero_alpha": sum(c[3] == 0 for c in rgba),
                    "nonzero_rgb_zero_alpha": sum(c[3] == 0 and any(c[:3]) for c in rgba),
                    "common": collections.Counter(rgba).most_common(8),
                }
            if d["usage"] not in (0, 5) or kind not in (0, 1, 2, 3):
                continue
            n = kind + 1
            if start + n * 4 > stride:
                continue
            rows = [struct.unpack_from("<" + "f" * n, data, at) for at in range(start, len(data), stride)]
            finite = [r for r in rows if all(math.isfinite(x) for x in r)]
            item[f"usage{d['usage']}_index{d['index']}"] = {
                "nonfinite_vertices": len(rows) - len(finite),
                "min": [min(r[i] for r in finite) for i in range(n)] if finite else None,
                "max": [max(r[i] for r in finite) for i in range(n)] if finite else None,
            }
    return {"capture": directory.name, "status_counts": dict(collections.Counter(d["status"] for d in result)),
            "note": "Shader inputs only; indexed ranges may include unused vertices.", "draws": result}


if __name__ == "__main__":
    if len(sys.argv) != 2:
        raise SystemExit("Usage: analyze-particle-input.py CAPTURE_DIR")
    print(json.dumps(analyze(sys.argv[1]), indent=2, allow_nan=False))
