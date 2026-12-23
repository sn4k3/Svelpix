//! The Inspect report: properties, tables and metadata of every format.
#![no_main]
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = svelpix_core::details::describe(data);
});
