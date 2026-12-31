# Where the targets stand

- Day: 2026-12-31
- Commit: 86dd1ffe5bf7
- Machine: Intel(R) Xeon(R) Processor @ 2.30GHz, cores: 4, memory: 15.7 GiB, system: linux 6.18.44 x86_64
- Build: shipped (static Linux program)

| What | Goal | Middle | Best | Worst | Runs | Met |
|---|---|---|---|---|---|---|
| `file.open` to the first window, out of memory | under 100 ms | 4.47 ms | 4.03 ms | 7.41 ms | 10 | yes |
| `file.open` to the first window, in memory | under 100 ms | 11.7 ms | 3.74 ms | 19.3 ms | 10 | yes |
| A jump, out of memory, the index done | under 200 ms | 1.71 ms | 1.41 ms | 5.56 ms | 200 | yes |
| A jump, in memory, the index done | under 200 ms | 1.44 ms | 1.34 ms | 2.26 ms | 200 | yes |
| A jump while the index runs, out of memory | under 200 ms | 2.28 ms | 1.58 ms | 3.66 ms | 200 | yes |
| A jump while a count runs, in memory | under 200 ms | 1.38 ms | 1.28 ms | 5.29 ms | 200 | yes |
| The next 200 records while scrolling, in memory | within 30 ms | 1.38 ms | 1.30 ms | 2.01 ms | 200 | yes |
| The next 200 records while a count runs, in memory | within 30 ms | 1.41 ms | 1.33 ms | 5.80 ms | 200 | yes |
| Indexing JSONL of 10.000 GB, out of memory | at least 1 GB/s | 2.00 GB/s | 2.01 GB/s | 1.97 GB/s | 3 | yes |
| Indexing JSONL of 10.000 GB, in memory | at least 1 GB/s | 18.3 GB/s | 20.2 GB/s | 17.7 GB/s | 3 | yes |
| Indexing a document of 3.000 GB, in memory | at least 0.5 GB/s | 1.05 GB/s | 1.05 GB/s | 1.02 GB/s | 3 | yes |
| Indexing a document of 3.000 GB, in memory, its list opened at once, until that is ready |  | 1.05 GB/s | 1.05 GB/s | 1.03 GB/s | 3 |  |
| A filter on two fields, for each thread of the pass | at least 300 MB/s | 547 MB/s | 552 MB/s | 538 MB/s | 3 | yes |
| Peak memory during that filter on two fields, file of 10.000 GB | under 300 MB | 33.3 MB | 26.8 MB | 37.1 MB | 3 | yes |
| A filter on all 16 fields, for each thread of the pass |  | 213 MB/s | 215 MB/s | 211 MB/s | 3 |  |
| Peak memory during that filter on all 16 fields, file of 10.000 GB | under 300 MB | 30.2 MB | 24.9 MB | 35.5 MB | 3 | yes |
| A filter on a pattern and lower(), for each thread of the pass |  | 446 MB/s | 446 MB/s | 443 MB/s | 3 |  |
| Peak memory during that filter on a pattern and lower(), file of 10.000 GB | under 300 MB | 27.3 MB | 23.7 MB | 30.3 MB | 3 | yes |
| A filter that reads `level` |  | 5.53 s | 5.53 s | 5.58 s | 3 |  |
| Building the index on `level` |  | 5.85 s | 5.84 s | 5.85 s | 3 |  |
| Speed of building it, as a share of that of the filter on `level` | at least 0.5 | 0.946 | 0.956 | 0.946 | 3 | yes |
| A filter that the index on `level` answers, a value of it, for each GB | under 100 ms | 36.5 ms | 36.5 ms | 36.6 ms | 3 | yes |
| Peak memory while the index on `level` is built | under 300 MB | 36.6 MB | 29.8 MB | 36.9 MB | 3 | yes |
| What the peak is higher than before it, for each thread, `level` | at most 5 MB | 1.90 MB | 1.79 MB | 2.09 MB | 3 | yes |
| A filter that reads `latency_ms` |  | 5.73 s | 5.68 s | 5.74 s | 3 |  |
| Building the index on `latency_ms` |  | 6.04 s | 5.97 s | 6.16 s | 3 |  |
| Speed of building it, as a share of that of the filter on `latency_ms` | at least 0.5 | 0.949 | 0.951 | 0.931 | 3 | yes |
| A filter that the index on `latency_ms` answers, a range of numbers, for each GB | under 100 ms | 46.6 ms | 46.5 ms | 46.8 ms | 3 | yes |
| Peak memory while the index on `latency_ms` is built | under 300 MB | 37.6 MB | 30.6 MB | 38.1 MB | 3 | yes |
| What the peak is higher than before it, for each thread, `latency_ms` | at most 5 MB | 1.97 MB | 1.86 MB | 2.33 MB | 3 | yes |
| A filter that reads `ts` |  | 5.74 s | 5.69 s | 5.78 s | 3 |  |
| Building the index on `ts` |  | 8.67 s | 8.51 s | 8.72 s | 3 |  |
| Speed of building it, as a share of that of the filter on `ts` | at least 0.5 | 0.663 | 0.668 | 0.662 | 3 | yes |
| A filter that the index on `ts` answers, a range of dates, for each GB | under 100 ms | 26.3 ms | 26.2 ms | 26.7 ms | 3 | yes |
| A filter that the index on `ts` answers, a text in it, for each GB | under 300 ms | 139 ms | 138 ms | 139 ms | 3 | yes |
| Peak memory while the index on `ts` is built | under 300 MB | 37.0 MB | 32.5 MB | 38.1 MB | 3 | yes |
| What the peak is higher than before it, for each thread, `ts` | at most 5 MB | 2.57 MB | 2.37 MB | 2.72 MB | 3 | yes |
| Opening a session with a file of 10.000 GB, from the start of the program to the first window, out of memory | under 200 ms | 24.3 ms | 15.0 ms | 28.6 ms | 10 | yes |
| Opening a session with a file of 10.000 GB, from the start of the program to the first window, in memory | under 200 ms | 25.5 ms | 15.2 ms | 50.5 ms | 10 | yes |
| A filter over 1.005 GB of lines of 4 to 8 MiB, for each thread, ten in a row |  | 708 MB/s | 714 MB/s | 641 MB/s | 10 |  |
| Peak memory during each of them, lines of 4 to 8 MiB | under 300 MB | 57.7 MB | 56.7 MB | 57.7 MB | 10 | yes |
| A filter over 1.038 GB of lines of 15 to 60 MiB, for each thread, ten in a row |  | 297 MB/s | 304 MB/s | 283 MB/s | 10 |  |
| Peak memory during each of them, lines of 15 to 60 MiB | under 300 MB | 145 MB | 140 MB | 145 MB | 10 | yes |
| Peak memory while ten filters replace each other, lines of 4 to 8 MiB | under 300 MB | 58.3 MB | 57.8 MB | 58.5 MB | 10 | yes |
| Peak memory while ten filters replace each other, lines of 15 to 60 MiB | under 300 MB | 145 MB | 141 MB | 146 MB | 10 | yes |
| An export of 1.001 GB with a query whose outputs are as large as the records, 2.5 MiB each |  | 1720 ms | 1625 ms | 1822 ms | 3 |  |
| Peak memory during that export | under 300 MB | 46.3 MB | 45.7 MB | 50.3 MB | 3 | yes |
| An export of 1.001 GB with a query whose outputs are as large as the records, 2.5 MiB each, normal build with the allocator of the system |  | 1380 ms | 1374 ms | 1381 ms | 3 |  |
| Peak memory during that export, normal build with the allocator of the system | under 300 MB | 68.6 MB | 64.3 MB | 71.3 MB | 3 | yes |
| The filter on a pattern and lower(), both builds in turns, this build |  | 436 MB/s | 440 MB/s | 434 MB/s | 3 |  |
| The filter on a pattern and lower(), both builds in turns, normal build with the allocator of the system |  | 443 MB/s | 446 MB/s | 443 MB/s | 3 |  |
| `cp` of the file and a flush, before the save of one changed value in 10.000 GB |  | 10.9 s | 10.1 s | 11.0 s | 3 |  |
| Save of one changed value in 10.000 GB |  | 9.57 s | 9.41 s | 10.5 s | 3 |  |
| The same, as a share of that `cp`: one changed value in 10.000 GB | at most 2 | 0.946 | 0.855 | 0.958 | 3 | yes |
| Peak memory during the save of one changed value in 10.000 GB | under 300 MB | 22.8 MB | 22.7 MB | 22.9 MB | 3 | yes |
| A bulk change on 1001914 records, added: the answer | within 1 s | 6.01 ms | 5.74 ms | 6.13 ms | 3 | yes |
| A bulk change on 1001914 records, undone: the answer | within 1 s | 0.223 ms | 0.194 ms | 0.225 ms | 3 | yes |
| A bulk change on 1001914 records, done again: the answer | within 1 s | 0.256 ms | 0.162 ms | 0.425 ms | 3 | yes |
| The count of its filter after each of these, until it is complete |  | 2.71 s | 1.03 s | 2.82 s | 9 |  |
| The next 200 records while scrolling, with that change pending, in memory | within 30 ms | 1.53 ms | 1.39 ms | 2.14 ms | 200 | yes |
| A jump, with that change pending, in memory | under 200 ms | 1.49 ms | 1.38 ms | 2.01 ms | 200 | yes |
| A jump while the count after it runs, with that change pending, in memory | under 200 ms | 1.76 ms | 1.51 ms | 10.5 ms | 200 | yes |
| Peak memory during all of that | under 300 MB | 42.4 MB | 42.4 MB | 42.4 MB | 1 | yes |
| What it holds more for each record of the change, one pending |  | 6.11 B | 5.34 B | 6.48 B | 3 |  |
| `cp` of the file and a flush, before the save of a change in 1001914 records of 10.000 GB |  | 10.7 s | 9.73 s | 11.1 s | 3 |  |
| Save of a change in 1001914 records of 10.000 GB |  | 8.73 s | 8.52 s | 9.17 s | 3 |  |
| The same, as a share of that `cp`: a change in 1001914 records of 10.000 GB | at most 3 | 0.824 | 0.798 | 0.897 | 3 | yes |
| Peak memory during the save of a change in 1001914 records of 10.000 GB | under 300 MB | 41.2 MB | 40.8 MB | 44.0 MB | 3 | yes |

