#!/usr/bin/env python3
"""Other people's skills, fetched at the commit a sesh skill pins (ADR 0106).

  fetch <skill> [--from DIR]   fetch what .claude/skills/<skill>/pin names
                               into target/pinned-skills/<skill>/; with
                               --from, from a local clone instead of GitHub
  selftest                     the pin's and the fetch's refusals, on fixture
                               repositories; no network

A pin names a repository, one whole commit and the paths taken from it
(specs/110, contracts/pin.md). The fetch reads those paths' files from the
commit's objects, never checking it out, so no hook, filter or link of the
upstream's is acted on, and writes each as a plain file. It refuses a link,
a nested repository, a missing path and any commit but the pin's, and then
leaves no fetched folder for that skill. It runs nothing it fetched.

Run with `python3 -I`. Standard library only.
"""

import argparse
import os
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SKILLS = ROOT / ".claude" / "skills"
DEST = ROOT / "target" / "pinned-skills"

# More than any skill set sesh pins holds (the largest: 270 files, 1.6 MB).
MAX_FILES = 2000
MAX_BYTES = 20 * 1024 * 1024


class Refused(Exception):
    """A pin or a fetch that is not let through; its text says why."""


# ------------------------------------------------------------------- the pin

REPOSITORY = re.compile(r"[A-Za-z0-9][A-Za-z0-9_.-]*/[A-Za-z0-9][A-Za-z0-9_.-]*")
COMMIT = re.compile(r"[0-9a-f]{40}")
PART = re.compile(r"[A-Za-z0-9_.-]+")


def check_path(path):
    """A path of the upstream tree: relative, and going nowhere else."""
    parts = path.split("/")
    for part in parts:
        if part in ("", ".", "..", ".git", ".pin") or not PART.fullmatch(part):
            raise Refused(f"the path {path!r} is not a plain path inside the repository")
    return path


def read_pin(text):
    """A pin's fields (data-model.md "Pin"), or Refused."""
    repository, commit, paths = None, None, []
    for number, line in enumerate(text.splitlines(), 1):
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        key, sep, value = line.partition("=")
        if not sep:
            raise Refused(f"line {number} is not key=value")
        if key == "repository":
            if repository is not None:
                raise Refused("the pin names two repositories")
            if not REPOSITORY.fullmatch(value) or ".." in value:
                raise Refused(f"the repository {value!r} is not owner/name")
            repository = value
        elif key == "commit":
            if commit is not None:
                raise Refused("the pin names two commits")
            if not COMMIT.fullmatch(value):
                raise Refused("the pin must name a whole commit SHA, not a branch, a tag or a short hash")
            commit = value
        elif key == "path":
            paths.append(check_path(value))
        else:
            raise Refused(f"line {number}: the pin has no field {key!r}")
    if repository is None or commit is None or not paths:
        raise Refused("a pin names a repository, a commit and at least one path")
    for i, one in enumerate(paths):
        for j, other in enumerate(paths):
            if i != j and (one == other or one.startswith(other + "/")):
                raise Refused(f"the path {one!r} is listed twice or lies inside {other!r}")
    return {"repository": repository, "commit": commit, "paths": paths}


def skill_pin(skill):
    """The pin beside a sesh skill."""
    if not re.fullmatch(r"[a-z0-9][a-z0-9-]*", skill):
        raise Refused(f"{skill!r} is not a skill's name")
    file = SKILLS / skill / "pin"
    if not file.is_file():
        raise Refused(f".claude/skills/{skill}/ has no pin")
    return read_pin(file.read_text())


# ----------------------------------------------------------------- the fetch


def git(*args, cwd, binary=False):
    # A repository's own config can run commands (core.fsmonitor, hooks);
    # none of that is honoured here. The last setting lets a local clone
    # (--from) serve a commit that is not a branch's tip; GitHub does anyway.
    cmd = [
        "git",
        "-c", "core.fsmonitor=false",
        "-c", "core.hooksPath=/dev/null",
        "-c", "uploadpack.allowAnySHA1InWant=true",
        *args,
    ]
    env = dict(os.environ, GIT_TERMINAL_PROMPT="0")
    done = subprocess.run(cmd, cwd=cwd, env=env, capture_output=True, timeout=600)
    if done.returncode != 0:
        said = done.stderr.decode("utf-8", "replace").strip().splitlines()
        raise Refused(f"git {args[0]} failed: {said[-1] if said else done.returncode}")
    return done.stdout if binary else done.stdout.decode("utf-8", "replace")


