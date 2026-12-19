# Third-party notices — Qwen3-TTS component

This component bundles a native command line executable (`Resources/bin`) that is
built from `cli/` and statically links its Rust dependencies. The tables below
name the components that end up inside that executable together with the license
each one declares in `cli/Cargo.lock`. They are a review aid for redistribution,
not a legal audit: read the exact upstream license text for the pinned version
before redistributing, and keep the accompanying MIT notices in this folder.

## Bundled runtime and CLI dependencies

| Component | Version | License | Upstream |
| --- | --- | --- | --- |
| Rust standard library (statically linked) | build toolchain | MIT OR Apache-2.0 | https://github.com/rust-lang/rust |
| `qwen3-tts-rs` inference library | `711ceee` | MIT | https://github.com/TrevorS/qwen3-tts-rs |
| `candle-core` | 0.9.2 | MIT OR Apache-2.0 | https://github.com/huggingface/candle |
| `clap` | 4.6.10 | MIT OR Apache-2.0 | https://github.com/clap-rs/clap |
| `serde`, `serde_json` | 1.0.230 / 1.0.157 | MIT OR Apache-2.0 | https://github.com/serde-rs |
| `toml` | 0.8.23 | MIT OR Apache-2.0 | https://github.com/toml-rs/toml |
| `ureq` | 2.12.1 | MIT OR Apache-2.0 | https://github.com/algesten/ureq |
| `sha2` | 0.10.9 | MIT OR Apache-2.0 | https://github.com/RustCrypto/hashes |
| `hound` | 3.5.1 | Apache-2.0 | https://github.com/ruuda/hound |
| `rubato` | 0.15.0 | MIT | https://github.com/HEnquist/rubato |
| `cpal` | 0.16.0 | Apache-2.0 | https://github.com/RustAudio/cpal |
| `anyhow`, `thiserror` | 1.0.105 / 1.0.69 | MIT OR Apache-2.0 | https://github.com/dtolnay |
| `tracing`, `tracing-subscriber` | 0.1.45 / 0.3.24 | MIT | https://github.com/tokio-rs/tracing |
| `dirs` | 6.0.0 | MIT OR Apache-2.0 | https://github.com/dirs-dev/dirs-rs |
| `chrono` | 0.4.46 | MIT OR Apache-2.0 | https://github.com/chronotope/chrono |
| `uuid` | 1.29.3 | Apache-2.0 OR MIT | https://github.com/uuid-rs/uuid |
| `hex` | 0.4.3 | MIT OR Apache-2.0 | https://github.com/KokaKiwi/rust-hex |

Transitive dependencies of the crates above resolve to the same small set of
permissive licenses (MIT, Apache-2.0, BSD-2-Clause, BSD-3-Clause, ISC, Zlib and
Unicode-3.0). `cli/Cargo.lock` is the authoritative list of the exact versions
that a given build contains; regenerate this table when dependencies change.

## Model weights are not bundled

The component ships **no** model weights. `qwen3-tts models download` fetches the
converted Qwen3-TTS checkpoints from Hugging Face into the user's cache folder.
Those weights are published by their authors under **Apache-2.0**
(for example <https://huggingface.co/Qwen/Qwen3-TTS-12Hz-0.6B-CustomVoice>); the
download command reports the repository it used, and the model directory keeps
the upstream `README.md` when the publisher ships one. Review the license of the
exact model you download and any reference audio you clone; neither is covered by
this component's MIT license.

## Excluded from the package

`tool4d` and other 4D tooling are separately licensed and are never bundled in
component `Resources`. They are downloaded by maintainer scripts only.
