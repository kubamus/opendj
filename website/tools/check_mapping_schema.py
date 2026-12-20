#!/usr/bin/env python3
"""Checks the controller mapping schemas and their examples.

Validates website/schema/controller-mapping/<version>/examples/*.opendj-device
against device.json and *.opendj-mapping against mapping.json, and checks
that every control a mapping names is in its device file. The bundled
device files (res/controllers/devices) are checked against version 2. Runs in the
Website workflow.

Usage: check_mapping_schema.py <repo root>
"""

import json
import sys
from pathlib import Path

from jsonschema import Draft202012Validator
from referencing import Registry, Resource


def main(root: Path) -> int:
    failed = 0
    for folder in sorted((root / "website/schema/controller-mapping").iterdir()):
        if not folder.is_dir():
            continue
        schemas = {n: json.loads((folder / f"{n}.json").read_text()) for n in ("device", "mapping")}
        for s in schemas.values():
            Draft202012Validator.check_schema(s)
        registry = Registry().with_resources(
            [(s["$id"], Resource.from_contents(s)) for s in schemas.values()]
        )
        validators = {
            n: Draft202012Validator(s, registry=registry) for n, s in schemas.items()
        }
        devices = {}
        examples = sorted((folder / "examples").glob("*"))
        for path in examples:
            kind = "device" if path.suffix == ".opendj-device" else "mapping"
            doc = json.loads(path.read_text())
            errors = sorted(validators[kind].iter_errors(doc), key=lambda e: list(e.path))
            for e in errors:
                print(f"{path.relative_to(root)}: {'/'.join(map(str, e.path)) or '(top)'}: {e.message}")
            failed += len(errors)
            if kind == "device":
                devices[doc["name"]] = doc
        for path in examples:
            if path.suffix != ".opendj-mapping":
                continue
            doc = json.loads(path.read_text())
            device = devices.get(doc.get("device", ""))
            if not device:
                continue
            known = set(device["controls"])
            named = [r.get("control") for r in doc.get("rows", []) + doc.get("lights", [])]
            for m in doc.get("modifiers", {}).values():
                named += [m.get("control"), m.get("next"), m.get("prev")] + m.get("controls", [])
            for c in sorted({n for n in named if n and n not in known}):
                print(f"{path.relative_to(root)}: control '{c}' is not in device '{device['name']}'")
                failed += 1
        print(f"{folder.name}: {len(examples)} examples checked")
        if folder.name == "2":
            bundled = sorted((root / "res/controllers/devices").glob("*.opendj-device"))
            for path in bundled:
                doc = json.loads(path.read_text())
                for e in validators["device"].iter_errors(doc):
                    print(f"{path.relative_to(root)}: {'/'.join(map(str, e.path)) or '(top)'}: {e.message}")
                    failed += 1
            print(f"{folder.name}: {len(bundled)} bundled device files checked")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main(Path(sys.argv[1] if len(sys.argv) > 1 else ".")))
