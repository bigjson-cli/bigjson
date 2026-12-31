# Where the targets stand

- Day: 2026-12-31
- Commit: cd79ba247279
- Machine: Intel(R) Xeon(R) Processor @ 2.10GHz, cores: 4, memory: 15.7 GiB, system: linux 6.18.44 x86_64
- Build: shipped (static Linux program)

| What | Goal | Middle | Best | Worst | Runs | Met |
|---|---|---|---|---|---|---|
| `file.open` to the first window, out of memory | under 100 ms | 8.05 ms | 5.93 ms | 13.1 ms | 10 | yes |
| `file.open` to the first window, in memory | under 100 ms | 15.5 ms | 9.96 ms | 22.6 ms | 10 | yes |
| A jump, out of memory, the index done | under 200 ms | 2.78 ms | 2.21 ms | 4.78 ms | 200 | yes |
| A jump, in memory, the index done | under 200 ms | 2.19 ms | 1.92 ms | 3.99 ms | 200 | yes |
| A jump while the index runs, out of memory | under 200 ms | 3.01 ms | 1.97 ms | 5.55 ms | 200 | yes |
| A jump while a count runs, in memory | under 200 ms | 2.63 ms | 1.75 ms | 6.72 ms | 200 | yes |
| The next 200 records while scrolling, in memory | within 30 ms | 2.19 ms | 1.89 ms | 3.16 ms | 200 | yes |
| The next 200 records while a count runs, in memory | within 30 ms | 1.95 ms | 1.74 ms | 4.30 ms | 200 | yes |
| Indexing JSONL of 10.000 GB, out of memory | at least 1 GB/s | 1.86 GB/s | 1.90 GB/s | 1.81 GB/s | 3 | yes |
| Indexing JSONL of 10.000 GB, in memory | at least 1 GB/s | 14.2 GB/s | 14.3 GB/s | 12.2 GB/s | 3 | yes |
| Indexing a document of 3.000 GB, in memory | at least 0.5 GB/s | 0.690 GB/s | 0.778 GB/s | 0.680 GB/s | 3 | yes |
| Indexing a document of 3.000 GB, in memory, its list opened at once, until that is ready |  | 0.783 GB/s | 0.791 GB/s | 0.626 GB/s | 3 |  |
| A filter on two fields, for each thread of the pass | at least 300 MB/s | 376 MB/s | 378 MB/s | 365 MB/s | 3 | yes |
| Peak memory during that filter on two fields, file of 10.000 GB | under 300 MB | 33.7 MB | 27.7 MB | 37.9 MB | 3 | yes |
| A filter on all 16 fields, for each thread of the pass |  | 126 MB/s | 135 MB/s | 123 MB/s | 3 |  |
| Peak memory during that filter on all 16 fields, file of 10.000 GB | under 300 MB | 31.0 MB | 25.5 MB | 37.0 MB | 3 | yes |
| A filter on a pattern and lower(), for each thread of the pass |  | 283 MB/s | 287 MB/s | 277 MB/s | 3 |  |
| Peak memory during that filter on a pattern and lower(), file of 10.000 GB | under 300 MB | 27.5 MB | 24.2 MB | 31.0 MB | 3 | yes |
| A filter that reads `level` |  | 9.11 s | 8.65 s | 9.12 s | 3 |  |
| Building the index on `level` |  | 9.04 s | 8.90 s | 9.06 s | 3 |  |
| Speed of building it, as a share of that of the filter on `level` | at least 0.5 | 1.01 | 1.02 | 0.956 | 3 | yes |
| A filter that the index on `level` answers, a value of it, for each GB | under 100 ms | 47.0 ms | 41.9 ms | 47.3 ms | 3 | yes |
| Peak memory while the index on `level` is built | under 300 MB | 38.2 MB | 31.4 MB | 38.3 MB | 3 | yes |
| What the peak is higher than before it, for each thread, `level` | at most 5 MB | 2.06 MB | 2.02 MB | 2.08 MB | 3 | yes |
| A filter that reads `latency_ms` |  | 8.77 s | 8.60 s | 9.38 s | 3 |  |
| Building the index on `latency_ms` |  | 8.47 s | 8.41 s | 8.85 s | 3 |  |
| Speed of building it, as a share of that of the filter on `latency_ms` | at least 0.5 | 1.02 | 1.11 | 0.991 | 3 | yes |
| A filter that the index on `latency_ms` answers, a range of numbers, for each GB | under 100 ms | 57.5 ms | 57.0 ms | 62.5 ms | 3 | yes |
| Peak memory while the index on `latency_ms` is built | under 300 MB | 38.6 MB | 32.1 MB | 39.1 MB | 3 | yes |
| What the peak is higher than before it, for each thread, `latency_ms` | at most 5 MB | 2.11 MB | 2.09 MB | 2.11 MB | 3 | yes |
| A filter that reads `ts` |  | 9.39 s | 8.51 s | 9.44 s | 3 |  |
| Building the index on `ts` |  | 11.6 s | 11.5 s | 12.5 s | 3 |  |
| Speed of building it, as a share of that of the filter on `ts` | at least 0.5 | 0.755 | 0.817 | 0.732 | 3 | yes |
| A filter that the index on `ts` answers, a range of dates, for each GB | under 100 ms | 31.8 ms | 31.5 ms | 31.8 ms | 3 | yes |
| A filter that the index on `ts` answers, a text in it, for each GB | under 300 ms | 206 ms | 195 ms | 206 ms | 3 | yes |
| Peak memory while the index on `ts` is built | under 300 MB | 37.4 MB | 33.3 MB | 37.8 MB | 3 | yes |
| What the peak is higher than before it, for each thread, `ts` | at most 5 MB | 2.59 MB | 2.58 MB | 2.67 MB | 3 | yes |
| Opening a session with a file of 10.000 GB, from the start of the program to the first window, out of memory | under 200 ms | 37.0 ms | 24.6 ms | 62.5 ms | 10 | yes |
| Opening a session with a file of 10.000 GB, from the start of the program to the first window, in memory | under 200 ms | 36.9 ms | 20.6 ms | 52.9 ms | 10 | yes |
| A filter over 1.005 GB of lines of 4 to 8 MiB, for each thread, ten in a row |  | 530 MB/s | 577 MB/s | 375 MB/s | 10 |  |
| Peak memory during each of them, lines of 4 to 8 MiB | under 300 MB | 58.2 MB | 57.6 MB | 58.2 MB | 10 | yes |
| A filter over 1.038 GB of lines of 15 to 60 MiB, for each thread, ten in a row |  | 204 MB/s | 215 MB/s | 164 MB/s | 10 |  |
| Peak memory during each of them, lines of 15 to 60 MiB | under 300 MB | 145 MB | 141 MB | 145 MB | 10 | yes |
| Peak memory while ten filters replace each other, lines of 4 to 8 MiB | under 300 MB | 58.9 MB | 58.4 MB | 60.0 MB | 10 | yes |
| Peak memory while ten filters replace each other, lines of 15 to 60 MiB | under 300 MB | 146 MB | 141 MB | 146 MB | 10 | yes |
| An export of 1.001 GB with a query whose outputs are as large as the records, 2.5 MiB each |  | 2161 ms | 2083 ms | 2207 ms | 3 |  |
| Peak memory during that export | under 300 MB | 47.0 MB | 45.7 MB | 47.2 MB | 3 | yes |
| An export of 1.001 GB with a query whose outputs are as large as the records, 2.5 MiB each, normal build with the allocator of the system |  | 1673 ms | 1657 ms | 1738 ms | 3 |  |
| Peak memory during that export, normal build with the allocator of the system | under 300 MB | 69.2 MB | 68.9 MB | 70.5 MB | 3 | yes |
| The filter on a pattern and lower(), both builds in turns, this build |  | 314 MB/s | 316 MB/s | 314 MB/s | 3 |  |
| The filter on a pattern and lower(), both builds in turns, normal build with the allocator of the system |  | 317 MB/s | 321 MB/s | 316 MB/s | 3 |  |
| `cp` of the file and a flush, before the save of one changed value in 10.000 GB |  | 15.3 s | 14.0 s | 18.6 s | 3 |  |
| Save of one changed value in 10.000 GB |  | 13.4 s | 12.6 s | 14.1 s | 3 |  |
| The same, as a share of that `cp`: one changed value in 10.000 GB | at most 2 | 0.819 | 0.755 | 0.957 | 3 | yes |
| Peak memory during the save of one changed value in 10.000 GB | under 300 MB | 23.0 MB | 22.9 MB | 23.2 MB | 3 | yes |
| A bulk change on 1001914 records, added: the answer | within 1 s | 8.76 ms | 7.79 ms | 11.9 ms | 3 | yes |
| A bulk change on 1001914 records, undone: the answer | within 1 s | 0.747 ms | 0.464 ms | 1.04 ms | 3 | yes |
| A bulk change on 1001914 records, done again: the answer | within 1 s | 0.407 ms | 0.391 ms | 0.679 ms | 3 | yes |
| The count of its filter after each of these, until it is complete |  | 3.65 s | 1.39 s | 4.10 s | 9 |  |
| The next 200 records while scrolling, with that change pending, in memory | within 30 ms | 2.47 ms | 2.02 ms | 3.38 ms | 200 | yes |
| A jump, with that change pending, in memory | under 200 ms | 2.41 ms | 2.06 ms | 4.19 ms | 200 | yes |
| A jump while the count after it runs, with that change pending, in memory | under 200 ms | 2.48 ms | 2.04 ms | 10.7 ms | 200 | yes |
| Peak memory during all of that | under 300 MB | 43.5 MB | 43.5 MB | 43.5 MB | 1 | yes |
| What it holds more for each record of the change, one pending |  | 5.67 B | 5.09 B | 6.25 B | 3 |  |
| `cp` of the file and a flush, before the save of a change in 1001914 records of 10.000 GB |  | 14.4 s | 13.4 s | 19.9 s | 3 |  |
| Save of a change in 1001914 records of 10.000 GB |  | 9.05 s | 8.89 s | 10.6 s | 3 |  |
| The same, as a share of that `cp`: a change in 1001914 records of 10.000 GB | at most 3 | 0.627 | 0.531 | 0.664 | 3 | yes |
| Peak memory during the save of a change in 1001914 records of 10.000 GB | under 300 MB | 41.3 MB | 41.3 MB | 41.8 MB | 3 | yes |

