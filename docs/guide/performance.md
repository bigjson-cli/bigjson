# Speed and memory

The numbers below were measured, not estimated. They come from [targets.md](../measurements/targets.md) and [large-file.md](../measurements/large-file.md), which have every run. [Open files](files.md) · [limits](limits.md)

## The machine

| | |
|---|---|
| Processor | Intel Xeon at 2.10 GHz, 4 virtual cores |
| Memory | 15.7 GiB |
| System | Linux, a virtual disk |
| Program | the static Linux program, the one that is shipped on Linux |
| Day | 2026-12-29 |

On another machine the numbers differ. An NVMe disk, macOS, Windows and more cores were not measured. Times are those of the protocol: from a request of the page to the last byte of the answer. Drawing in the browser is not counted.

## A file of 10 GB

The test file has 29,533,087 records.

| What | Worst run seen |
|---|---|
| Open the file, to the first records | 15 ms |
| Jump anywhere with the scrollbar | 24 ms, also while the file is not in memory |
| The next 200 records while scrolling | 5 ms, while a count runs |
| Read the whole file to know where records start, in the background | at least 1.5 GB/s from the disk |
| A filter on two fields | 445 MB/s for each core; 3 cores work |
| Highest memory during that filter | 36 MB |
| Open a session with this file, to the first records | 52 ms |
| Count a filter to the end, scrolling all the time | 1,837,165 matches in 9.4 s |
| Export 915,840 matching records (391 MB) | 4.4 s |

## JSON documents

A document is read on one core: 0.84 GB/s or more, on a file of 3 GB.

## Indexes on fields

An index on a field is built about as fast as a filter on it (in 62% to 110% of that speed). A filter that the index answers takes, for each GB of the file, at most 62 ms for a value or a range, and 196 ms for a text in it.

In a run of the large-file job, `latency_ms <= 20`, with about 10 million matches, took 8.5 s without an index and 0.7 s with one. A text search over values that are all different, such as `msg contains "timed out"`, gains little.

## Long records

With records of 15 to 60 MiB, a filter ran at 179 MB/s for each core or more, and the highest memory was 145 MB. The goal is under 300 MB.
