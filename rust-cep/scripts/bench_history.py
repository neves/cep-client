#!/usr/bin/env python3
"""Benchmark `cep` (exists & lookup) against Rust `noop` and append history to JSONL."""
import argparse
import datetime
import json
import os
import statistics
import subprocess
import time

SCRIPT_DIR = os.path.dirname(os.path.abspath(__file__))
RUST_DIR = os.path.normpath(os.path.join(SCRIPT_DIR, ".."))
NOOP_SRC = os.path.join(RUST_DIR, "examples", "noop.rs")
NOOP_BIN = os.path.join(RUST_DIR, "target", "release", "noop")
CEP_BIN = os.path.join(RUST_DIR, "target", "release", "cep")
HISTORY_PATH = os.path.join(RUST_DIR, "bench_history.jsonl")
DEFAULT_CEPS = ["01001001", "50100001", "86130387"]


def ensure_noop() -> None:
    if os.path.isfile(NOOP_BIN):
        return
    os.makedirs(os.path.dirname(NOOP_BIN), exist_ok=True)
    subprocess.run(
        [
            "rustc",
            "-C", "opt-level=z",
            "-C", "lto=yes",
            "-C", "codegen-units=1",
            "-C", "strip=symbols",
            "-C", "panic=abort",
            NOOP_SRC,
            "-o", NOOP_BIN,
        ],
        check=True,
    )


def git_revision() -> str:
    env = {
        **os.environ,
        "GIT_CONFIG_GLOBAL": os.environ.get("GIT_CONFIG_GLOBAL", "/dev/null"),
        "GIT_CONFIG_NOSYSTEM": os.environ.get("GIT_CONFIG_NOSYSTEM", "1"),
    }
    try:
        sha = subprocess.run(
            ["git", "rev-parse", "--short", "HEAD"],
            cwd=RUST_DIR,
            env=env,
            capture_output=True,
            text=True,
            check=True,
        ).stdout.strip()
        dirty = subprocess.run(
            ["git", "status", "--porcelain"],
            cwd=RUST_DIR,
            env=env,
            capture_output=True,
            text=True,
        ).stdout.strip()
        return f"{sha}-dirty" if dirty else sha
    except Exception:
        return "unknown"


def cep_version() -> str:
    out = subprocess.run([CEP_BIN, "--version"], capture_output=True, text=True, check=True).stdout.strip()
    return out


def measure(path: str, prefix: list[str], ceps: list[str], warmups: int, runs: int, pass_cep: bool) -> dict:
    devnull = os.open(os.devnull, os.O_WRONLY)
    try:
        for i in range(warmups):
            args = [path, *prefix, ceps[i % len(ceps)]] if pass_cep else [path]
            pid = os.fork()
            if pid == 0:
                os.dup2(devnull, 1)
                os.dup2(devnull, 2)
                os.execv(path, args)
            os.wait4(pid, 0)

        times: list[float] = []
        rss_kib: list[float] = []
        for i in range(runs):
            args = [path, *prefix, ceps[i % len(ceps)]] if pass_cep else [path]
            t0 = time.perf_counter_ns()
            pid = os.fork()
            if pid == 0:
                os.dup2(devnull, 1)
                os.dup2(devnull, 2)
                os.execv(path, args)
            _, status, rusage = os.wait4(pid, 0)
            t1 = time.perf_counter_ns()
            if os.waitstatus_to_exitcode(status) != 0:
                raise RuntimeError(f"Non-zero exit for {args}")
            times.append((t1 - t0) / 1e6)
            rss_kib.append(rusage.ru_maxrss / 1024.0)
    finally:
        os.close(devnull)

    times_sorted = sorted(times)
    p95 = times_sorted[int(0.95 * (len(times_sorted) - 1))]
    return {
        "median_ms": round(statistics.median(times), 3),
        "p95_ms": round(p95, 3),
        "min_ms": round(min(times), 3),
        "max_ms": round(max(times), 3),
        "rss_median_kib": round(statistics.median(rss_kib), 1),
        "rss_max_kib": round(max(rss_kib), 1),
    }


def load_last_entry(path: str) -> dict | None:
    if not os.path.isfile(path):
        return None
    last = None
    with open(path, "r", encoding="utf-8") as f:
        for line in f:
            line = line.strip()
            if line:
                last = json.loads(line)
    return last


def fmt_delta(cur: float, prev: float, unit: str, decimals: int = 2) -> str:
    d = cur - prev
    sign = "+" if d > 0 else ""
    return f"{sign}{d:.{decimals}f} {unit}"


