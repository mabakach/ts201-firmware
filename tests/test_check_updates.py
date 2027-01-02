#!/usr/bin/env python3
"""check_updates.py reports newer releases and open CVEs; report-issue.sh files them."""
import os
import pathlib
import subprocess
import sys
import tempfile

root = pathlib.Path(__file__).parent.parent
sys.path.insert(0, str(root / "scripts"))
sys.dont_write_bytecode = True
import check_updates as cu  # noqa: E402

# The pins are read from the files of this repository.
br, kernel = cu.current_versions((root / "build/Containerfile").read_text(),
                                 (root / "configs/ts201_defconfig").read_text())
assert br.count(".") >= 1 and br.startswith("20"), br
assert kernel.count(".") == 2, kernel


def releases(*versions):
    return {"releases": [{"moniker": "longterm", "version": v} for v in versions]}


# Long term support: only the February release of an odd year, e.g. 2025.02.
tags = ["2025.02", "2025.02.3", "2025.08", "2025.11.1", "2027.02-rc1"]
same = releases("6.18.71", "6.12.1")
assert cu.version_report("2025.02.3", "6.18.71", ["2025.02.3", "2024.11"], same) == ""
assert cu.version_report("2026.11", "6.18.71", tags + ["2026.11"], same) == ""

# A long term release: its point releases and the next long term series are news.
text = cu.version_report("2025.02.3", "6.18.71", tags + ["2025.02.10", "2025.02.4"],
                         releases("6.18.102", "6.12.1"))
assert "2025.02.10" in text and "6.18.102" in text, text
assert "2025.11" not in text, text
text = cu.version_report("2025.02.3", "6.18.71", tags + ["2027.02", "2027.05"], same)
assert "2027.02" in text and "2027.05" not in text, text

# Any other release is cared for until the next one: every newer one is news.
text = cu.version_report("2026.02.3", "6.18.71",
                         ["2026.02.3", "2026.08.3", "2026.11", "2027.02-rc1"], same)
assert "2026.11" in text and "keine Langzeitversion" in text, text
# The kernel series disappears from kernel.org when its support ends.
assert "nicht mehr" in cu.version_report("2025.02.3", "6.18.71", tags, releases("6.12.1"))
# An answer without the expected content must not look like "all up to date".
for bad_tags, bad_releases in (([], releases("6.18.71")), (tags, {"releases": []})):
    try:
        cu.version_report("2025.02.3", "6.18.71", bad_tags, bad_releases)
    except ValueError:
        pass
    else:
        raise AssertionError("empty answer accepted")


def vuln(cve, ref, score, state="exploitable"):
    return {"id": cve, "analysis": {"state": state}, "affects": [{"ref": ref}],
            "ratings": [{"score": score}]}


info = {"libopenssl": {"type": "target", "version": "3.5.1"},
        "linux": {"type": "target", "version": "6.18.71"},
        "host-python3": {"type": "host", "version": "3.13"}}
sbom = {"vulnerabilities": [
    vuln("CVE-2026-1", "libopenssl", 3.1), vuln("CVE-2026-2", "libopenssl", 9.8),
    vuln("CVE-2026-3", "linux", 7.8), vuln("CVE-2026-4", "linux", 5.5),
    vuln("CVE-2026-5", "host-python3", 9.9),
    vuln("CVE-2026-6", "libopenssl", 9.9, "resolved_with_pedigree"),
]}
text = cu.cve_report(sbom, info)
assert "libopenssl 3.5.1" in text, text
# Worst first; host tools are not on the device; fixed ones are not open.
assert text.index("CVE-2026-2") < text.index("CVE-2026-1"), text
assert "CVE-2026-5" not in text and "CVE-2026-6" not in text, text
# The kernel has too many to list: only high and critical, the rest counted.
assert "CVE-2026-3" in text and "CVE-2026-4" not in text and "1 weitere" in text, text
assert cu.cve_report({"vulnerabilities": []}, info) == ""
# GitHub refuses issue bodies over 65536 characters.
many = {"vulnerabilities": [vuln(f"CVE-2026-{n}", "libopenssl", 8.0) for n in range(5000)]}
assert len(cu.cve_report(many, info)) < 65536

# report-issue.sh: gh is replaced by a script that records its calls.
fake = """#!/bin/sh
echo "$1 $2" >> "$CALLS"
case "$1 $2" in
    "issue list") printf '%s' "$OPEN" ;;
    "issue view") cat "$BODY" ;;
esac
"""


def report(new: str, open_number: str, old: str = "") -> list:
    with tempfile.TemporaryDirectory() as tmp:
        tmp = pathlib.Path(tmp)
        (tmp / "gh").write_text(fake)
        (tmp / "gh").chmod(0o755)
        (tmp / "report").write_text(new)
        (tmp / "body").write_text(old)
        (tmp / "calls").write_text("")
        env = dict(os.environ, PATH=f"{tmp}:{os.environ['PATH']}", OPEN=open_number,
                   CALLS=str(tmp / "calls"), BODY=str(tmp / "body"))
        subprocess.run(["sh", root / "scripts/report-issue.sh", "Title", tmp / "report"],
                       env=env, check=True, capture_output=True)
        return (tmp / "calls").read_text().splitlines()[1:]


assert report("news\n", "") == ["issue create"]
assert report("news\n", "7", "news\n") == ["issue view"]
assert report("news\n", "7", "old\n") == ["issue view", "issue edit", "issue comment"]
assert report("", "7") == ["issue close"]
assert report("", "") == []
print("test_check_updates: PASS")
