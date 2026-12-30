# Speed and memory

The numbers below were measured, not estimated. They come from [targets.md](../measurements/targets.md) and [large-file.md](../measurements/large-file.md), which have every run. [Open files](files.md) · [limits](limits.md)

## The machine

| | |
|---|---|
| Processor | Intel Xeon at 2.30 GHz, 4 virtual cores |
| Memory | 15.7 GiB |
| System | Linux, a virtual disk |
| Program | the static Linux program |
| Day | 2026-12-30 |

On another machine the numbers differ. An NVMe disk, macOS, Windows and more cores were not measured. Times are those of the protocol: from a request of the page to the last byte of the answer. Drawing in the browser is not counted.

## A file of 10 GB

The test file has 29,533,087 records.

| What | Worst run seen |
|---|---|
| Open the file, to the first records | 15 ms |
| Jump anywhere with the scrollbar | 8 ms; 5 ms when the file is not in memory |
| The next 200 records while scrolling | 8 ms, while a count runs |
| Read the whole file to know where records start, in the background | at least 1.6 GB/s from the disk |
| A filter on two fields | 385 MB/s for each core; 3 cores work |
| Highest memory during that filter | 37 MB |
| Open a session with this file, to the first records | 46 ms |
| Count a filter to the end, scrolling all the time | 1,837,165 matches in 8.4 s |
| Export 915,840 matching records (391 MB) | 3.6 s |

## Saving a file of 10 GB

| What | Seen |
|---|---|
| Save one changed value | 11 s at most, about 1.1 times a copy of the file with `cp` |
| A bulk change on 1,001,914 records, to add or undo it | 7 ms at most |
| Count the filter again after it | 3.2 s at most |
| Save that change | 10.4 s at most |
| Highest memory during the save | 41 MB |

## JSON documents

A document is read on one core: 0.8 GB/s or more, on a file of 3 GB whose list was opened at once.

## Indexes on fields

An index on a field is built about as fast as a filter on it (in 67% to 110% of that speed). A filter that the index answers takes, for each GB of the file, at most 57 ms for a value or a range, and 175 ms for a text in it.

In a run of the large-file job, `latency_ms <= 20`, with about 10 million matches, took 7.8 s without an index and 0.6 s with one. A text search over values that are all different gains nothing: `level == "error" and msg contains "timed out"` took 1.5 s with the index and 1.2 s without.

## Long records

With records of 15 to 60 MiB, a filter ran at 233 MB/s for each core or more, and the highest memory was 146 MB. With the list of fields it was 184 MB. The goal is under 300 MB.