Made by `cargo xtask measure --size 10GB --runs 3`. A target is met when every run meets it.

- The files lie on this kind of disk: a virtual one.
- Times are those of the protocol, taken by a client on the same machine: from sending a request to the last byte of the answer.
- "In memory": the file was read once before, and the program then read less than 1 in 100 of it from the disk. "Out of memory": the system was asked to forget the file, and the program then read it from the disk. Both are seen from what the system counts for the program. The host of a virtual machine can still have the file.
- A filter pass has 3 threads here, all cores but one. Each run has a constant of its own, so none is answered from memory. Every record was tested.
- Peak memory is `VmHWM`, set back before each run. It holds the parts of the program file that are in use, not the files that it reads.
- The shipped Linux program has the allocator mimalloc; the normal build has that of the system, here the C library.
- A save, and the copy with `cp` just before it, read the file from the disk, and both end when all is on the disk. Each share is that of such a pair.
- The rows "`file.open` to the first window, in memory" and "Indexing JSONL of 10.000 GB, in memory" were taken in a second run on the same commit, with `--only`. In the first run their file had not stayed in memory as a whole, so the command refused them.
- What a pending change of a million records holds grows with the number of reading threads. The test `a_million_records_change_at_once` took 19, 39, 88 and 140 MiB more with 2, 4, 8 and 12 cores. The cores were pretended on a machine with 4, with `sched_getaffinity`.
- Since this commit the program has changed in two places, which no row here measures. The new part of a file that grows is saved in its index also when a filter has read it first (`Job::start_index`). And folders are watched in another way (`files/watch.rs` and `vendor/notify`): only once the files of the start are open, again when the system has refused one, and on macOS the open files are also asked for their size and time once a second. Everything else that changed below `crates/` are tests, and what is said about files that find no handle at the start.

