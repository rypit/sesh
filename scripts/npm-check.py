#!/usr/bin/env python3
"""The npm dependencies of sesh's two untrusted JavaScript packages, the
executor (ADR 0004) and the agent runtime (specs/019, ADR 0027), checked
like cargo-deny checks the Rust ones (issue #38). Both run untrusted
code, so their supply chain matters. The card screenshots' tool
(scripts/card-gallery, specs/035 FR-030) is checked the same way.

- licences: every package in each package-lock.json has a licence on
  deny.toml's allow-list (read from the lockfile, offline);
- node: each package.json's `engines.node` names the Node major the
  images build with (deploy/sesh.Dockerfile);
- playwright (card-gallery only): the Makefile's Playwright image is
  the version the lockfile pins, so the browser and its driver match;
- imports (runtime only): every module runtime/src imports is on an
  allowlist, so none of the Agents SDK's optional tool modules (browser,
  web fetch, skills, channels...) can be used (specs/019 research.md R5);
- advisories: `npm audit` finds no high or critical advisory in any
  package, dev ones included: workerd is a dev dependency, and its binary
  runs both packages. An advisory with no fix yet can be waived in the
  package's audit-ignore.toml, with a reason and an expiry date.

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
PACKAGES = [ROOT / "executor", ROOT / "runtime", ROOT / "scripts" / "card-gallery"]
RUNTIME_SRC = ROOT / "runtime" / "src"
# What the runtime's own code may import (specs/019 research.md R5).
RUNTIME_IMPORTS = {
    "agents",
    "agents/mcp",
    "ai",
    "@ai-sdk/openai-compatible",
    "zod",
    "cloudflare:workers",
}
IMPORT_RE = re.compile(r"""(?:^|\s)(?:import|export)\b[^'"]*?from\s*['"]([^'"]+)['"]|import\s*\(\s*['"]([^'"]+)['"]|^\s*import\s*['"]([^'"]+)['"]""", re.M)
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


def check_imports(src: Path = RUNTIME_SRC) -> list[str]:
    problems = []
    for f in sorted(src.rglob("*.js")):
        if "shims" in f.relative_to(src).parts:
            continue
        for m in IMPORT_RE.finditer(f.read_text()):
            spec = next(g for g in m.groups() if g)
            if spec.startswith("."):
                continue
            if spec not in RUNTIME_IMPORTS:
                problems.append(f"{f.relative_to(ROOT)} imports {spec!r}, which the runtime may not use")
    return problems


def check_node(package: dict, name: str) -> list[str]:
    dockerfile = (ROOT / "deploy" / "sesh.Dockerfile").read_text()
    m = re.search(r"^FROM node:(\d+)-", dockerfile, re.M)
    if not m:
        return ["deploy/sesh.Dockerfile has no node image"]
    image = m.group(1)
    want = f">={image} <{int(image) + 1}"
    got = package.get("engines", {}).get("node")
    if got != want:
        return [
            f'{name}/package.json engines.node is {got!r}; the image uses Node {image}, so it should be "{want}"'
        ]
    return []


def check_playwright_image(lock: dict) -> list[str]:
    pinned = lock["packages"].get("node_modules/playwright", {}).get("version")
    m = re.search(r"^PLAYWRIGHT_IMAGE\s*:?=\s*mcr\.microsoft\.com/playwright:v([^-@\s]+)-noble@sha256:[0-9a-f]{64}$", (ROOT / "Makefile").read_text(), re.M)
    if not m:
        return ["the Makefile has no PLAYWRIGHT_IMAGE pinned by digest"]
    if m.group(1) != pinned:
        return [f"the Makefile's Playwright image is v{m.group(1)}; the lockfile pins playwright {pinned}"]
    return []


def waivers(pkg: Path, today: datetime.date) -> tuple[dict[str, str], list[str]]:
    path = pkg / "audit-ignore.toml"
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


def check_advisories(pkg: Path) -> list[str]:
    run = subprocess.run(
        ["npm", "audit", "--package-lock-only", "--json"],
        cwd=pkg,
        capture_output=True,
        text=True,
    )
    try:
        report = json.loads(run.stdout)
    except json.JSONDecodeError:
        return [f"npm audit gave no report: {run.stderr.strip()[:300]}"]
    if "error" in report:
        return [f"npm audit failed: {report['error'].get('summary', report['error'])}"]
    waived, problems = waivers(pkg, datetime.date.today())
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
            problems.append(f"{pkg.name}: {name}: {via['severity']} advisory {adv}: {via.get('title', '')}")
    for adv in sorted(set(waived) - used):
        print(f"note: audit-ignore.toml waives {adv}, which npm audit no longer reports")
    return problems


def main() -> int:
    offline = "--offline" in sys.argv[1:]
    problems, n = [], 0
    for pkg in PACKAGES:
        lock = json.loads((pkg / "package-lock.json").read_text())
        package = json.loads((pkg / "package.json").read_text())
        problems += [f"{pkg.name}: {p}" for p in check_licences(lock)]
        problems += check_node(package, pkg.name)
        if pkg.name == "card-gallery":
            problems += [f"{pkg.name}: {p}" for p in check_playwright_image(lock)]
        if not offline:
            problems += check_advisories(pkg)
        n += len(lock["packages"]) - 1
    problems += check_imports()
    for p in problems:
        print(f"npm-check: {p}", file=sys.stderr)
    if not problems:
        print(f"npm-check: {n} packages ok" + (" (advisories skipped)" if offline else ""))
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
