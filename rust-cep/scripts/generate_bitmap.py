#!/usr/bin/env python3
"""Build a 3-level POPCNT-ranked exact bitmap (blk=8/512) of existing CEPs."""
import os
import struct
import subprocess

SCRIPT_DIR = os.path.dirname(os.path.abspath(__file__))
DATA_DIR = os.path.normpath(os.path.join(SCRIPT_DIR, "..", "data"))

CHECKPOINT_WORDS = 16  # 1 u32 rank checkpoint per 16 u64 words (1024 bits)
L0_WORDS = (100_000_000 + 8 * 64 * 64 - 1) // (8 * 64 * 64)  # 3052


def read_varint(buf: bytes, p: int) -> tuple[int, int]:
    n = 0
    shift = 0
    while True:
        b = buf[p]
        p += 1
        n |= (b & 127) << shift
        if b < 128:
            return n, p
        shift += 7


def zdec(blob: bytes) -> bytes:
    return subprocess.run(
        ["zstd", "-d", "-q", "-c"],
        input=blob,
        capture_output=True,
        check=True,
    ).stdout


def build_checkpoints(words: list[int]) -> list[int]:
    cps = []
    acc = 0
    for i, w in enumerate(words):
        if i % CHECKPOINT_WORDS == 0:
            cps.append(acc)
        acc += w.bit_count()
    return cps


def main() -> None:
    with open(os.path.join(DATA_DIR, "rows.idx"), "rb") as f:
        ridx = f.read()
    with open(os.path.join(DATA_DIR, "rows.zst"), "rb") as f:
        rblob = f.read()

    l2_map: dict[int, int] = {}
    total_ceps = 0
    for b in range(len(ridx) // 4 - 1):
        s, e = struct.unpack_from("<2I", ridx, b * 4)
        if s == e:
            continue
        raw = zdec(rblob[s:e])
        q = 0
        num = b * 100000
        runs, q = read_varint(raw, q)
        for _ in range(runs):
            _, q = read_varint(raw, q)
            cnt, q = read_varint(raw, q)
            for _ in range(cnt):
                d, q = read_varint(raw, q)
                num += d
                _, q = read_varint(raw, q)
                _, q = read_varint(raw, q)
                g1 = num >> 3
                l2_map[g1] = l2_map.get(g1, 0) | (1 << (num & 7))
                total_ceps += 1

    l1_map: dict[int, int] = {}
    for g1 in sorted(l2_map):
        g0 = g1 >> 6
        b1 = g1 & 63
        l1_map[g0] = l1_map.get(g0, 0) | (1 << b1)

    l0_words = [0] * L0_WORDS
    l1_words: list[int] = []
    l2_bytes = bytearray()

    for g0 in sorted(l1_map):
        w0 = g0 >> 6
        b0 = g0 & 63
        l0_words[w0] |= 1 << b0
        l1_word = l1_map[g0]
        l1_words.append(l1_word)
        base_g1 = g0 << 6
        for b1 in range(64):
            if (l1_word >> b1) & 1:
                l2_bytes.append(l2_map[base_g1 + b1])

    r0 = build_checkpoints(l0_words)
    r1 = build_checkpoints(l1_words)

    out_path = os.path.join(DATA_DIR, "bitmap.bin")
    with open(out_path, "wb") as f:
        f.write(struct.pack("<5I", len(l0_words), len(l1_words), len(r0), len(r1), len(l2_bytes)))
        f.write(struct.pack(f"<{len(r0)}I", *r0))
        f.write(struct.pack(f"<{len(r1)}I", *r1))
        f.write(struct.pack(f"<{len(l0_words)}Q", *l0_words))
        f.write(struct.pack(f"<{len(l1_words)}Q", *l1_words))
        f.write(l2_bytes)

    total = os.path.getsize(out_path)
    print(f"CEPs indexed: {total_ceps:,d}")
    print(f"bitmap.bin total: {total:,d} bytes ({total/1024/1024:.3f} MiB)")


if __name__ == "__main__":
    main()
