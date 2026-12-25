#!/usr/bin/env python3
"""Benchmark `cep --serve` throughput and latency (keep-alive + concurrency)."""
import argparse
import concurrent.futures
import http.client
import os
import statistics
import subprocess
import time

SCRIPT_DIR = os.path.dirname(os.path.abspath(__file__))
RUST_DIR = os.path.normpath(os.path.join(SCRIPT_DIR, ".."))
CEP_BIN = os.path.join(RUST_DIR, "target", "release", "cep")
PATHS = ["/cep/01001001", "/cep/50100001", "/cep/86130387", "/exists/01001001"]


def worker(port: int, count: int) -> list[float]:
    conn = http.client.HTTPConnection("127.0.0.1", port, timeout=5)
    latencies: list[float] = []
    try:
        for i in range(count):
            path = PATHS[i % len(PATHS)]
            t0 = time.perf_counter_ns()
            conn.request("GET", path, headers={"Connection": "keep-alive"})
            resp = conn.getresponse()
            resp.read()
            t1 = time.perf_counter_ns()
            if resp.status != 200:
                raise RuntimeError(f"Unexpected status {resp.status} for {path}")
            latencies.append((t1 - t0) / 1e6)
    finally:
        conn.close()
    return latencies


def main() -> None:
    parser = argparse.ArgumentParser(description="Benchmark cep HTTP server.")
    parser.add_argument("--port", type=int, default=18089)
    parser.add_argument("--workers", type=int, default=4)
    parser.add_argument("--requests", type=int, default=1000, help="Total requests across workers.")
    args = parser.parse_args()

    proc = subprocess.Popen(
        [CEP_BIN, "--serve", "--host", "127.0.0.1", "--port", str(args.port), "--workers", str(args.workers)],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    try:
        # Wait until ready
        for _ in range(50):
            try:
                c = http.client.HTTPConnection("127.0.0.1", args.port, timeout=1)
                c.request("GET", "/health")
                c.getresponse().read()
                c.close()
                break
            except OSError:
                time.sleep(0.05)
        else:
            raise RuntimeError("Server did not start in time")

        per_worker = max(1, args.requests // args.workers)
        total = per_worker * args.workers
        t0 = time.perf_counter()
        all_lat: list[float] = []
        with concurrent.futures.ThreadPoolExecutor(max_workers=args.workers) as pool:
            futs = [pool.submit(worker, args.port, per_worker) for _ in range(args.workers)]
            for f in futs:
                all_lat.extend(f.result())
        elapsed = time.perf_counter() - t0
        all_lat.sort()
        rps = total / elapsed
        p50 = statistics.median(all_lat)
        p95 = all_lat[int(0.95 * (len(all_lat) - 1))]
        p99 = all_lat[int(0.99 * (len(all_lat) - 1))]
        print(f"cep --serve ({args.workers} workers, {total} reqs, keep-alive):")
        print(f"  Throughput: {rps:,.0f} req/s ({elapsed:.3f}s)")
        print(f"  Latência:   p50={p50:.3f} ms | p95={p95:.3f} ms | p99={p99:.3f} ms")
    finally:
        proc.terminate()
        try:
            proc.wait(timeout=3)
        except subprocess.TimeoutExpired:
            proc.kill()


if __name__ == "__main__":
    main()
