# Does a separate WAV package change what a client needs?

Compare two Rust builds that read the same WAV files. Check whether a client that only maps sample positions or reports local status still needs the decoder. This experiment covers the WAV boundary in GigaAM Runtime.

## What the comparison showed

**Keep the existing WAV package for now.** Both designs let an independent position mapper and status client build and run without the decoder source. Moving the same code into the application would change its ownership and imports without improving that property. Removing the WAV directory leaves a required member missing from the root workspace. A product that needs such a source distribution would have to address workspace composition separately.

These results apply to this experiment with the repository's decoder and Audio contracts, Rust 1.98.0, x86-64 Linux and thin LTO for release builds.

| Observation | Application module | Separate package |
|---|---|---|
| File reader, independently built or selected with both controls | All sample and time checks passed | Same |
| Independent mapper and status builds after removing `crates/format-wav` | Both passed | Both passed |
| File reader after the same removal | Rust compilation failed on the missing module source | Cargo resolution failed on the missing package manifest |
| Root workspace after removal | Cargo reported a missing member before selecting a client | Same workspace |
| Reader executable in the independent build | 563,416 bytes | 561,416 bytes |

Cargo caught the missing dependency earlier in the library layout. The 2,000-byte difference is one observation for these binaries. It does not establish a general size or speed advantage.

Each layout ran the reader independently and in two shared selections, with two data offsets and two read limits. Each of the 24 runs rejected decoding without a provider, a truncated file and a partial frame. Each refusal was immediately followed by a complete read with the WAV provider through the same context-aware API. All 72 successful reads matched the expected samples. All 24 exported arrays matched the 256,000-byte reference (SHA-256 `636b190cb4d5ec1b23a4f971011d09384f4b9b324717240d90b7f382a7dc4a54`). Reversing package selection produced byte-identical binaries within each layout.

With an independent mapper or status client, Cargo selected no external registry packages and the compiler inputs omitted the WAV source. With the reader, both layouts selected the same ten external package versions. Cargo enabled the application's `file` feature in the combined build. This included the decoder, Audio's resampling source and the dependency through Model Package to `prost`. Only the library layout named a separate WAV package in the compiler output.

The installed binaries ran from separate directories. The reader exposed WAV reader symbols in its link map and symbol table. The two controls did not. In the observed release runs, the dynamic dependencies and library searches showed `libc.so.6` and `libgcc_s.so.1`. Static code can be inlined or discarded, so symbol and loader observations alone cannot demonstrate absence.

In the separate instrumented runs, both readers executed 13 functions in `wav.rs` and neither executed resampling code. The two controls in the module build recorded zero executed functions in `wav.rs`. Their package-build reports had no row for that file. The resampling control exercised the counter in a separate audio test. These measurements concern the tested client paths. They do not cover the server readiness endpoint, recognition, detector behavior or production performance.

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

## Reproduce the comparison

Use a clean checkout of the revision containing this experiment on x86-64 Linux with glibc, Bash, GNU binutils, a C linker, Rust and Cargo 1.98.0, and Python 3.11 or newer. Run from the repository root. The first build populates the Cargo cache. The experiment uses offline resolution and frozen builds. With rustup, select the pinned toolchain for the external client roots too.

```sh
export RUSTUP_TOOLCHAIN=1.98.0
cargo build --locked -p gigaam-format-wav
out=$(mktemp -d)/comparison
out=$(realpath -m "$out")
python3 experiments/wav-boundary/verify.py "$out"
cat "$out/results.tsv"
```

Keep the output outside the checkout. The runner stores its source copies and build outputs there. The checkout stays intact. Use a new destination for every run. A completed run records the outcome of each removal test. Inspect the results before drawing a conclusion. In particular, a missing workspace member is a failure to resolve that workspace.

- `inputs.json` and both `sources.json` files identify the generated inputs and the selected sources. The reduced tree omits the WAV package. The workspace check reads member metadata without resolving dependencies.
- Each layout has external Cargo roots for `reader`, `anchors`, `status`, `joint` and `reverse`. The last two select the same packages in opposite argument orders. This exercises feature selection, without imposing a compiler scheduling order.
- In each successful root, inspect `tree.stdout`, `build.stdout`, the verbose compiler log in `build.stderr` and `target/release/deps/*.d`. Count an embedded decoder from its compiler inputs even if the package name is absent. Check the per-client link map against the installed executable with `nm -C` and `readelf -d`. Under `install/<client>/`, the executable, digest, loader trace in each `.stderr` and observed output belong to that individual client.
- Compare a file reader with a standalone position mapper and with the mapper built alongside the reader. A link map or a loader trace alone cannot show whether a statically linked function ran.