## A file of 100 GB, by hand

- Day: 2026-12-31
- Commit: 86dd1ffe5bf7
- Machine and build: as above
- File: 100,000,030,720 bytes, ten copies that share their blocks, as [README.md](README.md) says. Out of memory at the start

| Step, in a real page in Chromium | Seen | Time | Peak |
|---|---|---|---|
| Open, until the first records are there | the index at 1% | 0.2 s | 18.8 MB |
| Jump to 50% and to 90% while the index runs | the index at 5% | 0.7 s | 19.9 MB |
| From there until the index is ready | 295,330,870 records | 25.0 s | 33.9 MB |
| The filter `level == "error" and latency_ms > 500`, counted to the end | 6,280,170 matches | 34.3 s | 67.9 MB |

The goal is under 300 MB while filtering: **met**, the highest `VmHWM` is 67.9 MB. It was one run. The records are ten times those of the file of 10 GB, 29,533,087.

## The export with three fields, by hand

- Day: 2026-12-31
- Commit: 86dd1ffe5bf7
- Machine and build: as above
- File: 10,000,003,072 bytes, 29,533,087 records, 14,823 of them broken. Out of memory before each export

`bigjson export` wrote all records, and then `$.map(r => ({time: r.ts, who: r.user.id, level: r.level}))`, in turns. Each time is until all is on the disk.

| What | Goal | Middle | Best | Worst | Runs | Met |
|---|---|---|---|---|---|---|
| Export without a query, 10.0 GB written |  | 15.9 s | 15.9 s | 16.2 s | 3 |  |
| Export with three fields, 2.82 GB written |  | 14.0 s | 13.9 s | 14.1 s | 3 |  |
| The time with three fields, as a share of that without a query | at most 1.5 | 0.873 | 0.864 | 0.889 | 3 | yes |
| Peak memory without a query | under 300 MB | 13.4 MB | 13.4 MB | 13.6 MB | 3 | yes |
| Peak memory with three fields | under 300 MB | 20.7 MB | 19.3 MB | 25.5 MB | 3 | yes |

Each share is that of a pair.
