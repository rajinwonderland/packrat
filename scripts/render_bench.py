#!/usr/bin/env python3
"""Copy Criterion estimates into bench/results/micro and render markdown tables.

Reads target/criterion/**/new/estimates.json after `cargo bench`.
Writes:
  - bench/results/micro/*.json (raw copies)
  - bench/results/micro/meta.json (host, rustc, git SHA)
  - README.md between <!-- bench:micro:start --> and <!-- bench:micro:end -->
  - docs/index.md between <!-- bench:node_size:start --> and <!-- bench:node_size:end -->

No benchmark numbers are invented. Missing estimates become a placeholder row.
"""

from __future__ import annotations

import json
import os
import platform
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
CRITERION = ROOT / "target" / "criterion"
OUT = ROOT / "bench" / "results" / "micro"
README = ROOT / "README.md"
INDEX_DOC = ROOT / "docs" / "index.md"

MICRO_START = "<!-- bench:micro:start -->"
MICRO_END = "<!-- bench:micro:end -->"
NODE_START = "<!-- bench:node_size:start -->"
NODE_END = "<!-- bench:node_size:end -->"


def run(cmd: list[str]) -> str:
    try:
        return subprocess.check_output(cmd, cwd=ROOT, text=True).strip()
    except (subprocess.CalledProcessError, FileNotFoundError):
        return "unknown"


def hardware_line() -> dict:
    system = platform.system()
    machine = platform.machine()
    meta: dict = {
        "os": f"{system} {platform.release()}",
        "arch": machine,
        "python": platform.python_version(),
    }
    if system == "Darwin":
        meta["cpu"] = run(["sysctl", "-n", "machdep.cpu.brand_string"])
        mem = run(["sysctl", "-n", "hw.memsize"])
        if mem.isdigit():
            meta["memory_gib"] = round(int(mem) / (1024**3), 1)
        meta["logical_cpus"] = run(["sysctl", "-n", "hw.ncpu"])
        sw = run(["sw_vers", "-productVersion"])
        if sw != "unknown":
            meta["os"] = f"macOS {sw} ({machine})"
    elif system == "Linux":
        cpu = "unknown"
        model = Path("/proc/cpuinfo")
        if model.exists():
            for line in model.read_text().splitlines():
                if line.startswith("model name"):
                    cpu = line.split(":", 1)[1].strip()
                    break
        meta["cpu"] = cpu
        meminfo = Path("/proc/meminfo")
        if meminfo.exists():
            for line in meminfo.read_text().splitlines():
                if line.startswith("MemTotal:"):
                    kib = int(line.split()[1])
                    meta["memory_gib"] = round(kib / (1024**2), 1)
                    break
        meta["logical_cpus"] = str(os.cpu_count() or "unknown")
    else:
        meta["cpu"] = platform.processor() or "unknown"
        meta["logical_cpus"] = str(os.cpu_count() or "unknown")
    return meta


def collect_estimates() -> dict[str, Path]:
    """Map relative criterion key -> estimates.json path."""
    found: dict[str, Path] = {}
    if not CRITERION.is_dir():
        return found
    for path in CRITERION.rglob("new/estimates.json"):
        rel = path.relative_to(CRITERION).parent.parent
        key = "/".join(rel.parts)
        found[key] = path
    return found


def copy_results(found: dict[str, Path]) -> list[str]:
    OUT.mkdir(parents=True, exist_ok=True)
    for old in OUT.glob("*.json"):
        if old.name != "meta.json":
            old.unlink()
    keys = []
    for key, src in sorted(found.items()):
        name = key.replace("/", "__") + ".json"
        dst = OUT / name
        shutil.copy2(src, dst)
        keys.append(key)
    return keys


def load_mean(key: str, found: dict[str, Path]) -> dict | None:
    path = found.get(key)
    if path is None:
        # Prefer committed copy under bench/results/micro
        committed = OUT / (key.replace("/", "__") + ".json")
        if not committed.exists():
            return None
        path = committed
    data = json.loads(path.read_text())
    mean = data["mean"]
    ci = mean["confidence_interval"]
    return {
        "point_ns": mean["point_estimate"],
        "lo_ns": ci["lower_bound"],
        "hi_ns": ci["upper_bound"],
        "confidence_level": ci.get("confidence_level", 0.95),
    }


def format_time(ns: float) -> str:
    abs_ns = abs(ns)
    if abs_ns >= 1e6:
        return f"{ns / 1e6:.3f} ms"
    if abs_ns >= 1e3:
        return f"{ns / 1e3:.2f} µs"
    return f"{ns:.1f} ns"


def format_cell(stat: dict | None) -> str:
    if stat is None:
        return "_missing (run cargo bench)_"
    mean = format_time(stat["point_ns"])
    lo = format_time(stat["lo_ns"])
    hi = format_time(stat["hi_ns"])
    return f"{mean} (95% CI {lo} .. {hi})"


def replace_block(text: str, start: str, end: str, body: str) -> str:
    if start not in text or end not in text:
        raise SystemExit(f"missing markers {start!r} .. {end!r}")
    before, rest = text.split(start, 1)
    _, after = rest.split(end, 1)
    return before + start + "\n" + body.rstrip() + "\n" + end + after