def main() -> None:
    parser = argparse.ArgumentParser(description="Benchmark cep against Rust noop and record history.")
    parser.add_argument("--build", action="store_true", help="Run cargo build --release before measuring.")
    parser.add_argument("--warmups", type=int, default=4, help="Warmup runs per mode (default: 4).")
    parser.add_argument("--runs", type=int, default=44, help="Measured runs per mode (default: 44).")
    parser.add_argument("--history", default=HISTORY_PATH, help="JSONL history output path.")
    parser.add_argument("--no-record", action="store_true", help="Do not append result to history file.")
    args = parser.parse_args()

    if args.build:
        subprocess.run(["cargo", "build", "--release"], cwd=RUST_DIR, check=True)

    ensure_noop()
    if not os.path.isfile(CEP_BIN):
        raise SystemExit(f"Binary not found: {CEP_BIN} (run with --build)")

    noop_size = os.path.getsize(NOOP_BIN)
    cep_size = os.path.getsize(CEP_BIN)

    noop_m = measure(NOOP_BIN, [], DEFAULT_CEPS, args.warmups, args.runs, pass_cep=False)
    exists_m = measure(CEP_BIN, ["--exists"], DEFAULT_CEPS, args.warmups, args.runs, pass_cep=True)
    lookup_m = measure(CEP_BIN, [], DEFAULT_CEPS, args.warmups, args.runs, pass_cep=True)

    record = {
        "timestamp": datetime.datetime.now().astimezone().isoformat(timespec="seconds"),
        "git": git_revision(),
        "version": cep_version(),
        "runs": args.runs,
        "warmups": args.warmups,
        "size_bytes": {
            "noop": noop_size,
            "cep": cep_size,
            "delta_vs_noop": cep_size - noop_size,
        },
        "noop": noop_m,
        "exists": exists_m,
        "lookup": lookup_m,
        "delta_vs_noop": {
            "exists_median_ms": round(exists_m["median_ms"] - noop_m["median_ms"], 3),
            "lookup_median_ms": round(lookup_m["median_ms"] - noop_m["median_ms"], 3),
            "exists_rss_kib": round(exists_m["rss_median_kib"] - noop_m["rss_median_kib"], 1),
            "lookup_rss_kib": round(lookup_m["rss_median_kib"] - noop_m["rss_median_kib"], 1),
        },
    }

    prev = load_last_entry(args.history)

    print(f"=== Benchmark {record['version']} ({record['git']}) — {record['runs']} runs ===")
    print(f"{'Mode':<14} {'Size (B)':>12} {'Median':>10} {'p95':>10} {'RSS':>10} {'Δ vs noop':>22}")
    print(f"{'noop':<14} {noop_size:>12,d} {noop_m['median_ms']:>7.2f} ms {noop_m['p95_ms']:>7.2f} ms {noop_m['rss_median_kib']:>6.0f} KiB {'-':>22}")
    print(
        f"{'cep --exists':<14} {cep_size:>12,d} {exists_m['median_ms']:>7.2f} ms {exists_m['p95_ms']:>7.2f} ms "
        f"{exists_m['rss_median_kib']:>6.0f} KiB "
        f"{record['delta_vs_noop']['exists_median_ms']:+.2f} ms / {record['delta_vs_noop']['exists_rss_kib']:+.0f} KiB"
    )
    print(
        f"{'cep (lookup)':<14} {cep_size:>12,d} {lookup_m['median_ms']:>7.2f} ms {lookup_m['p95_ms']:>7.2f} ms "
        f"{lookup_m['rss_median_kib']:>6.0f} KiB "
        f"{record['delta_vs_noop']['lookup_median_ms']:+.2f} ms / {record['delta_vs_noop']['lookup_rss_kib']:+.0f} KiB"
    )

    if prev:
        print(f"\nvs anterior ({prev['timestamp']} | {prev['git']}):")
        print(f"  Tamanho cep:        {fmt_delta(cep_size, prev['size_bytes']['cep'], 'B', 0)}")
        print(f"  Δ exists vs noop:   {fmt_delta(record['delta_vs_noop']['exists_median_ms'], prev['delta_vs_noop']['exists_median_ms'], 'ms')}")
        print(f"  Δ lookup vs noop:   {fmt_delta(record['delta_vs_noop']['lookup_median_ms'], prev['delta_vs_noop']['lookup_median_ms'], 'ms')}")
        print(f"  Δ RSS exists:       {fmt_delta(record['delta_vs_noop']['exists_rss_kib'], prev['delta_vs_noop']['exists_rss_kib'], 'KiB', 0)}")
        print(f"  Δ RSS lookup:       {fmt_delta(record['delta_vs_noop']['lookup_rss_kib'], prev['delta_vs_noop']['lookup_rss_kib'], 'KiB', 0)}")

    if not args.no_record:
        with open(args.history, "a", encoding="utf-8") as f:
            f.write(json.dumps(record, ensure_ascii=False) + "\n")
        print(f"\nRegistrado em: {args.history}")


if __name__ == "__main__":
    main()
