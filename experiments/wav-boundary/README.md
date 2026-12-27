# Does a separate WAV package change what a client needs?

Compare two Rust builds that read the same WAV files. Check whether a client that only maps sample positions or reports local status still needs the decoder. This experiment covers the WAV boundary in GigaAM Runtime.

## Keep the decoder constant

Use the same revision of both source files in `gigaam-format-wav`. In one build, compile them as an application module. In the other, depend on the existing library. Register only `Wave` with `FileDecoders` for the reader. Keep client calls, third-party versions, toolchain, target, release settings and read sizes identical. Record any differences in manifests, imports and enabled features. A change in decoding logic invalidates the comparison.

## Generate two inputs

Use little-endian RIFF/WAVE. The 16-byte `fmt ` body specifies IEEE float (tag 3), one channel, 16,000 Hz, 64,000 bytes per second, block alignment 4 and 32 bits per sample. Store 64,000 binary32 samples. At zero-based index *i*, the value is (*i* − 32,000) / 32,768. All values are exactly representable.

| Layout | Chunk between `fmt ` and `data` | First sample byte offset | RIFF size field |
|---|---|---:|---:|
| Short | None | 44 | 256,036 |
| Padded | `JUNK` with 28 zero bytes | 80 | 256,072 |

Both `data` chunks declare 256,000 bytes. Give each build the same bytes for each layout. Check rate, channel count, every sample and the four-second end against the formula independently of either build. Read with limits of 512 and 1,001 frames per call, collecting chunks until end of input. Require the same sequence and end.

## Observe each client

- **Reader.** Select the half-open source ranges [0, 16000), [32000, 48000), [0, 16000) in order. The resulting 48,000 positions cover 32,000 distinct source positions. Output indices 15,999 and 16,000 must map to 15,999 and 32,000. Indices 31,999 and 32,000 must map to 47,999 and 0. Preserve both uses of the first range.
- **Position mapper.** Supply the ranges and rate directly, without a file. Check the same positions and reject an index of 48,000. If the middle range has no source anchor, report its positions as unmapped. Preserve the known ranges on either side.
- **Status reader.** Query local admission using supplied profile and verification facts. Distinguish a verified match from missing verification and a profile mismatch. The latter two must leave admission closed. Reading status must neither start inference nor grant access.

Request decoding without an available decoder and check the refusal. For a truncated file, remove the final sample without changing the declared lengths. In a separate case, remove the last two sample bytes and decrement both size fields by two. Reject both inputs. Reopen a valid file in the same process and check its entire output.

## Check removal independently

Build each client alone in a clean directory and then build them together in both selection orders. Record source and input checksums and compare each client’s output with its independent expectations. Remove decoder sources from a fresh copy and repeat the two independent builds without changing their manifests. Record resolution failures, including required workspace paths. Also repeat from a standalone consumer outside the workspace. Require both remaining clients to work from the reduced distribution. Confirm that a request to build the WAV reader without its sources fails. A successful joint build cannot establish independent use.

Compare Cargo’s resolved graph, compiler inputs, linked artifacts, shipped files and observed calls separately. Trace `gigaam-audio`, its resampling code and the dependency chain through `gigaam-model-package` to `prost`. Distinguish package presence, model files, loading and execution. Report missing evidence as unknown. These observations establish neither recognition quality nor service performance.
