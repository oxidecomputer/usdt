//! An example and compile-test showing the various ways in which probe arguments may be specified,
//! both in the parameter list and when passing values in the probe argument closure.

// Copyright 2022 Oxide Computer Company
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

use serde::Serialize;
use std::net::{IpAddr, Ipv4Addr};

/// Most struct or tuple types implementing serde::Serialize may be used in probes.
#[derive(Default, Clone, Serialize)]
struct Arg {
    x: Vec<i32>,
}

/// Types with references are not supported.
#[derive(Serialize)]
#[allow(dead_code)]
struct NotSupported<'a> {
    x: &'a [i32],
}

#[usdt::provider]
mod refs {
    /// Simple types such as integers may be taken by value ...
    fn u8_as_value(_: u8) {}

    /// ... or by reference
    fn u8_as_reference(_: &u8) {}

    /// Same with strings
    fn string_as_value(_: String) {}
    fn string_as_reference(_: &String) {}

    /// Slices are supported
    fn slice(_: &[u8]) {}

    /// As are arrays.
    fn array(_: [u8; 4]) {}

    /// And tuples.
    fn tuple(_: (u8, &[u8])) {}

    /// Tuples cannot be passed by reference, so this won't work. This would require naming the
    /// lifetime of the inner shared slice, which isn't currently supported.
    // fn tuple_by_reference(_: &(u8, &[u8])) {}

    /// Serializable types may also be taken by value or reference.
    fn serializable_as_value(_: crate::Arg) {}
    fn serializable_as_reference(_: &crate::Arg) {}
}

/// Define a group of probes.
///
/// This tests that we strip invisible groups as added by `ty`.
macro_rules! define_grouped_probes {
    ($($probe:ident($($arg:ident: $arg_ty:ty),*);)*) => {
        #[usdt::provider]
        mod grouped {
            $(fn $probe($($arg: $arg_ty),*) {})*
        }
    };
}

define_grouped_probes! {
    integer(value: u32);
    string_value(value: String);
    str_ref(value: &str);
    unique_id(value: usdt::UniqueId);
    serializable(value: std::net::IpAddr);
    serializable_crate(value: crate::Arg);
    serializable_ref(value: &crate::Arg);
    slice(value: &[u8]);
    tuple(value: (u8, &[u8]));
}

/// This macro specifies `&T`, where `T` is the macro argument (so an invisible
/// group).
macro_rules! define_borrowed_probes {
    ($($probe:ident($arg_ty:ty);)*) => {
        #[usdt::provider]
        mod borrowed {
            $(fn $probe(value: &$arg_ty) {})*
        }
    };
}

define_borrowed_probes! {
    borrowed_str(str);
    borrowed_slice([u8]);
    borrowed_serializable(std::net::IpAddr);
}

/// This is the same as `define_borrowed_probes`, but for a `*const T` pointer
/// where `T` is a group.
macro_rules! define_pointer_probes {
    ($($probe:ident($arg_ty:ty);)*) => {
        #[usdt::provider]
        mod pointer {
            $(fn $probe(value: *const $arg_ty) {})*
        }
    };
}

define_pointer_probes! {
    pointer_u8(u8);
    pointer_i64(i64);
}

