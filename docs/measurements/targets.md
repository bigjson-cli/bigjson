# Where the targets stand

- Day: 2026-12-27
- Commit: 4a7c1c4b83ea
- Machine: Intel(R) Xeon(R) Processor @ 2.10GHz, cores: 4, memory: 15.7 GiB, system: linux 6.18.44 x86_64
- Build: shipped (static Linux program)

| What | Goal | Middle | Best | Worst | Runs | Met |
|---|---|---|---|---|---|---|
| `file.open` to the first window, out of memory | under 100 ms | 9.46 ms | 7.48 ms | 17.5 ms | 10 | yes |
| `file.open` to the first window, in memory | under 100 ms | 7.84 ms | 4.85 ms | 17.3 ms | 10 | yes |
| A jump, out of memory, the index done | under 200 ms | 3.61 ms | 2.69 ms | 6.27 ms | 200 | yes |
| A jump, in memory, the index done | under 200 ms | 2.46 ms | 2.13 ms | 3.30 ms | 200 | yes |
| A jump while the index runs, out of memory | under 200 ms | 3.36 ms | 2.13 ms | 5.39 ms | 200 | yes |
| A jump while a count runs, in memory | under 200 ms | 2.22 ms | 1.87 ms | 8.93 ms | 200 | yes |
| The next 200 records while scrolling, in memory | within 30 ms | 2.62 ms | 2.18 ms | 3.24 ms | 200 | yes |
| The next 200 records while a count runs, in memory | within 30 ms | 2.16 ms | 1.80 ms | 6.44 ms | 200 | yes |
| Indexing JSONL of 10.000 GB, out of memory | at least 1 GB/s | 1.92 GB/s | 1.98 GB/s | 1.90 GB/s | 3 | yes |
| Indexing JSONL of 10.000 GB, in memory | at least 1 GB/s | 14.3 GB/s | 15.3 GB/s | 13.9 GB/s | 3 | yes |
| Indexing a document of 3.000 GB, in memory | at least 1 GB/s | 0.305 GB/s | 0.309 GB/s | 0.285 GB/s | 3 | **no** |
| Indexing a document of 3.000 GB, in memory, its list opened at once, until that is ready | at least 1 GB/s | 0.307 GB/s | 0.314 GB/s | 0.301 GB/s | 3 | **no** |
| A filter on two fields, for each thread of the pass | at least 300 MB/s | 340 MB/s | 359 MB/s | 325 MB/s | 3 | yes |
| Peak memory during that filter on two fields, file of 10.000 GB | under 300 MB | 31.1 MB | 25.6 MB | 34.7 MB | 3 | yes |
| A filter on all 16 fields, for each thread of the pass |  | 132 MB/s | 133 MB/s | 111 MB/s | 3 |  |
| Peak memory during that filter on all 16 fields, file of 10.000 GB | under 300 MB | 28.6 MB | 23.3 MB | 33.5 MB | 3 | yes |
| A filter on a pattern and lower(), for each thread of the pass |  | 289 MB/s | 304 MB/s | 286 MB/s | 3 |  |
| Peak memory during that filter on a pattern and lower(), file of 10.000 GB | under 300 MB | 24.6 MB | 21.8 MB | 27.7 MB | 3 | yes |
| A filter that reads `level` |  | 8.40 s | 8.10 s | 8.45 s | 3 |  |
| Building the index on `level` |  | 8.44 s | 8.29 s | 8.82 s | 3 |  |
| Speed of building it, as a share of that of the filter on `level` | at least 0.5 | 0.995 | 1.02 | 0.918 | 3 | yes |
| A filter that the index on `level` answers, a value of it, for each GB | under 100 ms | 41.9 ms | 41.7 ms | 47.2 ms | 3 | yes |
| Peak memory while the index on `level` is built | under 300 MB | 33.6 MB | 28.6 MB | 34.5 MB | 3 | yes |
| What the peak is higher than before it, for each thread, `level` | at most 5 MB | 1.99 MB | 1.97 MB | 1.99 MB | 3 | yes |
| A filter that reads `latency_ms` |  | 9.06 s | 8.62 s | 9.53 s | 3 |  |
| Building the index on `latency_ms` |  | 9.02 s | 8.79 s | 9.79 s | 3 |  |
| Speed of building it, as a share of that of the filter on `latency_ms` | at least 0.5 | 0.973 | 1.03 | 0.956 | 3 | yes |
| A filter that the index on `latency_ms` answers, a range of numbers, for each GB | under 100 ms | 57.1 ms | 57.0 ms | 62.4 ms | 3 | yes |
| Peak memory while the index on `latency_ms` is built | under 300 MB | 34.6 MB | 28.8 MB | 35.2 MB | 3 | yes |
| What the peak is higher than before it, for each thread, `latency_ms` | at most 5 MB | 2.00 MB | 2.00 MB | 2.10 MB | 3 | yes |
| A filter that reads `ts` |  | 10.7 s | 8.72 s | 11.9 s | 3 |  |
| Building the index on `ts` |  | 13.1 s | 12.5 s | 13.4 s | 3 |  |
| Speed of building it, as a share of that of the filter on `ts` | at least 0.5 | 0.801 | 0.956 | 0.668 | 3 | yes |
| A filter that the index on `ts` answers, a range of dates, for each GB | under 100 ms | 32.1 ms | 31.6 ms | 32.3 ms | 3 | yes |
| A filter that the index on `ts` answers, a text in it, for each GB | under 100 ms | 236 ms | 231 ms | 241 ms | 3 | **no** |
| Peak memory while the index on `ts` is built | under 300 MB | 33.9 MB | 30.3 MB | 34.5 MB | 3 | yes |
| What the peak is higher than before it, for each thread, `ts` | at most 5 MB | 2.51 MB | 2.43 MB | 2.58 MB | 3 | yes |
| Opening a session with a file of 10.000 GB, from the start of the program to the first window, out of memory | under 200 ms | 36.8 ms | 27.1 ms | 50.3 ms | 10 | yes |
| Opening a session with a file of 10.000 GB, from the start of the program to the first window, in memory | under 200 ms | 35.6 ms | 28.6 ms | 47.2 ms | 10 | yes |
| A filter over 1.005 GB of lines of 4 to 8 MiB, for each thread, ten in a row |  | 528 MB/s | 532 MB/s | 489 MB/s | 10 |  |
| Peak memory during each of them, lines of 4 to 8 MiB | under 300 MB | 55.7 MB | 54.7 MB | 55.8 MB | 10 | yes |
| A filter over 1.038 GB of lines of 15 to 60 MiB, for each thread, ten in a row |  | 167 MB/s | 182 MB/s | 159 MB/s | 10 |  |
| Peak memory during each of them, lines of 15 to 60 MiB | under 300 MB | 142 MB | 138 MB | 143 MB | 10 | yes |
| Peak memory while ten filters replace each other, lines of 4 to 8 MiB | under 300 MB | 56.3 MB | 56.2 MB | 57.4 MB | 10 | yes |
| Peak memory while ten filters replace each other, lines of 15 to 60 MiB | under 300 MB | 143 MB | 142 MB | 144 MB | 10 | yes |
| An export of 1.001 GB with a query whose outputs are as large as the records, 2.5 MiB each |  | 2401 ms | 2265 ms | 2500 ms | 3 |  |
| Peak memory during that export | under 300 MB | 44.8 MB | 43.8 MB | 44.9 MB | 3 | yes |
| An export of 1.001 GB with a query whose outputs are as large as the records, 2.5 MiB each, normal build with the allocator of the system |  | 1917 ms | 1900 ms | 2014 ms | 3 |  |
| Peak memory during that export, normal build with the allocator of the system | under 300 MB | 66.7 MB | 63.9 MB | 67.7 MB | 3 | yes |
| The filter on a pattern and lower(), both builds in turns, this build |  | 279 MB/s | 283 MB/s | 226 MB/s | 3 |  |
| The filter on a pattern and lower(), both builds in turns, normal build with the allocator of the system |  | 296 MB/s | 318 MB/s | 258 MB/s | 3 |  |

Made by `cargo xtask measure --size 10GB --runs 3`. A target is met when every run meets it.

- The files lie on this kind of disk: a virtual one.
- Times are those of the protocol, taken by a client on the same machine: from sending a request to the last byte of the answer.
- "In memory": the file was read once before, and the program then read less than 1 in 100 of it from the disk. "Out of memory": the system was asked to forget the file, and the program then read it from the disk. Both are seen from what the system counts for the program. The host of a virtual machine can still have the file.
- A filter pass has 3 threads here, all cores but one. Each run has a constant of its own, so none is answered from memory. Every record was tested.
- Peak memory is `VmHWM`, set back before each run. It holds the parts of the program file that are in use, not the files that it reads.
- The shipped Linux program has the allocator mimalloc; the normal build has that of the system, here the C library.
- The three rows "What the peak is higher than before it" were taken again on 2026-12-27, on commit 7a00ecc36df1, by `cargo xtask measure --size 10GB --runs 3 --only 'index in a new program'`. Before, a filter in the same program had raised the starting point, and they were too low.