Made by `cargo xtask measure --size 10GB --runs 3`. A target is met when every run meets it.

- The files lie on this kind of disk: a virtual one.
- Times are those of the protocol, taken by a client on the same machine: from sending a request to the last byte of the answer.
- "In memory": the file was read once before, and the program then read less than 1 in 100 of it from the disk. "Out of memory": the system was asked to forget the file, and the program then read it from the disk. Both are seen from what the system counts for the program. The host of a virtual machine can still have the file.
- A filter pass has 3 threads here, all cores but one. Each run has a constant of its own, so none is answered from memory. Every record was tested.
- Peak memory is `VmHWM`, set back before each run. It holds the parts of the program file that are in use, not the files that it reads.
- The shipped Linux program has the allocator mimalloc; the normal build has that of the system, here the C library.
- A save, and the copy with `cp` just before it, read the file from the disk, and both end when all is on the disk. Each share is that of such a pair.
- The rows of the export with a query whose outputs are large, and those of the filter in both builds, were taken in second runs on the same commit, with `--only`. The first run had no normal build beside it.
- What a pending change of a million records holds grows with the number of reading threads. The test `a_million_records_change_at_once` took 19, 39, 88 and 140 MiB more with 2, 4, 8 and 12 cores. The cores were pretended on a machine with 4, with `sched_getaffinity`.

