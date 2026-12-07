# TM benchmark results

Run: `cargo run --release -p prevod-bench -- <entries> [queries]` (default 100000, 1000).

The binary generates a synthetic en-US -> de-DE TMX with a fixed seed: a 20,000-word
vocabulary per language with a skewed (Zipf-like) word pick, sentences of 3 to 32 words
(most 10 to 18), one in five with a number. It then times the import into a fresh SQLite
file and times 1,000 lookups. Half of the queries come from the memory (one in four exact,
three in four with one word changed), half are new sentences. A lookup is what
`prevod tm lookup` does: trigram candidates (top 50) plus scoring each one. 20 warm-up
lookups run first. Files go to the system temp dir and are deleted afterwards.

Columns: entries, TMX size, generation time, import time, lookup p50, lookup p95,
queries, queries with a match of 75% or more (the in-memory half should all match).

## Machine

- CPU: AMD Ryzen 5 7535HS (6 cores, 12 threads)
- RAM: 16 GB
- Disk: Micron NVMe SSD (MTFDKBA1T0QFM)
- OS: Windows 11 Pro 23H2 (10.0.22631)
- rustc 1.99.1, release profile, SQLite bundled with rusqlite 0.43

## Results (2026-12-07)

| Entries | TMX | Generate | Import | p50 | p95 | Queries | Matched |
|---|---|---|---|---|---|---|---|
| 100000 | 30.5 MB | 0.4 s | 1.8 s | 4.49 ms | 6.88 ms | 1000 | 500/1000 |
| 1000000 | 305.1 MB | 3.7 s | 16.0 s | 12.53 ms | 17.42 ms | 1000 | 499/1000 |
| 5000000 | 1525.4 MB | 21.9 s | 84.6 s | 127.87 ms | 218.36 ms | 1000 | 499/1000 |

## Against the targets (architecture 4.4)

| Size | Import target | Lookup p50 target | Lookup p95 target | Status |
|---|---|---|---|---|
| 100k | < 5 s | < 5 ms | < 15 ms | met |
| 1M | < 45 s | < 15 ms | < 40 ms | met |
| 5M | < 4 min | < 40 ms | < 120 ms | import met; lookup NOT met (p50 128 ms, p95 218 ms) |

## What changed to get here (T-021)

Before T-021, lookup on this corpus measured p50 13.4 ms at 100k. Changes in prevod-tm:

1. Reranking read the 200 pool rows one at a time with full entries. It now reads only the
   normalized source of the pool in one `IN (...)` query, then fetches full entries for
   the final 50 only. p50 at 100k: 13.4 -> 5.0 ms.
2. SQLite page cache 128 MB and memory-mapped reads (`cache_size`, `mmap_size` pragmas).
3. Postings read budget 40,000 -> 30,000 ids. 20,000 was faster (3.8 ms at 100k) but lost
   one near match at 1M; 30,000 keeps full recall at both sizes.

## Not done yet

- 5M lookup misses its targets by about 3x. Retrieval (trigram postings plus rerank) is
  127 of the 128 ms. Next step, per architecture 4.4: move candidate retrieval to tantivy,
  or shard postings so a lookup reads less. Needs its own task.

- OmegaT comparison on the same workloads (needs the owner, see NEEDS-HUMAN.md).
- The corpus is synthetic. Real TMs have more repeated phrasing; rerun when a public
  real-world TMX (e.g. DGT-TM) is approved for the bench.
