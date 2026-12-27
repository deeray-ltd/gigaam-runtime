// SPDX-License-Identifier: LGPL-3.0-or-later
// Copyright (C) 2026 Yuriy Krasilnikov
// Copyright (C) 2026 Deeray Ltd.

//! Sample coordinates and admission observations shared by both layouts.

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Track {
    id: u64,
    revision: u64,
    rate: u32,
    frames: usize,
}

#[derive(Clone, Copy)]
struct Clip {
    source_start: Option<usize>,
    frames: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Position {
    track: Track,
    occurrence: usize,
    frame: usize,
}

struct Edit<'a> {
    track: Track,
    clips: &'a [Clip],
    frames: usize,
}

impl<'a> Edit<'a> {
    fn new(track: Track, clips: &'a [Clip]) -> Result<Self, String> {
        if track.rate == 0 || track.frames == 0 || clips.is_empty() {
            return Err("empty source, zero sample rate or empty edit".into());
        }
        let mut frames = 0_usize;
        for clip in clips {
            if clip.frames == 0 {
                return Err("empty clip".into());
            }
            if let Some(start) = clip.source_start
                && start
                    .checked_add(clip.frames)
                    .is_none_or(|end| end > track.frames)
            {
                return Err("clip exceeds the source".into());
            }
            frames = frames
                .checked_add(clip.frames)
                .ok_or("edit length overflow")?;
        }
        Ok(Self {
            track,
            clips,
            frames,
        })
    }

    // An unanchored clip occupies its full duration in the edit.
    fn locate(&self, mut index: usize) -> Result<Option<Position>, String> {
        for (occurrence, clip) in self.clips.iter().enumerate() {
            if index < clip.frames {
                return Ok(clip.source_start.map(|start| Position {
                    track: self.track,
                    occurrence,
                    frame: start + index,
                }));
            }
            index -= clip.frames;
        }
        Err("position outside the edit".into())
    }
}

/// Check the same three source selections for a decoded file or supplied anchors.
pub fn check_edit(rate: u32, frames: usize) -> Result<(), String> {
    if (rate, frames) != (16_000, 64_000) {
        return Err(format!(
            "unexpected source clock: {frames} frames at {rate} Hz"
        ));
    }
    let track = Track {
        id: 7,
        revision: 3,
        rate,
        frames,
    };
    let second = usize::try_from(rate).map_err(|e| e.to_string())?;
    let first = Clip {
        source_start: Some(0),
        frames: second,
    };
    let middle = Clip {
        source_start: Some(2 * second),
        frames: second,
    };
    let clips = [first, middle, first];
    let gap = [
        first,
        Clip {
            source_start: None,
            ..middle
        },
        first,
    ];
    let complete = Edit::new(track, &clips)?;
    let partial = Edit::new(track, &gap)?;
    if complete.frames != 48_000 || partial.frames != 48_000 {
        return Err("wrong edit duration".into());
    }

    let mut used = vec![false; frames];
    for output in 0..48_000 {
        // Expected sample numbers come directly from the fixture's half-open ranges.
        let (occurrence, frame) = match output {
            0..16_000 => (0, output),
            16_000..32_000 => (1, output + 16_000),
            _ => (2, output - 32_000),
        };
        let expected = Position {
            track,
            occurrence,
            frame,
        };
        let actual = complete.locate(output)?.ok_or("missing source position")?;
        if actual != expected || partial.locate(output)? != (occurrence != 1).then_some(expected) {
            return Err(format!("incorrect anchor at output frame {output}"));
        }
        used[actual.frame] = true;
    }
    if used.into_iter().filter(|seen| *seen).count() != 32_000 {
        return Err("wrong number of distinct source frames".into());
    }
    if complete.locate(48_000).is_ok() || partial.locate(48_000).is_ok() {
        return Err("accepted the exclusive end of the edit".into());
    }
    let outside = Clip {
        source_start: Some(frames - second + 1),
        ..first
    };
    if Edit::new(track, &[outside]).is_ok() {
        return Err("accepted a clip one frame past the source".into());
    }
    Ok(())
}

/// A generation changes when a profile is replaced, even if its name is reused.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Profile {
    pub id: u64,
    pub generation: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Verification {
    Missing,
    DifferentProfile,
    StaleGeneration,
    Verified,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Status {
    pub verification: Verification,
    pub admitted: bool,
}

/// Evidence and permission refer to independently supplied snapshots.
pub struct Admission {
    pub verified: Option<Profile>,
    pub permitted: Option<Profile>,
}

impl Admission {
    pub fn status(&self, requested: Profile) -> Status {
        let verification = match self.verified {
            None => Verification::Missing,
            Some(p) if p.id != requested.id => Verification::DifferentProfile,
            Some(p) if p.generation != requested.generation => Verification::StaleGeneration,
            Some(_) => Verification::Verified,
        };
        Status {
            verification,
            admitted: verification == Verification::Verified && self.permitted == Some(requested),
        }
    }
}
