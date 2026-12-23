"""Guard the release tag and allow retries after partial publication."""
import json
import os
from pathlib import Path
import tomllib
from urllib.error import HTTPError
from urllib.request import urlopen

workspace = tomllib.loads(Path("Cargo.toml").read_text(encoding="utf-8"))
version = workspace["workspace"]["package"]["version"]
if os.environ["GITHUB_REF_NAME"] != "v" + version:
    raise SystemExit("Tag must match the Cargo workspace version")
if workspace["dependencies"]["excel-draw-core"] != "=" + version:
    raise SystemExit("CLI must pin the matching core version")
with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as out:
    print(f"version={version}", file=out)
    for key, crate in (("core", "excel-draw-core"), ("cli", "excel-draw")):
        try:
            with urlopen(f"https://index.crates.io/ex/ce/{crate}", timeout=30) as response:
                entries = [json.loads(line) for line in response]
        except HTTPError as error:
            if error.code != 404:
                raise
            entries = []
        release = next((r for r in entries if r["vers"] == version), None)
        if release and release["yanked"]:
            raise SystemExit(f"{crate} {version} is yanked")
        action = "skip" if release else "publish"
        print(crate, version, action)
        print(f"{key}={action}", file=out)
