// SPDX-License-Identifier: LGPL-3.0-or-later
// Copyright (C) 2026 Yuriy Krasilnikov
// Copyright (C) 2026 Deeray Ltd.

use wav_sample_app::common::check_edit;

fn main() -> Result<(), String> {
    check_edit(16_000, 64_000)?;
    for (rate, frames) in [(0, 64_000), (16_000, 63_999), (16_000, 64_001)] {
        if check_edit(rate, frames).is_ok() {
            return Err(format!("accepted {frames} frames at {rate} Hz"));
        }
    }
    println!("anchors ok");
    Ok(())
}
