# Snapcast-rs

[![CI](https://github.com/badaix/snapcast-rs/actions/workflows/rust.yml/badge.svg)](https://github.com/badaix/snapcast-rs/actions/workflows/rust.yml)

[Snapcast](https://github.com/snapcast/snapcast) (for now, just the client), written in Rust. A personal learning project by @badaix.

Work in progress... Nothing to see here yet. Please move along.

## Project goals

This project is not intended to replace the C++ implementation of Snapcast. Instead, it serves as an opportunity to explore Rust and its potential benefits for Snapcast.

Some of the main motivations are:

### Portability

Rust's package ecosystem, centered around [crates.io](https://crates.io/), could make it easier to port Snapcast to other platforms by simplifying dependency management and reducing the need to build and maintain third-party libraries for each target platform.

For example, [Snapdroid](https://github.com/snapcast/snapdroid) currently relies on the [snapcast-deps](https://github.com/snapcast/snapcast-deps) project to provide the required native libraries for Android.

Rust could simplify building Snapcast for various platforms, including:

- **Android:** As described in this [guide to Rust on Android](https://medium.com/@ali.alacan/comprehensive-guide-to-using-rust-in-android-development-aae291005334).
- **Web browsers (WebAssembly):** As described in this [Rust to WebAssembly guide](https://developer.mozilla.org/en-US/docs/WebAssembly/Guides/Rust_to_Wasm).
- **Cross-platform builds:** Easier cross-compilation for Linux, Windows, and macOS.

### Playground

The Rust client also serves as a playground for experimenting with new ideas and approaches.

For example, it currently uses a slightly different synchronization algorithm, which might eventually find its way back into the C++ client.
