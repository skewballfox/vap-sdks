//! The messages and calls of VAP, the Voice Assistant Protocol.
//!
//! Everything here is generated from the protobuf contract when this crate is compiled. There are two versions of it:
//!
//! - [`fixed`] needs no heap. Each message has room for the largest values that the contract allows.
//!   This suits the messages of a satellite. Some of the others are very large.
//! - `heap` (feature `heap`) keeps text, bytes and lists on the heap. It does not check the limits of the contract.
//!
//! Both encode to the same bytes.
#![no_std]

#[cfg(feature = "heap")]
extern crate alloc;

#[cfg(feature = "fixed")]
#[allow(clippy::all, non_camel_case_types, non_snake_case, non_upper_case_globals, unused)]
pub mod fixed {
    include!(concat!(env!("OUT_DIR"), "/fixed.rs"));
}

#[cfg(feature = "heap")]
#[allow(clippy::all, non_camel_case_types, non_snake_case, non_upper_case_globals, unused)]
pub mod heap {
    include!(concat!(env!("OUT_DIR"), "/heap.rs"));
}
