#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| bigjson_fuzz::raw_edit(data));
