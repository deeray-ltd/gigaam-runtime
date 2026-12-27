// SPDX-License-Identifier: LGPL-3.0-or-later
// Copyright (C) 2026 Yuriy Krasilnikov
// Copyright (C) 2026 Deeray Ltd.

use std::fs::File;
use std::io::{Cursor, Read, Write};
use std::num::NonZeroUsize;
use std::path::Path;
use std::sync::Arc;
use wav_sample_app::{AudioContext, AudioError, FileDecoders, common::check_edit, wav::Wave};

const FRAMES: usize = 64_000;
const PAYLOAD: usize = FRAMES * size_of::<f32>();

fn fixture(path: &Path, missing: usize) -> Result<Vec<u8>, String> {
    // Keep file I/O failures distinct from an expected decoder refusal.
    let file = File::open(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let mut bytes = Vec::new();
    file.take(256_081)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("{}: {error}", path.display()))?;
    if !matches!(bytes.len() + missing, 256_044 | 256_080) {
        return Err(format!("unexpected fixture length for {}", path.display()));
    }
    Ok(bytes)
}

fn require_refusal(
    decoders: &FileDecoders,
    bytes: Vec<u8>,
    limit: NonZeroUsize,
    case: &str,
) -> Result<(), String> {
    let source = Box::new(Cursor::new(bytes));
    let result = decoders
        .open_with_context(source, None, AudioContext::default())
        .and_then(|mut decoder| {
            while decoder.next_chunk_typed(limit)?.is_some() {}
            Ok(())
        });
    match result {
        Err(AudioError::Input(_)) => Ok(()),
        Err(error) => Err(format!("{case} failed for an unrelated reason: {error}")),
        Ok(()) => Err(format!("unexpected decoding success for {case}")),
    }
}

fn read_intact(
    decoders: &FileDecoders,
    bytes: Vec<u8>,
    limit: NonZeroUsize,
) -> Result<Vec<u8>, String> {
    let source = Box::new(Cursor::new(bytes));
    let mut decoder = decoders
        .open_with_context(source, None, AudioContext::default())
        .map_err(|error| error.to_string())?;
    let meta = decoder.metadata();
    let rate = meta.sample_rate().hertz();
    if rate != 16_000 || meta.channel_count().get() != 1 {
        return Err(format!("expected mono audio at 16000 Hz, got {meta:?}"));
    }

    let mut output = Vec::with_capacity(PAYLOAD);
    let mut numerators = -32_000_i16..32_000;
    let mut frames = 0;
    while let Some(chunk) = decoder
        .next_chunk_typed(limit)
        .map_err(|error| error.to_string())?
    {
        let audio = chunk.audio();
        let [channel] = audio.channels() else {
            return Err("decoded chunk is not mono".into());
        };
        let count = channel.len();
        if audio.sample_rate() != meta.sample_rate()
            || count == 0
            || count > limit.get()
            || count > FRAMES - frames
        {
            return Err(format!("invalid decoded chunk at frame {frames}"));
        }
        let end = frames + count;
        if usize::try_from(chunk.first_frame()) != Ok(frames)
            || usize::try_from(chunk.end_frame()) != Ok(end)
        {
            return Err(format!("expected decoded frames [{frames}, {end})"));
        }
        for &sample in channel.samples() {
            let numerator = numerators.next().ok_or("too many samples")?;
            let expected = f32::from(numerator) / 32_768.0;
            if sample.to_bits() != expected.to_bits() {
                return Err(format!(
                    "sample {frames}: expected {expected}, got {sample}"
                ));
            }
            output.extend_from_slice(&sample.to_le_bytes());
            frames += 1;
        }
    }
    if frames != FRAMES
        || decoder
            .next_chunk_typed(limit)
            .map_err(|error| error.to_string())?
            .is_some()
    {
        return Err(format!(
            "expected stable EOF at frame {FRAMES}, got {frames} frames"
        ));
    }
    check_edit(rate, frames)?;
    Ok(output)
}

fn main() -> Result<(), String> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let [limit, truncated, partial, intact, output] = args.as_slice() else {
        return Err("usage: reader LIMIT TRUNCATED PARTIAL INTACT OUTPUT".into());
    };
    let limit = match limit.to_str() {
        Some("512") => NonZeroUsize::new(512),
        Some("1001") => NonZeroUsize::new(1001),
        _ => None,
    }
    .ok_or("frame limit must be 512 or 1001")?;
    let paths = [truncated, partial, intact, output].map(Path::new);
    if paths.iter().any(|path| !path.is_absolute()) {
        return Err("all paths must be absolute".into());
    }
    let [truncated, partial, intact, output] = paths;

    let intact = fixture(intact, 0)?;
    let empty = FileDecoders::new(Vec::new())?;
    let decoders = FileDecoders::new(vec![Arc::new(Wave)])?;

    require_refusal(&empty, intact.clone(), limit, "unavailable decoder")?;
    let samples = read_intact(&decoders, intact.clone(), limit)?;

    require_refusal(&decoders, fixture(truncated, 4)?, limit, "truncated file")?;
    if read_intact(&decoders, intact.clone(), limit)? != samples {
        return Err("decoded samples changed after a truncated file".into());
    }

    require_refusal(&decoders, fixture(partial, 2)?, limit, "partial frame")?;
    if read_intact(&decoders, intact, limit)? != samples {
        return Err("decoded samples changed after a partial frame".into());
    }

    File::create_new(output)
        .and_then(|mut file| file.write_all(&samples))
        .map_err(|error| format!("{}: {error}", output.display()))?;
    println!("reader ok");
    Ok(())
}
