# Fuzzing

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
