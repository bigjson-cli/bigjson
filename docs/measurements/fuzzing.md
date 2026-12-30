# Fuzzing

- Day: 2026-12-30
- Commit: 46db162c790a
- Machine: Intel(R) Xeon(R) Processor @ 2.10GHz, cores: 4, memory: 15.7 GiB, system: linux 6.18.44 x86_64
- Fuzzer: cargo-fuzz 0.13.2 with nightly-2026-12-26, no sanitizer, inputs up to 4096 bytes, at most 10 s and 2048 MB for each (query_run: 30 s, because its kept input of 24 doublings takes about 9 s in this build and under 2 s in the normal one)

| Target | Minutes | Runs | Runs a second | Coverage at the start | Coverage at the end | Slowest input | Peak memory | Result |
|---|---|---|---|---|---|---|---|---|
| changes | 20.0 | 154582 | 128 | 12312 | 12336 | 6 s | 122 MB | no find |
| save | 20.0 | 289823 | 241 | 11632 | 11651 | 1 s | 612 MB | no find |
| schema | 20.0 | 620570 | 516 | 12755 | 12838 | 4 s | 79 MB | no find |

Twenty minutes for each of the three targets whose oracle had changed after the review: `changes` and `save` compare the spacing around new texts, too, and `schema` looks for the kind of a violation. No find.

## `changes` and `save` on the mended program

- Day: 2026-12-30
- Commit: 38dfa83cda12
- Machine: Intel(R) Xeon(R) Processor @ 2.10GHz, cores: 4, memory: 15.7 GiB, system: linux 6.18.44 x86_64
- Fuzzer: cargo-fuzz 0.13.2 with nightly-2026-12-26, no sanitizer, inputs up to 4096 bytes, at most 10 s and 2048 MB for each (query_run: 30 s, because its kept input of 24 doublings takes about 9 s in this build and under 2 s in the normal one)

| Target | Minutes | Runs | Runs a second | Coverage at the start | Coverage at the end | Slowest input | Peak memory | Result |
|---|---|---|---|---|---|---|---|---|
| changes | 60.0 | 503974 | 139 | 12141 | 12234 | 6 s | 139 MB | no find |
| save | 60.0 | 944452 | 262 | 11472 | 11557 | under 1 s | 400 MB | no find |

`changes` and `save` for an hour each, after the mend of the edit that moved to another member, and without the second model that forgave it. No find. Of the 33,668 inputs that were kept before this run, 124 fail in the program without the mend, and none in the mended one.

## An hour for each of the nine targets

- Day: 2026-12-30
- Commit: c34702877f10
- Machine: Intel(R) Xeon(R) Processor @ 2.10GHz, cores: 4, memory: 15.7 GiB, system: linux 6.18.44 x86_64
- Fuzzer: cargo-fuzz 0.13.2 with nightly-2026-12-26, no sanitizer, inputs up to 4096 bytes, at most 10 s and 2048 MB for each (query_run: 30 s, because its kept input of 24 doublings takes about 9 s in this build and under 2 s in the normal one)

| Target | Minutes | Runs | Runs a second | Coverage at the start | Coverage at the end | Slowest input | Peak memory | Result |
|---|---|---|---|---|---|---|---|---|
| scan | 60.0 | 115858822 | 32174 | 1009 | 1621 | under 1 s | 34 MB | no find |
| document | 60.0 | 27818890 | 7725 | 1271 | 1963 | under 1 s | 35 MB | no find |
| conditions | 60.0 | 2965638 | 823 | 7789 | 13145 | 1 s | 110 MB | no find |
| queries | 60.0 | 6290586 | 1746 | 9314 | 13646 | under 1 s | 124 MB | no find |
| query_run | 60.1 | 3885912 | 1078 | 11065 | 16250 | 17 s | 347 MB | no find |
| changes | 60.0 | 628181 | 174 | 11904 | 12079 | 3 s | 80 MB | no find |
| save | 60.0 | 1373748 | 381 | 11232 | 11409 | under 1 s | 363 MB | no find |
| raw_edit | 60.0 | 21465116 | 5960 | 3078 | 3131 | under 1 s | 37 MB | no find |
| schema | 60.0 | 4669142 | 1296 | 11170 | 12710 | 2 s | 80 MB | no find |

An hour for each of the nine targets, no find. Four of them are new: `changes`, `save`, `raw_edit` and `schema`. They ran in three rounds of three side by side, one core left free, all on the commit above.

- `changes` and `save` play up to 40 steps for each input and compare the whole file with a model, so they do few runs a second.
- An edit could still move to another member in the program of this run. The two targets knew that fault by a second model and went on; every other difference was a find.

## Twelve minutes for each of the first five targets

- Day: 2026-12-29
- Commit: 59cf173dc560
- Machine: Intel(R) Xeon(R) Processor @ 2.10GHz, cores: 4, memory: 15.7 GiB, system: linux 6.18.44 x86_64
- Fuzzer: cargo-fuzz 0.13.2 with nightly-2026-12-26, no sanitizer, inputs up to 4096 bytes, at most 10 s and 2048 MB for each (query_run: 30 s, because its kept input of 24 doublings takes about 9 s in this build and under 2 s in the normal one)

| Target | Minutes | Runs | Runs a second | Coverage at the start | Coverage at the end | Slowest input | Peak memory | Result |
|---|---|---|---|---|---|---|---|---|
| scan | 12.0 | 36152934 | 50142 | 1003 | 1612 | under 1 s | 32 MB | no find |
| document | 12.0 | 14054871 | 19493 | 1273 | 1947 | under 1 s | 33 MB | no find |
| conditions | 12.0 | 1181012 | 1638 | 6633 | 11150 | under 1 s | 66 MB | no find |
| queries | 12.0 | 1432382 | 1986 | 6205 | 10118 | under 1 s | 65 MB | no find |
| query_run | 12.0 | 1964123 | 2724 | 7542 | 12651 | 16 s | 276 MB | no find |

The parser of conditions and queries, the reader of documents and the scanner had changed since the run below, so an hour was spent again, over all targets together.

## An hour for each target

- Day: 2026-12-26
- Commit: 91959e81c541
- Machine: Intel(R) Xeon(R) Processor @ 2.10GHz, cores: 4, memory: 15.7 GiB, system: linux 6.18.44 x86_64
- Fuzzer: cargo-fuzz 0.13.2 with nightly-2026-12-26, no sanitizer, inputs up to 4096 bytes, at most 10 s and 2048 MB for each (query_run: 30 s, because its kept input of 24 doublings takes about 9 s in this build and under 2 s in the normal one)

| Target | Minutes | Runs | Runs a second | Coverage at the start | Coverage at the end | Slowest input | Peak memory | Result |
|---|---|---|---|---|---|---|---|---|
| scan | 60.0 | 167784725 | 46593 | 1001 | 1630 | under 1 s | 33 MB | no find |
| document | 60.0 | 41837357 | 11618 | 1176 | 1756 | under 1 s | 33 MB | no find |
| conditions | 60.0 | 4179405 | 1160 | 6624 | 12109 | under 1 s | 119 MB | no find |
| queries | 60.0 | 5826574 | 1617 | 6174 | 10377 | under 1 s | 102 MB | no find |
| query_run | 60.0 | 7681373 | 2133 | 7536 | 13828 | 16 s | 351 MB | no find |