def entries(repo, commit, path):
    """The files of the commit at a pinned path: (name, blob), or Refused."""
    listing = git("ls-tree", "-r", "-z", "--full-tree", commit, "--", path, cwd=repo, binary=True)
    found = []
    for entry in listing.split(b"\0"):
        if not entry:
            continue
        meta, _, raw = entry.partition(b"\t")
        mode, kind, sha = meta.decode().split()
        name = raw.decode("utf-8", "strict")
        if name != path and not name.startswith(path + "/"):
            raise Refused(f"{name!r} is not under the pinned path {path!r}")
        check_path(name)
        if mode == "120000":
            raise Refused(f"{name} is a link; a pinned path holds only files")
        if mode == "160000":
            raise Refused(f"{name} is a repository inside the repository")
        if kind != "blob" or mode not in ("100644", "100755"):
            raise Refused(f"{name} is not a plain file (mode {mode})")
        found.append((name, sha))
    if not found:
        raise Refused(f"the pinned commit has no {path}")
    return found


def remove(folder):
    if folder.is_symlink() or folder.is_file():
        folder.unlink()
    elif folder.exists():
        shutil.rmtree(folder)


def fetch(pin, dest, source=None):
    """Writes the pin's paths under dest, whole or not at all."""
    dest = Path(dest)
    staging = dest.parent / f".{dest.name}.new"
    url = str(source) if source else f"https://github.com/{pin['repository']}"
    commit = pin["commit"]
    try:
        remove(staging)
        staging.mkdir(parents=True)
        with tempfile.TemporaryDirectory() as repo:
            git("init", "-q", repo, cwd=repo)
            git("fetch", "-q", "--depth", "1", url, commit, cwd=repo)
            head = git("rev-parse", "FETCH_HEAD^{commit}", cwd=repo).strip()
            if head != commit:
                raise Refused(f"fetched {head}, not the pinned {commit}")
            files, size = 0, 0
            for path in pin["paths"]:
                for name, sha in entries(repo, commit, path):
                    data = git("cat-file", "blob", sha, cwd=repo, binary=True)
                    files, size = files + 1, size + len(data)
                    if files > MAX_FILES or size > MAX_BYTES:
                        raise Refused(f"the pinned paths hold more than {MAX_FILES} files or {MAX_BYTES} bytes")
                    target = staging / name
                    target.parent.mkdir(parents=True, exist_ok=True)
                    target.write_bytes(data)
                    # A plain file, whatever the upstream marked it.
                    target.chmod(0o644)
        (staging / ".pin").write_text(f"repository={pin['repository']}\ncommit={commit}\n")
        remove(dest)
        staging.rename(dest)
    except BaseException:
        # Nothing half-fetched, and no older copy to be read as the pin's.
        remove(staging)
        remove(dest)
        raise
    return files


# ------------------------------------------------------------------ selftest

G = ("-c", "user.name=selftest", "-c", "user.email=selftest@example.invalid", "-c", "commit.gpgsign=false")


def fixture(root):
    """A small upstream: two skills, a program, links, a nested repository."""
    repo = Path(root) / "upstream"
    (repo / "skills" / "a" / "sub").mkdir(parents=True)
    (repo / "skills" / "b").mkdir()
    (repo / "other").mkdir()
    (repo / "linked").mkdir()
    (repo / "LICENSE").write_text("a licence\n")
    (repo / "skills" / "a" / "SKILL.md").write_text("# a\n")
    (repo / "skills" / "a" / "sub" / "deep.md").write_bytes(b"deep\x00bytes\n")
    (repo / "skills" / "a" / "run.sh").write_text("#!/bin/sh\necho ran\n")
    (repo / "skills" / "a" / "run.sh").chmod(0o755)
    (repo / "skills" / "b" / "SKILL.md").write_text("# b\n")
    (repo / "other" / "notes.md").write_text("not pinned\n")
    os.symlink("LICENSE", repo / "CLAUDE.md")
    os.symlink("../LICENSE", repo / "linked" / "link.md")
    (repo / "linked" / "plain.md").write_text("plain\n")
    git("init", "-q", str(repo), cwd=str(repo))
    git("add", "-A", cwd=str(repo))
    git(*G, "commit", "-q", "-m", "one", cwd=str(repo))
    first = git("rev-parse", "HEAD", cwd=str(repo)).strip()
    git("update-index", "--add", "--cacheinfo", f"160000,{first},nested/inner", cwd=str(repo))
    git(*G, "commit", "-q", "-m", "two", cwd=str(repo))
    return repo, git("rev-parse", "HEAD", cwd=str(repo)).strip()


def pin_text(commit, *paths, repository="example/upstream"):
    return "\n".join(["# a pin", f"repository={repository}", f"commit={commit}", *[f"path={p}" for p in paths]]) + "\n"


def refuses(what):
    try:
        what()
    except Refused:
        return True
    return False


