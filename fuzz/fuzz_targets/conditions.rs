#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| bigjson_fuzz::conditions(data));
