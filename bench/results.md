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

## Results (2026-12-07, T-025: tantivy retrieval)

| Entries | TMX | Generate | Import | p50 | p95 | Queries | Matched |
|---|---|---|---|---|---|---|---|
| 100000 | 30.5 MB | 0.7 s | 2.6 s | 3.69 ms | 5.55 ms | 1000 | 500/1000 |
| 1000000 | 305.1 MB | 4.2 s | 16.8 s | 11.69 ms | 15.30 ms | 1000 | 500/1000 |
| 5000000 | 1525.4 MB | 18.9 s | 82.0 s | 23.76 ms | 32.30 ms | 1000 | 500/1000 |

## Against the targets (architecture 4.4)

| Size | Import target | Lookup p50 target | Lookup p95 target | Status |
|---|---|---|---|---|
| 100k | < 5 s | < 5 ms | < 15 ms | met |
| 1M | < 45 s | < 15 ms | < 40 ms | met |
| 5M | < 4 min | < 40 ms | < 120 ms | met |

Every in-memory query (exact, or one word changed) matched at 75% or more at all sizes.

## How retrieval works now (T-025)

Candidate retrieval moved from SQLite postings blobs to a tantivy index in `<memory>.idx/`
next to the SQLite file (one path; the SQLite `post` table is dropped). One document per
entry; one 12-byte term per distinct source trigram: FNV-1a hash of the language pair plus
the trigram key. A lookup asks tantivy for the doc frequency of each query trigram, keeps
the rarest 20 (or 30% for long queries), runs one OR query top-200, then reranks those by
exact trigram overlap from SQLite and keeps 50. The index is derived data: when its
document count differs from the entries (older memory, interrupted import, schema change)
it is rebuilt from SQLite on open.

## History

| Version | 100k p50 | 1M p50 | 5M p50 / p95 | 1M import |
|---|---|---|---|---|
| T-016 SQLite postings | 13.4 ms | 31 ms | - | - |
| T-021 batched rerank, cache, budget 30k | 4.49 ms | 12.53 ms | 128 / 218 ms | 16.0 s |
| T-025 tantivy, rarest 20 grams, byte terms | 3.69 ms | 11.69 ms | 23.8 / 32.3 ms | 16.8 s |

On the way: text terms like `en-us|de-de:<hex>` made the 1M import 41.6 s; 12-byte binary
terms brought it back to 17 s. Querying all trigrams instead of the rarest 20 made 100k
lookups 7.8 ms.

## Confirm latency (T-041)

Run: `cargo run --release -p prevod-bench -- <entries> 200 --confirm`. After the import, a
200-segment XLIFF next to the memory is opened in `prevod_app::Session` and every segment
is confirmed through `set_target(.., confirm = true)`, the Ctrl+Enter path including the
memory write (T-038). Half the sources are sentences from the memory, half new; all get a
new context, so each confirm inserts. `PREVOD_BENCH_GAP_MS` (default 300) is the pause
between confirms, standing in for typing; 0 is back to back. Afterwards the memory is
reopened and each confirmed source must be found at 100% or more.

Columns: entries after, confirms, p50, p95, max, index segments after, found.

| Version | Gap | Entries | Confirms | p50 | p95 | max | Segments | Found |
|---|---|---|---|---|---|---|---|---|
| T-038 (writer per confirm, SQL scan) | 0 | 100,200 | 200 | 119.7 ms | 184.6 ms | 1014 ms | 208 | 200/200 |
| T-038 | 0 | 1,000,200 | 200 | 88.2 ms | 251.4 ms | - | 6 | 200/200 |
| T-041 | 300 ms | 100,200 | 200 | 10.8 ms | 22.5 ms | 26.7 ms | 5 | 200/200 |
| T-041 | 0 | 100,200 | 200 | 40.5 ms | 53.8 ms | 147.1 ms | 5 | 200/200 |
| T-041 | 300 ms | 1,000,200 | 200 | 16.7 ms | 31.3 ms | 273.7 ms | 6 | 200/200 |
| T-041 | 0 | 1,000,200 | 200 | 53.5 ms | 68.1 ms | 405.6 ms | 6 | 200/200 |

The T-038 1M max is left out: the machine slept during that run.

What changed: the existing-entry check uses the trigram candidates instead of a full
SQLite scan (35 ms at 100k, growing with size); one 15 MB tantivy writer lives on a
background thread instead of a 256 MB writer per confirm; the commit (an fsync, about
60 ms here) runs on that thread. A lookup waits for pending commits, so a confirmed
segment is always found. Back to back, each confirm's lookup waits for the previous
commit, hence the higher numbers; with typing time between confirms it is idle. The
max is an occasional background merge.

## Windows note

On Windows, creating or deleting index files sometimes fails with "Access is denied"
(antivirus scanning new files). The index directory wraps tantivy's MmapDirectory and
retries those operations for up to half a second. Before this, about one test run in ten
failed; after, 0 of 15.

## Not done yet

- OmegaT comparison on the same workloads (needs the owner, see NEEDS-HUMAN.md).
- The corpus is synthetic. Real TMs have more repeated phrasing; rerun when a public
  real-world TMX (e.g. DGT-TM) is approved for the bench.
