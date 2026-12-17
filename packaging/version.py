"""Synchronize FluxScale versions without rewriting dependency versions."""
import argparse
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
STORE = "packaging/store/AppxManifest.xml"
PACKAGE = r'^name\s*=\s*"fluxscale-engine"\s+version\s*=\s*"([^"]+)"'
FIELDS = {
    "Cargo.toml": PACKAGE,
    "Cargo.lock": PACKAGE,
    "ui/FluxScale.csproj": r"<Version>([^<]+)</Version>",
    STORE: r'<Identity\b[^>]*\bVersion="([^"]+)"',
}


def numbers(version):
    if not re.fullmatch(r"(?:0|[1-9][0-9]{0,4})(?:\.(?:0|[1-9][0-9]{0,4})){2}", version):
        raise ValueError("Expected a release version such as 0.2.3")
    parts = list(map(int, version.split(".")))
    if max(parts) > 65535:
        raise ValueError("MSIX version components cannot exceed 65535")
    return parts


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("version", nargs="?", default="patch",
                        help="patch (default), minor, major, or vX.Y.Z")
    parser.add_argument("--dry-run", action="store_true", help="Preview changes")
    args = parser.parse_args()
    fields = {}
    for name, pattern in FIELDS.items():
        text = (ROOT / name).read_bytes().decode("utf-8")
        matches = list(re.finditer(pattern, text, re.MULTILINE))
        if len(matches) != 1:
            parser.error(f"Expected exactly one version in {name}")
        fields[name] = text, matches[0]

    current = fields["Cargo.toml"][1].group(1)
    parts = numbers(current)
    levels = ("major", "minor", "patch")
    if args.version in levels:
        i = levels.index(args.version)
        parts[i] += 1
        parts[i + 1:] = [0] * (2 - i)
        target = ".".join(map(str, parts))
    else:
        target = args.version.removeprefix("v")
    if numbers(target) < numbers(current):
        parser.error("Target version is older than the current version")

    changes = {}
    for name, (text, match) in fields.items():
        suffix = ".0" if name == STORE else ""
        old, new = match.group(1), target + suffix
        if old == new:
            continue
        if old != current + suffix:
            parser.error(f"Unexpected version in {name}: {old}")
        start, end = match.span(1)
        changes[ROOT / name] = text, text[:start] + new + text[end:]
        print(f"{name}: {old} -> {new}")
    if args.dry_run or not changes:
        print("No files written.")
        return

    written = []
    try:
        for path, (original, updated) in changes.items():
            with path.open("r+b") as stream:
                if stream.read() != original.encode():
                    raise ValueError(f"File changed during update: {path}")
                written.append(path)
                stream.seek(0)
                stream.write(updated.encode())
                stream.truncate()
    except (ValueError, OSError):
        for path in reversed(written):
            path.write_bytes(changes[path][0].encode())
        raise
    print(f"Updated FluxScale to v{target}. Remember to update CHANGELOG.md.")


if __name__ == "__main__":
    try:
        main()
    except (ValueError, OSError) as error:
        raise SystemExit(str(error))