## A file of 100 GB, by hand

- Day: 2026-12-31
- Commit: cd79ba247279
- Machine and build: as above
- File: 100,000,030,720 bytes, ten copies that share their blocks, as [README.md](README.md) says. Out of memory at the start

| Step, in a real page in Chromium | Seen | Time | Peak |
|---|---|---|---|
| Open, until the first records are there | the index at 0% | 0.4 s | 20.8 MB |
| Jump to 50% and to 90% while the index runs | the index at 1% | 0.3 s | 23.0 MB |
| From there until the index is ready | 295,330,870 records | 35.6 s | 33.7 MB |
| The filter `level == "error" and latency_ms > 500`, counted to the end | 6,280,170 matches | 50.6 s | 67.8 MB |

The goal is under 300 MB while filtering: **met**, the highest `VmHWM` is 67.8 MB. It was one run. The records are ten times those of the file of 10 GB, 29,533,087.

## The export with three fields, by hand

- Day: 2026-12-31
- Commit: cd79ba247279
- Machine and build: as above
- File: 10,000,003,072 bytes, 29,533,087 records, 14,823 of them broken. Out of memory before each export

`bigjson export` wrote all records, and then `$.map(r => ({time: r.ts, who: r.user.id, level: r.level}))`, in turns. Each time is until all is on the disk.

| What | Goal | Middle | Best | Worst | Runs | Met |
|---|---|---|---|---|---|---|
| Export without a query, 10.0 GB written |  | 20.9 s | 20.8 s | 21.1 s | 3 |  |
| Export with three fields, 2.82 GB written |  | 17.8 s | 17.8 s | 18.0 s | 3 |  |
| The time with three fields, as a share of that without a query | at most 1.5 | 0.857 | 0.844 | 0.861 | 3 | yes |
| Peak memory without a query | under 300 MB | 14.3 MB | 14.3 MB | 14.4 MB | 3 | yes |
| Peak memory with three fields | under 300 MB | 20.2 MB | 18.8 MB | 20.8 MB | 3 | yes |

Each share is that of a pair.
