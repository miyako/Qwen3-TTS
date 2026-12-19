#!/usr/bin/env python3
"""Speak a sentence through examples/speech, a real host project.

The demo stages the example project with the working component, runs its
`Speak` startup method in headless tool4d and reports the resulting WAV. It is a
runtime smoke test of the installed API, not a package acceptance run: use
`accept_local.py` for the compiled-component gates.
"""
import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import uuid

ROOT = Path(__file__).resolve().parents[1]


def _json(path):
    return json.loads(Path(path).read_text(encoding="utf-8"))


def _no_symlinks(path):
    path = Path(path).absolute()
    if any(parent.is_symlink() for parent in (path, *path.parents)):
        raise ValueError("demo inputs must not traverse symlinks: " + str(path))


def demo(root, tool4d, component=None, text=None, language="English",
         speaker="Vivian", cache=None, keep=None):
    root = Path(root).resolve()
    config = _json(root / "template.json")
    if not config["initialized"]:
        raise ValueError("initialize the destination before running the demo")
    example = root / "examples" / "speech"
    source = Path(component).absolute() if component is not None else root / "component" / config["repository"]
    for path in (example, source):
        _no_symlinks(path)
        if not path.is_dir():
            raise ValueError("missing demo input: " + str(path))
    build = root / "build"
    build.mkdir(exist_ok=True)
    staging = build / ("speech demo " + uuid.uuid4().hex)
    staging.mkdir()
    try:
        host = staging / "Speech Demo"
        shutil.copytree(example, host,
                        ignore=shutil.ignore_patterns("DerivedData", "userPreferences.*", "Data", "Logs"))
        (host / "environment4d.json").unlink(missing_ok=True)
        package = host / "Components" / (config["repository"] + ".4dbase")
        shutil.copytree(source, package,
                        ignore=shutil.ignore_patterns("DerivedData", "userPreferences.*", "Data", "Logs"))
        platform = "Windows" if os.name == "nt" else "macOS"
        executable = package / "Resources" / "bin" / platform / (config["cli"] + (".exe" if os.name == "nt" else ""))
        if not executable.is_file():
            raise ValueError("the component has no native CLI resource; run scripts/build_cli.py and stage it")
        output = host / "speech output.wav"
        status = host / "speech status.json"
        request = host / "speech request.json"
        payload = {
            "status": str(status),
            "output": str(output),
            "target": "Windows-x64" if os.name == "nt" else "macOS-universal",
            "text": text or "Hello from the Qwen3-TTS 4D component. This audio was generated locally.",
            "language": language,
            "speaker": speaker,
            "cacheFolder": str(cache or ""),
        }
        request.write_text(json.dumps(payload, ensure_ascii=False) + "\n", encoding="utf-8")
        subprocess.run([str(Path(tool4d).resolve()), str(host / "Project" / "Qwen3TTS-Demo.4DProject"),
                        "--skip-onstartup", "--startup-method=Speak", "--dataless",
                        "--user-param=" + str(request)], check=True, timeout=1800)
        if not status.is_file():
            raise ValueError("the demo host did not write its status file")
        report = _json(status)
        if keep:
            destination = Path(keep).resolve()
            destination.parent.mkdir(parents=True, exist_ok=True)
            if output.is_file():
                shutil.copy2(output, destination)
                with destination.open("rb") as audio:
                    header = audio.read(12)
                if header[:4] != b"RIFF" or header[8:12] != b"WAVE":
                    raise ValueError("the demo produced a file that is not a RIFF/WAVE container")
                report["kept"] = str(destination)
                report["keptBytes"] = destination.stat().st_size
        return report
    finally:
        shutil.rmtree(staging)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, default=ROOT)
    parser.add_argument("--tool4d", type=Path, required=True)
    parser.add_argument("--component", type=Path, help="load this .4dbase instead of the source project")
    parser.add_argument("--text", help="sentence to speak")
    parser.add_argument("--language", default="English")
    parser.add_argument("--speaker", default="Vivian")
    parser.add_argument("--cache", type=Path, help="model cache folder; default is the platform folder")
    parser.add_argument("--keep", type=Path, help="copy the generated WAV here")
    args = parser.parse_args()
    try:
        report = demo(args.root, args.tool4d, args.component, args.text,
                      args.language, args.speaker, args.cache, args.keep)
    except (ValueError, OSError, subprocess.SubprocessError) as error:
        print(f"speech demo failed: {error}", file=sys.stderr)
        return 1
    print(json.dumps(report, indent=2, ensure_ascii=False))
    return 0 if report.get("success") else 1


if __name__ == "__main__":
    sys.exit(main())
