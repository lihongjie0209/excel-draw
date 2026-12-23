"""Exercise packaged CLI resources, a native chart, and cached formula values."""
import json
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET
import zipfile
from pathlib import Path

cli = Path(sys.argv[1]).resolve(strict=True)
with tempfile.TemporaryDirectory() as tmp:
    def run(*args):
        return subprocess.check_output([cli, *args], cwd=tmp)

    run("skill", "install", "skills")
    run("spec", "--json")
    assets = Path(tmp) / "skills/excel-draw/assets"
    book = assets / "report.tsx"
    data = json.loads((assets / "sales.json").read_text(encoding="utf-8"))
    expected = sum(row["actual"] - row["cost"] for row in data)
    check = json.loads(run("check", book, "--strict"))
    assert check["calculation"]["evaluated"] == 14
    preview = json.loads(run("preview", book))
    assert [s["name"] for s in preview["sheets"]] == ["概览", "明细"]
    run("build", book, "-o", "report.xlsx")
    with zipfile.ZipFile(Path(tmp) / "report.xlsx") as z:
        assert "xl/charts/chart1.xml" in z.namelist()
        overview = ET.fromstring(z.read("xl/worksheets/sheet1.xml"))
        total = overview.find(".//{*}c[@r='J3']")
        assert total.find("{*}f") is not None
        assert float(total.findtext("{*}v")) == expected
    run("reverse", "report.xlsx", "-o", "roundtrip.tsx")
    run("build", "roundtrip.tsx", "-o", "roundtrip.xlsx")
    print(f"Validated two worksheets, chart, cached profit {expected}, and XLSX round-trip")
