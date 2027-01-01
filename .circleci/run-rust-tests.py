#!/usr/bin/env python3
import os
import re
import subprocess
import sys
import time
import xml.etree.ElementTree as ET


def main() -> int:
    if len(sys.argv) < 2:
        sys.stderr.write("usage: run-rust-tests.py <junit-output-path> <atom>...\n")
        return 2

    out_path = sys.argv[1]
    atoms = sys.argv[2:]
    os.makedirs(os.path.dirname(out_path) or ".", exist_ok=True)

    suite = ET.Element("testsuite", name="rust tests")
    total = 0
    failures = 0
    skipped = 0
    t0 = time.monotonic()
    exit_code = 0

    for atom in atoms:
        m_int = re.match(r"^crates/([^/]+)/tests/([^/]+)\.rs$", atom)
        m_lib = re.match(r"^crates/([^/]+)/src/(.+)\.rs$", atom)
        if m_int:
            crate, target = m_int.group(1), m_int.group(2)
            cmd = ["cargo", "test", "-p", crate, "--test", target, "--", "--nocapture"]
            classname = f"{crate}.{target}"
        elif m_lib:
            crate, rel = m_lib.group(1), m_lib.group(2)
            mod_filter = rel.replace("/", "::")
            if mod_filter.endswith("::mod"):
                mod_filter = mod_filter[:-5]
            cmd = ["cargo", "test", "-p", crate, "--lib", mod_filter, "--", "--nocapture"]
            classname = f"{crate}.{mod_filter}"
        else:
            continue

        start = time.monotonic()
        proc = subprocess.run(
            cmd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True
        )
        elapsed = time.monotonic() - start
        sys.stdout.write(proc.stdout)
        if proc.returncode != 0:
            exit_code = proc.returncode

        found = re.findall(r"^test (\S+) \.\.\. (ok|FAILED|ignored)$", proc.stdout, re.M)
        if not found and proc.returncode != 0:
            total += 1
            failures += 1
            tc = ET.SubElement(
                suite,
                "testcase",
                classname=classname,
                name="compile_or_run",
                file=atom,
                time=f"{elapsed:.3f}",
            )
            fail = ET.SubElement(tc, "failure", message=f"cargo test failed for {atom}")
            fail.text = proc.stdout[-4000:]
            continue

        per_test = elapsed / max(len(found), 1)
        for name, status in found:
            total += 1
            tc = ET.SubElement(
                suite,
                "testcase",
                classname=classname,
                name=name,
                file=atom,
                time=f"{per_test:.3f}",
            )
            if status == "FAILED":
                failures += 1
                fail = ET.SubElement(tc, "failure", message=f"{name} failed")
                fail.text = proc.stdout[-4000:]
            elif status == "ignored":
                skipped += 1
                ET.SubElement(tc, "skipped")

    suite.set("tests", str(total))
    suite.set("failures", str(failures))
    suite.set("skipped", str(skipped))
    suite.set("time", f"{time.monotonic() - t0:.3f}")
    ET.ElementTree(suite).write(out_path, encoding="utf-8", xml_declaration=True)
    return exit_code


if __name__ == "__main__":
    raise SystemExit(main())