def selftest():
    sha = "0123456789abcdef0123456789abcdef01234567"
    cases = []

    def case(name, passed):
        cases.append((name, bool(passed)))

    good = read_pin(pin_text(sha, "LICENSE", "skills/a"))
    case("a pin gives its repository, commit and paths", good == {"repository": "example/upstream", "commit": sha, "paths": ["LICENSE", "skills/a"]})
    bad_pins = {
        "a branch as the commit": pin_text("main", "LICENSE"),
        "a tag as the commit": pin_text("v1.2.0", "LICENSE"),
        "a short hash": pin_text(sha[:12], "LICENSE"),
        "an upper-case hash": pin_text(sha.upper(), "LICENSE"),
        "a URL as the repository": pin_text(sha, "LICENSE", repository="https://github.com/example/upstream"),
        "a repository with no owner": pin_text(sha, "LICENSE", repository="upstream"),
        "an absolute path": pin_text(sha, "/etc/passwd"),
        "a path that climbs out": pin_text(sha, "skills/../../outside"),
        "a path with a dot part": pin_text(sha, "skills/./a"),
        "a path with an empty part": pin_text(sha, "skills//a"),
        "a path with a backslash": pin_text(sha, "skills\\a"),
        "a path into .git": pin_text(sha, ".git/config"),
        "the path .pin": pin_text(sha, ".pin"),
        "a path listed twice": pin_text(sha, "skills/a", "skills/a"),
        "a path inside another": pin_text(sha, "skills", "skills/a"),
        "an unknown key": pin_text(sha, "LICENSE") + "branch=main\n",
        "a line without =": pin_text(sha, "LICENSE") + "skills/a\n",
        "no path": pin_text(sha),
        "two commits": pin_text(sha, "LICENSE") + f"commit={sha}\n",
        "two repositories": pin_text(sha, "LICENSE") + "repository=example/other\n",
    }
    for name, text in bad_pins.items():
        case(f"refused: {name}", refuses(lambda text=text: read_pin(text)))
    case("refused: a skill's name that is a path", refuses(lambda: skill_pin("../vulnhunter")))
    case("refused: a skill with no pin", refuses(lambda: skill_pin("speckit-plan")))

    with tempfile.TemporaryDirectory() as tmp:
        repo, commit = fixture(tmp)
        dest = Path(tmp) / "out" / "skill"

        count = fetch(read_pin(pin_text(commit, "LICENSE", "skills/a")), dest, source=repo)
        case("fetched: the pinned files, byte for byte", count == 4
             and (dest / "LICENSE").read_text() == "a licence\n"
             and (dest / "skills" / "a" / "SKILL.md").read_text() == "# a\n"
             and (dest / "skills" / "a" / "sub" / "deep.md").read_bytes() == b"deep\x00bytes\n")
        case("fetched: a program is a plain file", (dest / "skills" / "a" / "run.sh").stat().st_mode & 0o777 == 0o644)
        case("fetched: nothing outside the pinned paths", not (dest / "skills" / "b").exists() and not (dest / "other").exists() and not (dest / "CLAUDE.md").exists())
        case("fetched: .pin says where it came from", (dest / ".pin").read_text() == f"repository=example/upstream\ncommit={commit}\n")
        case("fetched: no link and no staging folder left", not any(p.is_symlink() for p in dest.rglob("*")) and not (dest.parent / ".skill.new").exists())

        (dest / "stale.md").write_text("from an older pin\n")
        fetch(read_pin(pin_text(commit, "LICENSE")), dest, source=repo)
        case("fetched again: the folder is replaced whole", not (dest / "stale.md").exists() and not (dest / "skills").exists() and (dest / "LICENSE").exists())

        refusals = {
            "a commit the repository does not have": pin_text("0" * 39 + "1", "LICENSE"),
            "a path the commit does not have": pin_text(commit, "LICENSE", "skills/zzz"),
            "a link as the path": pin_text(commit, "CLAUDE.md"),
            "a link under the path": pin_text(commit, "linked"),
            "a repository inside the path": pin_text(commit, "nested"),
        }
        for name, text in refusals.items():
            fetch(read_pin(pin_text(commit, "LICENSE")), dest, source=repo)
            refused = refuses(lambda text=text: fetch(read_pin(text), dest, source=repo))
            case(f"refused: {name}, and no fetched folder is left", refused and not dest.exists() and not (dest.parent / ".skill.new").exists())

    failed = [name for name, passed in cases if not passed]
    for name, passed in cases:
        print(f"{'ok  ' if passed else 'FAIL'} {name}")
    if failed:
        raise SystemExit(f"{len(failed)} of {len(cases)} cases failed")
    print(f"ok ({len(cases)} cases)")


# ----------------------------------------------------------------------- cli


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    sub = parser.add_subparsers(dest="cmd", required=True)
    p = sub.add_parser("fetch")
    p.add_argument("skill")
    p.add_argument("--from", dest="source", type=Path)
    sub.add_parser("selftest")
    args = parser.parse_args()
    if args.cmd == "selftest":
        selftest()
        return
    try:
        pin = skill_pin(args.skill)
        dest = DEST / args.skill
        count = fetch(pin, dest, source=args.source)
    except Refused as refused:
        raise SystemExit(f"refused: {refused}")
    print(f"{pin['repository']} {pin['commit'][:12]}: {count} files")
    print(dest.relative_to(ROOT))


if __name__ == "__main__":
    main()
