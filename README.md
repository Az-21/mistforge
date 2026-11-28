# Mistforge

Mistforge renders deterministic wallpapers from a small set of compile-time generative algorithms.

### Windows

Install the Microsoft C++ Build Tools with the Windows SDK, then install the stable Rust toolchain with `rustup`. A Vulkan or Direct3D 12 capable graphics driver is required at runtime.

### macOS

Install the Xcode command line tools with `xcode-select --install`, then install the stable Rust toolchain with `rustup`. Metal is used at runtime.

### Linux

Install the stable Rust toolchain with `rustup`. Install a working Mesa or vendor graphics driver at runtime. The application chooses Wayland or X11 through the platform libraries it linked.

## Build and Run

```text
cargo build --release
cargo run --release
```

The binary opens the shell window. The first preview generation starts automatically with a clock-derived base seed.

## Test and Validate

```text
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-features
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features
```

The unit tests never write into the repository and use `tempfile` for filesystem work. Determinism tests compare renders produced by the same build, with different rayon thread counts and different row schedules. They never compare stored reference images or bytes produced on another platform.

## Measure Performance

The ignored integration tests in `tests/performance.rs` measure preview latency, the full preview grid, edit latency, previews during a 4K export, 4K export rendering and PNG encoding, and the accounted export memory.

```text
cargo test --release --test performance -- --ignored --nocapture --test-threads=1
```

The idle frame probe measures how many frames the compositor presents when the window has no background rendering work.

```text
cargo run --release --example idle_frame_probe
```
