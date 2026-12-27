# SPDX-License-Identifier: LGPL-3.0-or-later
# Copyright (C) 2026 Yuriy Krasilnikov
# Copyright (C) 2026 Deeray Ltd.

"""Compare WAV layouts from independent Cargo roots on Linux, without the network."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import struct
import subprocess
import tomllib


HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
CLIENTS = ("reader", "anchors", "status")
LAYOUTS = ("module", "package")
WAV = Path("crates/format-wav")


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def inputs(directory):
    directory.mkdir()
    samples = b"".join(struct.pack("<f", (i - 32_000) / 32_768) for i in range(64_000))
    (directory / "expected.f32").write_bytes(samples)
    fmt = struct.pack("<4sIHHIIHH", b"fmt ", 16, 3, 1, 16_000, 64_000, 4, 32)
    for name, padding in (("short", b""), ("padded", b"JUNK" + struct.pack("<I", 28) + bytes(28))):
        body = b"WAVE" + fmt + padding + b"data" + struct.pack("<I", len(samples)) + samples
        wav = b"RIFF" + struct.pack("<I", len(body)) + body
        partial = bytearray(wav[:-2])
        struct.pack_into("<I", partial, 4, len(body) - 2)
        struct.pack_into("<I", partial, 40 + len(padding), len(samples) - 2)
        (directory / f"{name}.intact").write_bytes(wav)
        (directory / f"{name}.truncated").write_bytes(wav[:-4])
        (directory / f"{name}.partial").write_bytes(partial)
    return samples


def snapshot(dest, reduced):
    # Keep the original workspace membership, even when a member is missing.
    files = [ROOT / name for name in ("Cargo.toml", "Cargo.lock", "rust-toolchain.toml")]
    manifests = list(ROOT.glob("crates/*/Cargo.toml")) + list(ROOT.glob("crates/third-party/*/Cargo.toml"))
    for manifest in manifests:
        if reduced and manifest.parent == ROOT / WAV:
            continue
        files.append(manifest)
        for sub in ("src", "tests", "examples"):
            files.extend((manifest.parent / sub).rglob("*.rs"))
    files.extend(HERE / f"{name}.rs" for name in (*CLIENTS, "common"))
    files.extend(HERE / layout / name for layout in LAYOUTS for name in ("Cargo.toml", "lib.rs"))
    for src in files:
        relative = src.relative_to(ROOT)
        if src.resolve() != src or any(p in relative.parts for p in ("target", ".git")):
            raise ValueError(f"Unexpected source path {relative}")
        dst = dest / relative
        dst.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(src, dst)


def inventory(base, paths):
    return {str(p.relative_to(base)): digest(p) for p in sorted(paths) if p.is_file()}


def external(root, layout, clients):
    # The same manifest works under both the complete and the reduced parent.
    root.mkdir(parents=True)
    (root / "Cargo.toml").write_text(
        '[workspace]\nresolver = "3"\nmembers = ' + json.dumps(sorted(clients))
        + '\n\n[profile.release]\nopt-level = 3\nlto = "thin"\n'
    )
    source = root.parents[1] / "source"
    shutil.copyfile(source / "Cargo.lock", root / "Cargo.lock")
    for name in clients:
        member = root / name
        (member / "src").mkdir(parents=True)
        app = "../../../source/experiments/wav-boundary"
        shutil.copyfile(source / "experiments/wav-boundary" / f"{name}.rs", member / "src/main.rs")
        feature = 'features = ["file"]\n' if name == "reader" else ""
        (member / "Cargo.toml").write_text(
            f'[package]\nname = "{name}"\nversion = "0.0.0"\nedition = "2024"\n'
            'rust-version = "1.98.0"\npublish = false\n\n'
            f'[dependencies.wav-sample-app]\npath = "{app}/{layout}"\n{feature}'
        )
        # A per-binary map avoids overwriting other link steps in a joint build.
        (member / "build.rs").write_text(
            'fn main() {\n'
            f'    println!("cargo::rustc-link-arg-bin={name}=-Wl,-Map={{}}/{name}.map", '
            'env!("CARGO_MANIFEST_DIR"));\n}\n'
        )


def versions(path):
    packages = tomllib.loads(path.read_text())["package"]
    return {(p["name"], p["version"], p["source"], p.get("checksum"))
            for p in packages if "source" in p}


def record(folder, name, args, env, *, allow_missing=False):
    result = subprocess.run(args, cwd=folder, env=env, capture_output=True, check=False)
    (folder / f"{name}.stdout").write_bytes(result.stdout)
    (folder / f"{name}.stderr").write_bytes(result.stderr)
    with (folder / "commands.jsonl").open("a") as log:
        print(json.dumps({"name": name, "args": args, "exit": result.returncode}), file=log)
    if result.returncode:
        if allow_missing and result.returncode == 101:
            for line in (result.stderr + b"\n" + result.stdout).splitlines():
                if b"/format-wav/" in line and b"os error 2" in line:
                    return None
            # Cargo reports missing dependency manifests in two separate causes.
            error = result.stderr.decode(errors="replace")
            if "/format-wav/Cargo.toml" in error and error.rstrip().endswith("(os error 2)"):
                return None
        raise RuntimeError(f"{folder}/{name} failed ({result.returncode}), check its logs")
    return result.stdout


def run_client(folder, name, fixtures, expected, env):
    install = folder / "install" / name
    install.mkdir(parents=True)
    executable = install / name
    shutil.copy2(folder / "target/release" / name, executable)
    (install / "binary.sha256").write_text(digest(executable) + "\n")
    trace = dict(env, LD_DEBUG="libs")
    if name == "reader":
        for kind in ("short", "padded"):
            for limit in ("512", "1001"):
                label = f"{kind}-{limit}"
                output = install / f"{label}.f32"
                paths = [str(fixtures / f"{kind}.{s}") for s in ("truncated", "partial", "intact")]
                stdout = record(install, label, [str(executable), limit, *paths, str(output)], trace)
                if stdout != b"reader ok\n" or output.read_bytes() != expected:
                    raise RuntimeError(f"Incorrect reader output in {output}")
    else:
        stdout = record(install, name, [str(executable)], trace)
        if stdout != f"{name} ok\n".encode():
            raise RuntimeError(f"Incorrect client output in {install}")


def build(folder, clients, env, reduced, fixtures, expected, locked):
    # Let Cargo prune the seed lock for this root before freezing the graph.
    env = dict(env, CARGO_TARGET_DIR=str(folder / "target"))
    selection = [arg for client in clients for arg in ("-p", client)]
    steps = (
        ("metadata", ["metadata", "--offline", "--format-version", "1"]),
        ("tree", ["tree", "--frozen", "-e", "normal,build,features", *selection]),
        ("build", ["build", "--frozen", "--release", "-j1", "-vv",
                   "--message-format=json", *selection]),
    )
    for step, args in steps:
        if record(folder, step, ["cargo", *args], env, allow_missing=reduced) is None:
            return f"decoder source required at {step}"
        if step == "metadata" and not versions(folder / "Cargo.lock") <= locked:
            raise RuntimeError(f"Dependency drift in {folder}/Cargo.lock")
    if reduced and "reader" in clients:
        raise RuntimeError(f"Reader unexpectedly built without WAV sources in {folder}")
    for name in clients:
        run_client(folder, name, fixtures, expected, env)
    return "passed"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", metavar="NEW_DIRECTORY", type=Path)
    out = parser.parse_args().directory.absolute()
    if out.resolve().is_relative_to(ROOT):
        parser.error("choose a new directory outside the checkout")
    out.mkdir(mode=0o700)
    out = out.resolve()
    env = {k: os.environ[k] for k in ("HOME", "PATH", "RUSTUP_HOME", "RUSTUP_TOOLCHAIN",
                                     "CARGO_HOME", "LD_LIBRARY_PATH") if k in os.environ}
    env.update(CARGO_NET_OFFLINE="true", CARGO_BUILD_JOBS="1", LC_ALL="C", TMPDIR=str(out))
    for tool in ("cargo", "rustc"):
        version = record(out, tool, [tool, "-Vv"], env)
        if not version.startswith(f"{tool} 1.98.0 ".encode()):
            raise RuntimeError(f"Expected {tool} 1.98.0, got {version.splitlines()[0]!r}")

    fixtures = out / "inputs"
    samples = inputs(fixtures)
    (out / "inputs.json").write_text(json.dumps(inventory(out, fixtures.iterdir()), indent=2) + "\n")
    locked = versions(ROOT / "Cargo.lock")
    cases = {name: (name,) for name in CLIENTS}
    summary = out / "results.tsv"
    summary.write_text("root\tresult\n")

    def report(folder, outcome):
        line = f"{folder.relative_to(out)}\t{outcome}"
        print(line, flush=True)
        with summary.open("a") as f:
            print(line, file=f)

    for reduced in (False, True):
        base = out / "reduced" if reduced else out
        src = base / "source"
        snapshot(src, reduced)
        hashes = inventory(base, src.rglob("*"))
        (base / "sources.json").write_text(json.dumps(hashes, indent=2) + "\n")
        # Resolve the declared workspace separately from the external consumer.
        workspace = record(src, "workspace", ["cargo", "metadata", "--offline", "--no-deps",
                                                "--format-version", "1"], env, allow_missing=reduced)
        report(src, "missing workspace member" if workspace is None else "workspace resolved")
        for layout in LAYOUTS:
            runs = cases if reduced else dict(cases, joint=CLIENTS, reverse=CLIENTS[::-1])
            for case, clients in runs.items():
                folder = base / layout / case
                external(folder, layout, clients)
                report(folder, build(folder, clients, env, reduced, fixtures, samples, locked))


if __name__ == "__main__":
    main()
