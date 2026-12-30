# Where the targets stand

- Day: 2026-12-30
- Commit: 5bb31b6cdbd2
- Machine: Intel(R) Xeon(R) Processor @ 2.30GHz, cores: 4, memory: 15.7 GiB, system: linux 6.18.44 x86_64
- Build: shipped (static Linux program)

| What | Goal | Middle | Best | Worst | Runs | Met |
|---|---|---|---|---|---|---|
| `file.open` to the first window, out of memory | under 100 ms | 6.36 ms | 5.51 ms | 11.6 ms | 10 | yes |
| `file.open` to the first window, in memory | under 100 ms | 10.9 ms | 7.41 ms | 15.3 ms | 10 | yes |
| A jump, out of memory, the index done | under 200 ms | 2.27 ms | 1.75 ms | 3.21 ms | 200 | yes |
| A jump, in memory, the index done | under 200 ms | 1.57 ms | 1.43 ms | 2.40 ms | 200 | yes |
| A jump while the index runs, out of memory | under 200 ms | 2.70 ms | 1.79 ms | 4.38 ms | 200 | yes |
| A jump while a count runs, in memory | under 200 ms | 1.99 ms | 1.45 ms | 7.52 ms | 200 | yes |
| The next 200 records while scrolling, in memory | within 30 ms | 1.50 ms | 1.36 ms | 2.24 ms | 200 | yes |
| The next 200 records while a count runs, in memory | within 30 ms | 1.96 ms | 1.36 ms | 5.49 ms | 200 | yes |
| Indexing JSONL of 10.000 GB, out of memory | at least 1 GB/s | 1.66 GB/s | 1.74 GB/s | 1.65 GB/s | 3 | yes |
| Indexing JSONL of 10.000 GB, in memory | at least 1 GB/s | 14.6 GB/s | 14.8 GB/s | 12.6 GB/s | 3 | yes |
| Indexing a document of 3.000 GB, in memory | at least 0.5 GB/s | 0.903 GB/s | 0.927 GB/s | 0.896 GB/s | 3 | yes |
| Indexing a document of 3.000 GB, in memory, its list opened at once, until that is ready |  | 0.864 GB/s | 0.870 GB/s | 0.799 GB/s | 3 |  |
| A filter on two fields, for each thread of the pass | at least 300 MB/s | 388 MB/s | 397 MB/s | 385 MB/s | 3 | yes |
| Peak memory during that filter on two fields, file of 10.000 GB | under 300 MB | 33.1 MB | 26.5 MB | 36.5 MB | 3 | yes |
| A filter on all 16 fields, for each thread of the pass |  | 144 MB/s | 148 MB/s | 134 MB/s | 3 |  |
| Peak memory during that filter on all 16 fields, file of 10.000 GB | under 300 MB | 29.8 MB | 24.5 MB | 35.4 MB | 3 | yes |
| A filter on a pattern and lower(), for each thread of the pass |  | 297 MB/s | 350 MB/s | 289 MB/s | 3 |  |
| Peak memory during that filter on a pattern and lower(), file of 10.000 GB | under 300 MB | 26.0 MB | 23.2 MB | 29.5 MB | 3 | yes |
| A filter that reads `level` |  | 7.84 s | 6.51 s | 8.56 s | 3 |  |
| Building the index on `level` |  | 8.60 s | 7.71 s | 8.61 s | 3 |  |
| Speed of building it, as a share of that of the filter on `level` | at least 0.5 | 0.910 | 0.995 | 0.845 | 3 | yes |
| A filter that the index on `level` answers, a value of it, for each GB | under 100 ms | 41.9 ms | 41.9 ms | 41.9 ms | 3 | yes |
| Peak memory while the index on `level` is built | under 300 MB | 36.3 MB | 30.6 MB | 37.6 MB | 3 | yes |
| What the peak is higher than before it, for each thread, `level` | at most 5 MB | 1.98 MB | 1.96 MB | 2.14 MB | 3 | yes |
| A filter that reads `latency_ms` |  | 8.45 s | 7.28 s | 8.76 s | 3 |  |
| Building the index on `latency_ms` |  | 7.96 s | 7.49 s | 8.60 s | 3 |  |
| Speed of building it, as a share of that of the filter on `latency_ms` | at least 0.5 | 0.983 | 1.10 | 0.971 | 3 | yes |
| A filter that the index on `latency_ms` answers, a range of numbers, for each GB | under 100 ms | 52.6 ms | 52.0 ms | 57.1 ms | 3 | yes |
| Peak memory while the index on `latency_ms` is built | under 300 MB | 36.3 MB | 30.7 MB | 37.9 MB | 3 | yes |
| What the peak is higher than before it, for each thread, `latency_ms` | at most 5 MB | 2.10 MB | 2.07 MB | 2.18 MB | 3 | yes |
| A filter that reads `ts` |  | 8.14 s | 8.00 s | 8.39 s | 3 |  |
| Building the index on `ts` |  | 11.6 s | 11.6 s | 11.8 s | 3 |  |
| Speed of building it, as a share of that of the filter on `ts` | at least 0.5 | 0.701 | 0.722 | 0.675 | 3 | yes |
| A filter that the index on `ts` answers, a range of dates, for each GB | under 100 ms | 31.8 ms | 31.6 ms | 32.0 ms | 3 | yes |
| A filter that the index on `ts` answers, a text in it, for each GB | under 300 ms | 165 ms | 154 ms | 175 ms | 3 | yes |
| Peak memory while the index on `ts` is built | under 300 MB | 36.9 MB | 32.0 MB | 37.3 MB | 3 | yes |
| What the peak is higher than before it, for each thread, `ts` | at most 5 MB | 2.60 MB | 2.55 MB | 2.71 MB | 3 | yes |
| Opening a session with a file of 10.000 GB, from the start of the program to the first window, out of memory | under 200 ms | 30.8 ms | 25.1 ms | 44.4 ms | 10 | yes |
| Opening a session with a file of 10.000 GB, from the start of the program to the first window, in memory | under 200 ms | 31.9 ms | 19.0 ms | 45.7 ms | 10 | yes |
| A filter over 1.005 GB of lines of 4 to 8 MiB, for each thread, ten in a row |  | 530 MB/s | 635 MB/s | 492 MB/s | 10 |  |
| Peak memory during each of them, lines of 4 to 8 MiB | under 300 MB | 57.0 MB | 56.0 MB | 57.8 MB | 10 | yes |
| A filter over 1.038 GB of lines of 15 to 60 MiB, for each thread, ten in a row |  | 251 MB/s | 263 MB/s | 233 MB/s | 10 |  |
| Peak memory during each of them, lines of 15 to 60 MiB | under 300 MB | 144 MB | 140 MB | 144 MB | 10 | yes |
| Peak memory while ten filters replace each other, lines of 4 to 8 MiB | under 300 MB | 58.7 MB | 57.6 MB | 58.9 MB | 10 | yes |
| Peak memory while ten filters replace each other, lines of 15 to 60 MiB | under 300 MB | 145 MB | 141 MB | 146 MB | 10 | yes |
| An export of 1.001 GB with a query whose outputs are as large as the records, 2.5 MiB each |  | 2273 ms | 2213 ms | 2305 ms | 3 |  |
| Peak memory during that export | under 300 MB | 45.8 MB | 45.8 MB | 47.5 MB | 3 | yes |
| An export of 1.001 GB with a query whose outputs are as large as the records, 2.5 MiB each, normal build with the allocator of the system |  | 1724 ms | 1642 ms | 1882 ms | 3 |  |
| Peak memory during that export, normal build with the allocator of the system | under 300 MB | 70.6 MB | 70.2 MB | 74.9 MB | 3 | yes |
| The filter on a pattern and lower(), both builds in turns, this build |  | 296 MB/s | 332 MB/s | 284 MB/s | 3 |  |
| The filter on a pattern and lower(), both builds in turns, normal build with the allocator of the system |  | 352 MB/s | 362 MB/s | 302 MB/s | 3 |  |
| `cp` of the file and a flush, before the save of one changed value in 10.000 GB |  | 9.93 s | 9.70 s | 10.2 s | 3 |  |
| Save of one changed value in 10.000 GB |  | 10.9 s | 10.7 s | 11.0 s | 3 |  |
| The same, as a share of that `cp`: one changed value in 10.000 GB | at most 2 | 1.10 | 1.05 | 1.14 | 3 | yes |
| Peak memory during the save of one changed value in 10.000 GB | under 300 MB | 22.3 MB | 22.0 MB | 22.4 MB | 3 | yes |
| A bulk change on 1001914 records, added: the answer | within 1 s | 6.41 ms | 5.66 ms | 6.66 ms | 3 | yes |
| A bulk change on 1001914 records, undone: the answer | within 1 s | 0.308 ms | 0.244 ms | 0.418 ms | 3 | yes |
| A bulk change on 1001914 records, done again: the answer | within 1 s | 0.270 ms | 0.198 ms | 0.428 ms | 3 | yes |
| The count of its filter after each of these, until it is complete |  | 2.97 s | 1.13 s | 3.23 s | 9 |  |
| The next 200 records while scrolling, with that change pending, in memory | within 30 ms | 1.68 ms | 1.49 ms | 4.23 ms | 200 | yes |
| A jump, with that change pending, in memory | under 200 ms | 1.63 ms | 1.44 ms | 1.92 ms | 200 | yes |
| A jump while the count after it runs, with that change pending, in memory | under 200 ms | 1.87 ms | 1.63 ms | 11.6 ms | 200 | yes |
| Peak memory during all of that | under 300 MB | 42.0 MB | 42.0 MB | 42.0 MB | 1 | yes |
| What it holds more for each record of the change, one pending |  | 5.60 B | 4.99 B | 6.23 B | 3 |  |
| `cp` of the file and a flush, before the save of a change in 1001914 records of 10.000 GB |  | 10.7 s | 10.5 s | 11.0 s | 3 |  |
| Save of a change in 1001914 records of 10.000 GB |  | 10.3 s | 9.90 s | 10.4 s | 3 |  |
| The same, as a share of that `cp`: a change in 1001914 records of 10.000 GB | at most 3 | 0.936 | 0.924 | 0.994 | 3 | yes |
| Peak memory during the save of a change in 1001914 records of 10.000 GB | under 300 MB | 40.6 MB | 40.6 MB | 40.7 MB | 3 | yes |

