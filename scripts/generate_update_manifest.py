#!/usr/bin/env python3
"""Generate the todoist Native update manifest.

The schema is deliberately close to Tauri's static updater manifest, with the
extra fields this project needs (`sha256`, `size`, `install`, `minimum_version`).
Every artifact must have a detached minisign signature; generation fails if one
is missing.

See scripts/generate-update-manifest.sh for the documented wrapper.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import re
import subprocess
import sys
from datetime import datetime, timezone
from pathlib import Path
from typing import NoReturn

SEMVER_RE = re.compile(r"^[0-9]+\.[0-9]+\.[0-9]+(?:[-+][0-9A-Za-z.-]+)?$")
TARGET_RE = re.compile(r"^(?:darwin|macos|windows|linux)-[a-z0-9_]+(?:-[a-z0-9_]+)*$")

INSTALL_BY_SUFFIX = (
    (".app.zip", "macos-app-zip"),
    (".dmg", "macos-dmg"),
    (".app.tar.gz", "macos-app-tar"),
    ("-setup.exe", "windows-nsis"),
    (".msi", "windows-msi"),
    (".AppImage", "appimage"),
    (".deb", "deb"),
    (".rpm", "rpm"),
)


def fail(message: str) -> NoReturn:
    print(f"error: {message}", file=sys.stderr)
    raise SystemExit(1)


def parse_pair(value: str, what: str) -> tuple[str, str]:
    if "=" not in value:
        fail(f"{what} must be TARGET=PATH, got: {value}")
    target, path = value.split("=", 1)
    target = target.strip()
    path = path.strip()
    if not TARGET_RE.match(target):
        fail(f"invalid target key '{target}' (expected e.g. linux-x86_64)")
    if not path:
        fail(f"empty path for {what} '{target}'")
    return target, path


def infer_install(path: Path) -> str:
    name = path.name
    for suffix, install in INSTALL_BY_SUFFIX:
        if name.endswith(suffix):
            return install
    fail(
        f"cannot infer install kind for {name}; pass --install TARGET=KIND "
        f"(known: {', '.join(kind for _, kind in INSTALL_BY_SUFFIX)})"
    )


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def read_text(path: Path) -> str:
    try:
        return path.read_text(encoding="utf-8")
    except UnicodeDecodeError:
        fail(f"{path} is not valid UTF-8")


def verify_minisign(public_key: Path, artifact: Path, signature: Path) -> None:
    try:
        result = subprocess.run(
            [
                "minisign",
                "-V",
                "-p",
                str(public_key),
                "-m",
                str(artifact),
                "-x",
                str(signature),
            ],
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
        )
    except FileNotFoundError:
        fail("minisign was not found in PATH; install minisign or omit --public-key")
    if result.returncode != 0:
        fail(
            f"minisign verification failed for {artifact}:\n"
            f"{result.stdout}{result.stderr}".rstrip()
        )


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--version", required=True, help="release version, e.g. 0.1.0")
    parser.add_argument("--output", required=True, help="path to write update.json")
    parser.add_argument(
        "--url-base",
        required=True,
        help="base URL where the artifacts are published, e.g. a GitHub release download URL",
    )
    parser.add_argument(
        "--artifact",
        action="append",
        default=[],
        metavar="TARGET=PATH",
        help="artifact for a manifest target; repeat for each target",
    )
    parser.add_argument(
        "--signature",
        action="append",
        default=[],
        metavar="TARGET=PATH",
        help="explicit detached minisign signature; defaults to <artifact>.minisig",
    )
    parser.add_argument(
        "--install",
        action="append",
        default=[],
        metavar="TARGET=KIND",
        help="override the inferred install kind",
    )
    parser.add_argument(
        "--pub-date", default="", help="RFC 3339 timestamp; defaults to now (UTC)"
    )
    parser.add_argument(
        "--notes", default="", help="short release notes for the banner"
    )
    parser.add_argument(
        "--notes-file", default="", help="read release notes from a file"
    )
    parser.add_argument("--notes-url", default="", help="URL to the full changelog")
    parser.add_argument(
        "--minimum-version",
        default="",
        help="running versions below this are mandatory updates; omit for a non-mandatory release",
    )
    parser.add_argument("--channel", default="stable", choices=("stable", "beta"))
    parser.add_argument(
        "--critical", action="store_true", help="mark the update as critical"
    )
    parser.add_argument(
        "--public-key",
        default="",
        help="verify every signature with this minisign public key file",
    )
    args = parser.parse_args()

    if not SEMVER_RE.match(args.version):
        fail(f"--version is not a semantic version: {args.version}")

    if args.notes and args.notes_file:
        fail("use either --notes or --notes-file, not both")
    notes = args.notes
    if args.notes_file:
        notes = read_text(Path(args.notes_file)).strip()

    minimum_version = args.minimum_version or None
    if minimum_version is not None and not SEMVER_RE.match(minimum_version):
        fail(f"--minimum-version is not a semantic version: {minimum_version}")

    if not args.artifact:
        fail("at least one --artifact TARGET=PATH is required")

    artifacts: dict[str, Path] = {}
    for value in args.artifact:
        target, path = parse_pair(value, "--artifact")
        if target in artifacts:
            fail(f"duplicate --artifact target: {target}")
        artifact = Path(path)
        if not artifact.is_file():
            fail(f"artifact not found: {artifact}")
        if artifact.stat().st_size == 0:
            fail(f"artifact is empty: {artifact}")
        artifacts[target] = artifact

    signatures: dict[str, Path] = {}
    for value in args.signature:
        target, path = parse_pair(value, "--signature")
        signature = Path(path)
        if not signature.is_file():
            fail(f"signature not found: {signature}")
        signatures[target] = signature

    install_overrides: dict[str, str] = {}
    for value in args.install:
        target, kind = parse_pair(value, "--install")
        install_overrides[target] = kind

    unknown_targets = set(signatures) - set(artifacts)
    if unknown_targets:
        fail(
            f"--signature targets without an artifact: {', '.join(sorted(unknown_targets))}"
        )
    unknown_targets = set(install_overrides) - set(artifacts)
    if unknown_targets:
        fail(
            f"--install targets without an artifact: {', '.join(sorted(unknown_targets))}"
        )

    public_key = Path(args.public_key) if args.public_key else None
    if public_key is not None and not public_key.is_file():
        fail(f"public key not found: {public_key}")

    platforms: dict[str, dict[str, object]] = {}

    for target in sorted(artifacts):
        artifact = artifacts[target]
        signature = signatures.get(target)
        if signature is None:
            for candidate in (
                artifact.with_name(artifact.name + ".minisig"),
                artifact.with_name(artifact.name + ".sig"),
            ):
                if candidate.is_file():
                    signature = candidate
                    break
        if signature is None:
            fail(
                f"missing minisign signature for {target}: expected "
                f"{artifact}.minisig or pass --signature {target}=PATH"
            )
        if public_key is not None:
            verify_minisign(public_key, artifact, signature)
        signature_text = read_text(signature).replace("\r\n", "\n").rstrip("\n")

        install = install_overrides.get(target) or infer_install(artifact)
        platforms[target] = {
            "url": f"{args.url_base.rstrip('/')}/{artifact.name}",
            "size": artifact.stat().st_size,
            "sha256": sha256_file(artifact),
            "signature": signature_text,
            "install": install,
        }

    pub_date = args.pub_date
    if not pub_date:
        pub_date = (
            datetime.now(timezone.utc)
            .replace(microsecond=0)
            .isoformat()
            .replace("+00:00", "Z")
        )

    manifest = {
        "schema": 1,
        "channel": args.channel,
        "version": args.version,
        "pub_date": pub_date,
        "notes": notes,
        "notes_url": args.notes_url or None,
        "minimum_version": minimum_version,
        "critical": args.critical,
        "platforms": platforms,
    }

    output = Path(args.output)
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
    print(f"wrote {output} ({len(platforms)} signed target(s))")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