fn main() {
    usdt::register_probes().unwrap();
    fire_grouped_probes();

    // Probe macros internally take a _reference_ to the data whenever possible. This means probes
    // that accept a type by value...
    refs::u8_as_value!(|| 0);

    // ... may also take that type by reference.
    refs::u8_as_value!(|| &0);

    // And vice-versa: a probe accepting a parameter by reference may take it by value as well.
    refs::u8_as_reference!(|| 0);
    refs::u8_as_reference!(|| &0);

    // This is true for string types as well. Probes accepting a string type may be called with
    // anything that implements `AsRef<str>`, which includes `&str`, owned `String`s, and
    // `&String` as well.
    refs::string_as_value!(|| "&'static str");
    refs::string_as_value!(|| String::from("owned"));
    refs::string_as_reference!(|| "&'static str");
    refs::string_as_reference!(|| String::from("owned"));

    // Vectors are supported as well. In this case, the probe argument behaves the way it might in
    // a "normal" function -- with a signature like `fn foo(_: Vec<T>)`, one can pass a `Vec<T>`.
    // (In this case a reference would also work, i.e., `&Vec<T>`.) However, with a _slice_ as the
    // argument, `fn foo(_: &[T])`, one may pass anything that implements `AsRef<[T]>`, which
    // includes slices and `Vec<T>`.
    let x = vec![0, 1, 2];

    // Call with an actual slice ...
    refs::slice!(|| &x[..]);

    // .. Or the vector itself, just like any function `fn(&[T])`.
    refs::slice!(|| &x);

    // Arrays may also be passed to something expecting a slice.
    let arr: [u8; 4] = [0, 1, 2, 3];
    refs::slice!(|| &arr[..2]);
    refs::array!(|| arr);
    refs::array!(|| &arr);

    // Tuples may be passed in by value.
    refs::tuple!(|| (0, &x[..]));

    // Serializable types may be passed by value or reference, to a probe expecting either a value
    // or a reference. Note, however, that the normal lifetime rules apply: you can't return a
    // reference from an argument closure to data constructed _inside_ the closure. I.e., this will
    // _not_ work:
    //
    // ```
    // refs::serializable_as_reference!(|| &crate::Arg::default());
    // ```
    let arg = crate::Arg::default();
    refs::serializable_as_value!(crate::Arg::default);
    refs::serializable_as_value!(|| &arg);
    refs::serializable_as_reference!(crate::Arg::default);
    refs::serializable_as_reference!(|| &arg);

    // It's also possible to capture and return local variables by value in the probe argument
    // closure. This behaves just like any other captured variable, and so `arg` cannot be used
    // again, unless it implements Copy.
    refs::serializable_as_reference!(|| arg);

    // This line will fail to compile, indicating that `arg` is borrowed after it's been moved.
    // println!("{:#?}", arg.x);
}

fn fire_grouped_probes() {
    let addr = IpAddr::V4(Ipv4Addr::LOCALHOST);
    let bytes = vec![0_u8, 1, 2];
    let arg = crate::Arg::default();
    let small: u8 = 7;
    let large: i64 = 7;

    grouped::integer!(|| 1_u32);
    grouped::string_value!(|| "borrowed");
    grouped::string_value!(|| String::from("owned"));
    grouped::str_ref!(|| "borrowed");
    grouped::str_ref!(|| String::from("owned"));
    grouped::unique_id!(usdt::UniqueId::new);
    grouped::serializable!(|| addr);
    grouped::serializable_crate!(|| &arg);
    grouped::serializable_ref!(|| &arg);
    grouped::slice!(|| &bytes);
    grouped::slice!(|| &bytes[..]);
    grouped::tuple!(|| (0, &bytes[..]));

    borrowed::borrowed_str!(|| "borrowed");
    // This line tests that usdt treats `&$arg_ty` with `[u8]` as a slice
    // reference.
    //
    // For a hand-written `&[u8]` argument, the probe macro accepts any value
    // that implements `AsRef<[u8]>`, such as the `&Vec<u8>` here. If `usdt`
    // didn't strip out invisble groups, it would only accept values that
    // implement `Borrow<[u8]>`, and this line fails to compile because
    // `&Vec<u8>` doesn't implement `Borrow<[u8]>`.
    borrowed::borrowed_slice!(|| &bytes);
    borrowed::borrowed_serializable!(|| &addr);

    pointer::pointer_u8!(|| &small as *const u8);
    pointer::pointer_i64!(|| &large as *const i64);
}

#[test]
fn disabled_probe_skips_closure() {
    let mut called = false;
    refs::u8_as_value!(|| {
        called = true;
        42
    });
    assert!(!called);
}
