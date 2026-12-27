// SPDX-License-Identifier: LGPL-3.0-or-later
// Copyright (C) 2026 Yuriy Krasilnikov
// Copyright (C) 2026 Deeray Ltd.

#[path = "../common.rs"]
pub mod common;

#[cfg(feature = "file")]
pub use gigaam_audio::{AudioContext, AudioError, FileDecoders};

#[cfg(feature = "file")]
#[path = "../../../crates/format-wav/src/lib.rs"]
pub mod wave_provider;

#[cfg(feature = "file")]
pub use wave_provider as wav;
