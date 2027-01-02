# Speed and memory

The numbers below were measured, not estimated. They come from [targets.md](../measurements/targets.md) and [large-file.md](../measurements/large-file.md), which have the middle, the best and the worst run. [Open files](files.md) · [limits](limits.md)

## The machine

| | |
|---|---|
| Processor | Intel Xeon at 2.10 GHz, 4 virtual cores |
| Memory | 15.7 GiB |
| System | Linux, a virtual disk |
| Program | the static Linux program |
| Day | 2026-12-31 |

On another machine the numbers differ. An NVMe disk, macOS, Windows and more cores were not measured. Times are those of the protocol: from a request of the page to the last byte of the answer. Drawing in the browser is not counted.

## A file of 10 GB

The test file has 29,533,087 records.

| What | Middle run | Worst run seen |
|---|---|---|
| Open the file, to the first records | 16 ms | 23 ms |
| Jump anywhere with the scrollbar | 3 ms | 11 ms, while a count runs |
| The next 200 records while scrolling | 2 ms | 22 ms, while a count runs |
| Read the whole file to know where records start, in the background | 1.86 GB/s from the disk | 1.81 GB/s |
| A filter on two fields, when every record must be read as JSON | 376 MB/s for each core; 3 cores work | 365 MB/s |
| Highest memory during that filter | 34 MB | 38 MB |
| Open a session with this file, to the first records | 37 ms | 63 ms |

These were run once:

| What | Seen |
|---|---|
| Count a filter to the end, scrolling all the time | 1,837,165 matches in 10.4 s |
| Export 915,840 matching records (391 MB) | 3.9 s |

A filter is faster when few records can match: bigjson passes over those that cannot, without reading them as JSON.

## Saving a file of 10 GB

| What | Middle run | Worst run seen |
|---|---|---|
| Copy the file with `cp`, to compare | 15.3 s | 19.9 s |
| Save one changed value | 13.4 s | 14.3 s |
| A bulk change on 1,001,914 records, to add it | 9 ms | 12 ms |
| Count the filter again after it | 3.7 s | 4.1 s |
| Save that change | 9.1 s | 10.6 s |
| Highest memory during the save | 41 MB | 42 MB |

## A file of 100 GB

One run, in a real page, with 295,330,870 records.

| What | Seen |
|---|---|
| Open the file, until the first records are there | 0.4 s |
| Count a filter on two fields to the end | 6,280,170 matches in 50.6 s |
| Highest memory | 68 MB |

## JSON documents

A document is read on one core: 0.6 GB/s or more, on a file of 3 GB.

## Long records

With records of 15 to 60 MiB, a filter ran at 164 MB/s for each core or more, and the highest memory was 146 MB. With the list of fields it was 180 MB. The goal is under 300 MB.