Made by `cargo xtask measure --size 10GB --runs 3`. A target is met when every run meets it.

- The files lie on this kind of disk: a virtual one.
- Times are those of the protocol, taken by a client on the same machine: from sending a request to the last byte of the answer.
- "In memory": the file was read once before, and the program then read less than 1 in 100 of it from the disk. "Out of memory": the system was asked to forget the file, and the program then read it from the disk. Both are seen from what the system counts for the program. The host of a virtual machine can still have the file.
- A filter pass has 3 threads here, all cores but one. Each run has a constant of its own, so none is answered from memory. Every record was tested.
- Peak memory is `VmHWM`, set back before each run. It holds the parts of the program file that are in use, not the files that it reads.
- The shipped Linux program has the allocator mimalloc; the normal build has that of the system, here the C library.
- A save, and the copy with `cp` just before it, read the file from the disk, and both end when all is on the disk. Each share is that of such a pair.
- The row "A jump while a count runs" was taken in a second run, just after the others, with `--only 'jump while counting'`. In the first run its file had not stayed in memory as a whole, so the command refused the row.
- The rows from "A bulk change on 1001914 records, added" to "What it holds more for each record of the change" were taken again on commit b3e694abe44f, with `--only 'bulk change'`. Before that, a change of each run stayed pending, so the memory was that of three.