def render_micro_table(found: dict[str, Path]) -> str:
    lines = [
        "**Preliminary** microbenchmarks on synthetic boxes. Not the OSM / tile workload.",
        "",
        "Times are Criterion means with 95% confidence intervals. Packrat build uses node size 16.",
        "rstar build uses `RTree::bulk_load`. Query rows time a batch of 256 seeded boxes.",
        "",
        "| Items | Build packrat | Build rstar bulk_load | Query packrat `query` | Query packrat `query_with` | Query rstar |",
        "| --- | --- | --- | --- | --- | --- |",
    ]
    for n in ("100000", "1000000"):
        label = "100k" if n == "100000" else "1M"
        build_p = load_mean(f"index_build/packrat_ns16/{n}", found)
        if build_p is None:
            build_p = load_mean(f"index_build/packrat/{n}", found)
        build_r = load_mean(f"index_build/rstar_bulk_load/{n}", found)
        if build_r is None:
            build_r = load_mean(f"index_build/rstar/{n}", found)
        q = load_mean(f"index_query/packrat_query/{n}", found)
        if q is None:
            q = load_mean(f"index_query/packrat/{n}", found)
        qw = load_mean(f"index_query/packrat_query_with/{n}", found)
        qr = load_mean(f"index_query/rstar/{n}", found)
        lines.append(
            "| "
            + " | ".join(
                [
                    label,
                    format_cell(build_p),
                    format_cell(build_r),
                    format_cell(q),
                    format_cell(qw),
                    format_cell(qr),
                ]
            )
            + " |"
        )
    return "\n".join(lines)


def render_node_size_table(found: dict[str, Path]) -> str:
    lines = [
        "Rendered from Criterion. 1M items. 256 seeded queries per set.",
        "Small set targets about 1 hit. Medium set targets about 100 hits.",
        "Measured means are printed by the bench harness at run time.",
        "",
        "| Node size | Build | `query` small | `query_with` small | `query` medium | `query_with` medium |",
        "| --- | --- | --- | --- | --- | --- |",
    ]
    for ns in ("4", "8", "16", "32"):
        row = [
            ns,
            format_cell(load_mean(f"index_build_node_size/{ns}", found)),
            format_cell(load_mean(f"index_query_node_size/query_small/{ns}", found)),
            format_cell(load_mean(f"index_query_node_size/query_with_small/{ns}", found)),
            format_cell(load_mean(f"index_query_node_size/query_medium/{ns}", found)),
            format_cell(load_mean(f"index_query_node_size/query_with_medium/{ns}", found)),
        ]
        lines.append("| " + " | ".join(row) + " |")
    lines.extend(
        [
            "",
            "| Baseline | Time |",
            "| --- | --- |",
            f"| rstar small | {format_cell(load_mean('index_query_node_size/rstar_small', found))} |",
            f"| rstar medium | {format_cell(load_mean('index_query_node_size/rstar_medium', found))} |",
        ]
    )
    return "\n".join(lines)


def write_meta(copied_keys: list[str]) -> dict:
    hw = hardware_line()
    meta = {
        "git_sha": run(["git", "rev-parse", "HEAD"]),
        "rustc": run(["rustc", "--version"]),
        "cargo": run(["cargo", "--version"]),
        "hardware": hw,
        "criterion_keys": copied_keys,
        "note": (
            "Preliminary laptop numbers. Final packrat vs PostGIS vs Martin "
            "numbers will come from a pinned Linux host in milestone 4."
        ),
    }
    (OUT / "meta.json").write_text(json.dumps(meta, indent=2) + "\n")
    return meta


def hardware_blurb(meta: dict) -> str:
    hw = meta["hardware"]
    cpu = hw.get("cpu", "unknown")
    mem = hw.get("memory_gib")
    mem_s = f"{mem} GiB" if mem is not None else "unknown RAM"
    cpus = hw.get("logical_cpus", "?")
    os_s = hw.get("os", "unknown OS")
    return (
        f"Host: {cpu}, {mem_s}, {cpus} logical CPUs, {os_s}. "
        f"rustc: {meta['rustc']}. git: `{meta['git_sha'][:12]}`."
    )


def main() -> int:
    found = collect_estimates()
    if found:
        keys = copy_results(found)
        source = "target/criterion"
    else:
        # Fall back to committed JSON only
        keys = []
        for path in sorted(OUT.glob("*.json")):
            if path.name == "meta.json":
                continue
            keys.append(path.stem.replace("__", "/"))
        if not keys:
            print(
                "No Criterion estimates in target/criterion and no bench/results/micro JSON.",
                file=sys.stderr,
            )
            return 1
        # Rebuild found map from committed files for rendering
        found = {
            k: OUT / (k.replace("/", "__") + ".json")
            for k in keys
            if (OUT / (k.replace("/", "__") + ".json")).exists()
        }
        source = "bench/results/micro"

    meta = write_meta(keys)
    print(f"Copied/using {len(keys)} estimate files from {source}")

    micro_body = "\n".join(
        [
            render_micro_table(found),
            "",
            hardware_blurb(meta),
            "",
            "Reproduce:",
            "",
            "```bash",
            "cargo bench --bench index",
            "python3 scripts/render_bench.py",
            "```",
        ]
    )
    readme = README.read_text()
    README.write_text(replace_block(readme, MICRO_START, MICRO_END, micro_body))
    print(f"Updated {README.relative_to(ROOT)}")

    if INDEX_DOC.exists():
        node_body = render_node_size_table(found)
        index_text = INDEX_DOC.read_text()
        INDEX_DOC.write_text(replace_block(index_text, NODE_START, NODE_END, node_body))
        print(f"Updated {INDEX_DOC.relative_to(ROOT)}")

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
