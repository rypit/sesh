#!/usr/bin/env python3
"""The executor's npm dependencies, checked like cargo-deny checks the Rust
ones (issue #38). The executor runs model-written code (ADR 0004), so its
runtime's supply chain matters.

- licences: every package in executor/package-lock.json has a licence on
  deny.toml's allow-list (read from the lockfile, offline);
- node: package.json's `engines.node` names the Node major the executor
  image builds with (deploy/sesh.Dockerfile);
- advisories: `npm audit` finds no high or critical advisory in any
  package, dev ones included: workerd is a dev dependency, and its binary
  is the executor's runtime. An advisory with no fix yet can be waived in
  executor/audit-ignore.toml, with a reason and an expiry date.

Usage: scripts/npm-check.py [--offline]   (--offline skips the advisories)
"""

import datetime
import json
import re
import subprocess
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
EXECUTOR = ROOT / "executor"
FAIL_AT = {"high", "critical"}


def allowed_licences() -> set[str]:
    deny = tomllib.loads((ROOT / "deny.toml").read_text())
    return set(deny["licenses"]["allow"])


def licence_ok(expr: str, allow: set[str]) -> bool:
    """An SPDX expression: `A OR B` needs one side allowed, `A AND B` both."""
    expr = expr.strip()
    if expr.startswith("(") and expr.endswith(")"):
        expr = expr[1:-1]
    if " OR " in expr:
        return any(licence_ok(e, allow) for e in expr.split(" OR "))
    if " AND " in expr:
        return all(licence_ok(e, allow) for e in expr.split(" AND "))
    return expr in allow


def check_licences(lock: dict) -> list[str]:
    allow = allowed_licences()
    problems = []
    for path, pkg in lock["packages"].items():
        if not path:
            continue
        name = path.removeprefix("node_modules/")
        lic = pkg.get("license")
        if not lic:
            problems.append(f"{name}: no licence in the lockfile")
        elif not licence_ok(lic, allow):
            problems.append(f"{name}: licence {lic} is not in deny.toml's allow-list")
    return problems


def check_node(package: dict) -> list[str]:
    dockerfile = (ROOT / "deploy" / "sesh.Dockerfile").read_text()
    m = re.search(r"^FROM node:(\d+)-", dockerfile, re.M)
    if not m:
        return ["deploy/sesh.Dockerfile has no node image"]
    image = m.group(1)
    want = f">={image} <{int(image) + 1}"
    got = package.get("engines", {}).get("node")
    if got != want:
        return [
            f'executor/package.json engines.node is {got!r}; the image uses Node {image}, so it should be "{want}"'
        ]
    return []


def waivers(today: datetime.date) -> tuple[dict[str, str], list[str]]:
    path = EXECUTOR / "audit-ignore.toml"
    if not path.exists():
        return {}, []
    out, problems = {}, []
    for w in tomllib.loads(path.read_text()).get("ignore", []):
        adv, reason, until = w.get("id"), w.get("reason"), w.get("until")
        if not (adv and reason and isinstance(until, datetime.date)):
            problems.append(f"audit-ignore.toml: {w} needs an id, a reason and an until date")
        elif until < today:
            problems.append(f"audit-ignore.toml: the waiver for {adv} expired on {until}")
        else:
            out[adv] = reason
    return out, problems


def check_advisories() -> list[str]:
    run = subprocess.run(
        ["npm", "audit", "--package-lock-only", "--json"],
        cwd=EXECUTOR,
        capture_output=True,
        text=True,
    )
    try:
        report = json.loads(run.stdout)
    except json.JSONDecodeError:
        return [f"npm audit gave no report: {run.stderr.strip()[:300]}"]
    if "error" in report:
        return [f"npm audit failed: {report['error'].get('summary', report['error'])}"]
    waived, problems = waivers(datetime.date.today())
    used = set()
    for name, v in report.get("vulnerabilities", {}).items():
        for via in v.get("via", []):
            # A string names another vulnerable package; its own entry counts.
            if not isinstance(via, dict) or via.get("severity") not in FAIL_AT:
                continue
            adv = via.get("url", "").rsplit("/", 1)[-1] or str(via.get("source"))
            if adv in waived:
                used.add(adv)
                continue
            problems.append(f"{name}: {via['severity']} advisory {adv}: {via.get('title', '')}")
    for adv in sorted(set(waived) - used):
        print(f"note: audit-ignore.toml waives {adv}, which npm audit no longer reports")
    return problems


def main() -> int:
    offline = "--offline" in sys.argv[1:]
    lock = json.loads((EXECUTOR / "package-lock.json").read_text())
    package = json.loads((EXECUTOR / "package.json").read_text())
    problems = check_licences(lock) + check_node(package)
    if not offline:
        problems += check_advisories()
    for p in problems:
        print(f"npm-check: {p}", file=sys.stderr)
    if not problems:
        n = len(lock["packages"]) - 1
        print(f"npm-check: {n} packages ok" + (" (advisories skipped)" if offline else ""))
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
