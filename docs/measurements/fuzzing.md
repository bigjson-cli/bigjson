# Fuzzing

- Day: 2026-12-26
- Commit: 608a4e98a303
- Machine: Intel(R) Xeon(R) Processor @ 2.10GHz, cores: 4, memory: 15.7 GiB, system: linux 6.18.44 x86_64
- Fuzzer: cargo-fuzz 0.13.2 with nightly-2026-12-26, no sanitizer, inputs up to 4096 bytes, at most 10 s and 2048 MB for each

| Target | Minutes | Runs | Runs a second | Coverage at the start | Coverage at the end | Slowest input | Peak memory | Result |
|---|---|---|---|---|---|---|---|---|
| scan | 60.0 | 124778019 | 34650 | 1002 | 1632 | 0 s | 33 MB | no find |
| document | 60.0 | 45387902 | 12604 | 1177 | 1750 | 0 s | 33 MB | no find |
| conditions | 60.0 | 4712809 | 1308 | 6597 | 12515 | 0 s | 101 MB | no find |
| queries | 60.0 | 6671149 | 1852 | 6171 | 10460 | 0 s | 99 MB | no find |
| query_run | 60.0 | 9262201 | 2572 | 7537 | 14075 | 0 s | 307 MB | no find |
