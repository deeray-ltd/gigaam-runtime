// SPDX-License-Identifier: LGPL-3.0-or-later
// Copyright (C) 2026 Yuriy Krasilnikov
// Copyright (C) 2026 Deeray Ltd.

use wav_sample_app::common::{Admission, Profile, Status, Verification};

fn main() -> Result<(), String> {
    let current = Profile {
        id: 11,
        generation: 2,
    };
    let previous = Profile {
        generation: 1,
        ..current
    };
    let other = Profile { id: 12, ..current };

    for (verified, permitted, verification, admitted) in [
        (None, None, Verification::Missing, false),
        (None, Some(current), Verification::Missing, false),
        (
            Some(other),
            Some(current),
            Verification::DifferentProfile,
            false,
        ),
        (
            Some(previous),
            Some(current),
            Verification::StaleGeneration,
            false,
        ),
        (Some(current), None, Verification::Verified, false),
        (Some(current), Some(previous), Verification::Verified, false),
        (Some(current), Some(other), Verification::Verified, false),
        (Some(current), Some(current), Verification::Verified, true),
    ] {
        let facts = Admission {
            verified,
            permitted,
        };
        let expected = Status {
            verification,
            admitted,
        };
        let actual = facts.status(current);
        if actual != expected || facts.status(current) != expected {
            return Err(format!("expected {expected:?}, observed {actual:?}"));
        }
    }
    println!("status ok");
    Ok(())
}
