# Where the targets stand

- Day: 2026-12-29
- Commit: 59cf173dc560
- Machine: Intel(R) Xeon(R) Processor @ 2.10GHz, cores: 4, memory: 15.7 GiB, system: linux 6.18.44 x86_64
- Build: shipped (static Linux program)

| What | Goal | Middle | Best | Worst | Runs | Met |
|---|---|---|---|---|---|---|
| `file.open` to the first window, out of memory | under 100 ms | 7.31 ms | 4.98 ms | 11.0 ms | 10 | yes |
| `file.open` to the first window, in memory | under 100 ms | 10.2 ms | 5.36 ms | 14.8 ms | 10 | yes |
| A jump, out of memory, the index done | under 200 ms | 2.85 ms | 2.04 ms | 24.2 ms | 200 | yes |
| A jump, in memory, the index done | under 200 ms | 2.11 ms | 1.59 ms | 2.68 ms | 200 | yes |
| A jump while the index runs, out of memory | under 200 ms | 2.93 ms | 1.61 ms | 6.22 ms | 200 | yes |
| A jump while a count runs, in memory | under 200 ms | 1.88 ms | 1.54 ms | 5.80 ms | 200 | yes |
| The next 200 records while scrolling, in memory | within 30 ms | 1.94 ms | 1.46 ms | 2.57 ms | 200 | yes |
| The next 200 records while a count runs, in memory | within 30 ms | 1.80 ms | 1.35 ms | 5.05 ms | 200 | yes |
| Indexing JSONL of 10.000 GB, out of memory | at least 1 GB/s | 1.71 GB/s | 1.85 GB/s | 1.56 GB/s | 3 | yes |
| Indexing JSONL of 10.000 GB, in memory | at least 1 GB/s | 14.9 GB/s | 16.3 GB/s | 12.7 GB/s | 3 | yes |
| Indexing a document of 3.000 GB, in memory | at least 0.5 GB/s | 0.903 GB/s | 1.02 GB/s | 0.842 GB/s | 3 | yes |
| Indexing a document of 3.000 GB, in memory, its list opened at once, until that is ready |  | 0.889 GB/s | 0.955 GB/s | 0.862 GB/s | 3 |  |
| A filter on two fields, for each thread of the pass | at least 300 MB/s | 449 MB/s | 452 MB/s | 445 MB/s | 3 | yes |
| Peak memory during that filter on two fields, file of 10.000 GB | under 300 MB | 31.5 MB | 26.2 MB | 36.4 MB | 3 | yes |
| A filter on all 16 fields, for each thread of the pass |  | 149 MB/s | 154 MB/s | 140 MB/s | 3 |  |
| Peak memory during that filter on all 16 fields, file of 10.000 GB | under 300 MB | 29.2 MB | 23.8 MB | 34.7 MB | 3 | yes |
| A filter on a pattern and lower(), for each thread of the pass |  | 342 MB/s | 348 MB/s | 320 MB/s | 3 |  |
| Peak memory during that filter on a pattern and lower(), file of 10.000 GB | under 300 MB | 26.4 MB | 23.2 MB | 29.3 MB | 3 | yes |
| A filter that reads `level` |  | 7.45 s | 6.88 s | 8.06 s | 3 |  |
| Building the index on `level` |  | 7.59 s | 7.34 s | 8.17 s | 3 |  |
| Speed of building it, as a share of that of the filter on `level` | at least 0.5 | 0.912 | 1.10 | 0.907 | 3 | yes |
| A filter that the index on `level` answers, a value of it, for each GB | under 100 ms | 41.9 ms | 41.8 ms | 42.1 ms | 3 | yes |
| Peak memory while the index on `level` is built | under 300 MB | 35.9 MB | 29.8 MB | 36.7 MB | 3 | yes |
| What the peak is higher than before it, for each thread, `level` | at most 5 MB | 1.95 MB | 1.90 MB | 2.03 MB | 3 | yes |
| A filter that reads `latency_ms` |  | 7.13 s | 6.56 s | 7.64 s | 3 |  |
| Building the index on `latency_ms` |  | 7.80 s | 7.58 s | 9.83 s | 3 |  |
| Speed of building it, as a share of that of the filter on `latency_ms` | at least 0.5 | 0.865 | 0.913 | 0.777 | 3 | yes |
| A filter that the index on `latency_ms` answers, a range of numbers, for each GB | under 100 ms | 52.2 ms | 52.0 ms | 62.3 ms | 3 | yes |
| Peak memory while the index on `latency_ms` is built | under 300 MB | 37.0 MB | 30.2 MB | 37.6 MB | 3 | yes |
| What the peak is higher than before it, for each thread, `latency_ms` | at most 5 MB | 2.04 MB | 2.03 MB | 2.12 MB | 3 | yes |
| A filter that reads `ts` |  | 7.33 s | 7.08 s | 7.49 s | 3 |  |
| Building the index on `ts` |  | 10.7 s | 10.7 s | 11.4 s | 3 |  |
| Speed of building it, as a share of that of the filter on `ts` | at least 0.5 | 0.688 | 0.699 | 0.620 | 3 | yes |
| A filter that the index on `ts` answers, a range of dates, for each GB | under 100 ms | 31.5 ms | 31.4 ms | 31.6 ms | 3 | yes |
| A filter that the index on `ts` answers, a text in it, for each GB | under 300 ms | 196 ms | 180 ms | 196 ms | 3 | yes |
| Peak memory while the index on `ts` is built | under 300 MB | 36.1 MB | 31.2 MB | 36.3 MB | 3 | yes |
| What the peak is higher than before it, for each thread, `ts` | at most 5 MB | 2.61 MB | 2.49 MB | 2.70 MB | 3 | yes |
| Opening a session with a file of 10.000 GB, from the start of the program to the first window, out of memory | under 200 ms | 36.2 ms | 27.3 ms | 52.0 ms | 10 | yes |
| Opening a session with a file of 10.000 GB, from the start of the program to the first window, in memory | under 200 ms | 44.0 ms | 22.4 ms | 51.3 ms | 10 | yes |
| A filter over 1.005 GB of lines of 4 to 8 MiB, for each thread, ten in a row |  | 456 MB/s | 528 MB/s | 375 MB/s | 10 |  |
| Peak memory during each of them, lines of 4 to 8 MiB | under 300 MB | 56.5 MB | 55.6 MB | 57.1 MB | 10 | yes |
| A filter over 1.038 GB of lines of 15 to 60 MiB, for each thread, ten in a row |  | 193 MB/s | 214 MB/s | 179 MB/s | 10 |  |
| Peak memory during each of them, lines of 15 to 60 MiB | under 300 MB | 143 MB | 140 MB | 144 MB | 10 | yes |
| Peak memory while ten filters replace each other, lines of 4 to 8 MiB | under 300 MB | 57.5 MB | 57.0 MB | 58.3 MB | 10 | yes |
| Peak memory while ten filters replace each other, lines of 15 to 60 MiB | under 300 MB | 145 MB | 140 MB | 145 MB | 10 | yes |
| An export of 1.001 GB with a query whose outputs are as large as the records, 2.5 MiB each |  | 2586 ms | 2307 ms | 2726 ms | 3 |  |
| Peak memory during that export | under 300 MB | 45.2 MB | 44.9 MB | 48.2 MB | 3 | yes |
| An export of 1.001 GB with a query whose outputs are as large as the records, 2.5 MiB each, normal build with the allocator of the system |  | 1834 ms | 1808 ms | 2179 ms | 3 |  |
| Peak memory during that export, normal build with the allocator of the system | under 300 MB | 66.5 MB | 66.2 MB | 66.6 MB | 3 | yes |
| The filter on a pattern and lower(), both builds in turns, this build |  | 305 MB/s | 310 MB/s | 265 MB/s | 3 |  |
| The filter on a pattern and lower(), both builds in turns, normal build with the allocator of the system |  | 290 MB/s | 317 MB/s | 288 MB/s | 3 |  |

Made by `cargo xtask measure --size 10GB --runs 3`. A target is met when every run meets it.

- The files lie on this kind of disk: a virtual one.
- Times are those of the protocol, taken by a client on the same machine: from sending a request to the last byte of the answer.
- "In memory": the file was read once before, and the program then read less than 1 in 100 of it from the disk. "Out of memory": the system was asked to forget the file, and the program then read it from the disk. Both are seen from what the system counts for the program. The host of a virtual machine can still have the file.
- A filter pass has 3 threads here, all cores but one. Each run has a constant of its own, so none is answered from memory. Every record was tested.
- Peak memory is `VmHWM`, set back before each run. It holds the parts of the program file that are in use, not the files that it reads.
- The shipped Linux program has the allocator mimalloc; the normal build has that of the system, here the C library.
- The row "its list opened at once" was held against the goal for a document when this table was made. That goal is for one core, and two threads read there, so its goal was taken out on 2026-12-29; the numbers are as they were taken.