For example, use the following observations on the two shared builds. The reader should provide a positive match for the decoder. Repeat with the independent roots to separate joint selection from the client's own requirements. Use the loader output for a known dynamically linked dependency as a control.

```sh
set -euo pipefail
for layout in module package; do
  d="$out/$layout/joint"
  grep -l 'format-wav/src/wav.rs' "$d"/target/release/deps/*.d
  for client in reader anchors status; do
    bin="$d/install/$client/$client"
    cmp "$bin" "$out/$layout/reverse/install/$client/$client"
    stat -c '%n %s' "$bin"
    awk '/WavReader/ {n++} END {print n+0}' "$d/$client/$client.map"
    nm -C "$bin" | awk '/WavReader/ {n++} END {print n+0}'
    readelf -d "$bin" | grep NEEDED
    grep -h 'find library=' "$d/install/$client/"*.stderr | sort -u
  done
done
sha256sum "$out/inputs/expected.f32"
```

A failed inspection or a missing tool leaves the observation unknown. Record only the measurements available for the selected executable.

### Check execution independently

For function counters, use the matching Rust LLVM tools component. This is a separate instrumented debug build. The following commands run a padded file with a 1,001-frame limit and both controls. Use the original `out` from the preceding run.

```sh
set -eu
host=$(rustc -vV | sed -n 's/^host: //p')
llvm="$(rustc --print sysroot)/lib/rustlib/$host/bin"
for layout in module package; do
  (
    cd "$out/$layout"
    mkdir observed
    cp -R joint/reader joint/anchors joint/status joint/Cargo.toml joint/Cargo.lock observed/
    cd observed
    export RUSTFLAGS="-C instrument-coverage" CARGO_TARGET_DIR="$PWD/target"
    LLVM_PROFILE_FILE="$PWD/build-%m.profraw" cargo build --frozen -j1 -p reader -p anchors -p status
    for client in reader anchors status; do
      exe="$CARGO_TARGET_DIR/debug/$client"
      export LLVM_PROFILE_FILE="$PWD/$client.profraw"
      if [ "$client" = reader ]; then
        "$exe" 1001 "$out/inputs/padded.truncated" "$out/inputs/padded.partial" \
          "$out/inputs/padded.intact" "$PWD/read.f32"
        cmp read.f32 "$out/inputs/expected.f32"
      else
        "$exe"
      fi
      "$llvm/llvm-profdata" merge -sparse "$client.profraw" -o "$client.profdata"
      "$llvm/llvm-cov" report "$exe" -instr-profile="$client.profdata"
    done
  )
done
```

The reader is the positive control for WAV execution. The existing audio test `rational_resampling_preserves_reference_snr` supplies a positive case for resampling. Compare covered functions within a file. A missing row gives no function count for that file.

To repeat the resampling control on its own, use the same shell and toolchain from the repository root. Confirm that the test ran once and the report shows covered functions in `resampling.rs`.

```sh
(
  set -eu
  export RUSTFLAGS="-C instrument-coverage" CARGO_TARGET_DIR="$out/rate"
  LLVM_PROFILE_FILE="$out/build-%m.profraw" cargo test --frozen -p gigaam-audio \
    --lib --no-run --message-format=json > "$out/audio.jsonl"
  exe=$(python3 -c 'import json, sys
print(next(r["executable"] for r in map(json.loads, sys.stdin)
           if r.get("executable") and r["target"]["name"] == "gigaam_audio"))' < "$out/audio.jsonl")
  LLVM_PROFILE_FILE="$out/rate.profraw" "$exe" rational_resampling_preserves_reference_snr
  "$llvm/llvm-profdata" merge -sparse "$out/rate.profraw" -o "$out/rate.profdata"
  "$llvm/llvm-cov" report "$exe" -instr-profile="$out/rate.profdata"
)
```
