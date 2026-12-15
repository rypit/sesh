#!/usr/bin/env bash
# Writes deploy/searxng/engines.txt: every engine name the pinned SearXNG
# image ships, the names `[searxng] engines` in sesh.toml may use, with
# the hosts each one's code and settings name, from which `sesh up` opens
# SearXNG's way out to those engines' domains only (specs/083, #198).
# Run it after changing the image in deploy/compose.yaml.
set -euo pipefail
cd "$(dirname "$0")/.."
image=$(sed -n 's/^ *image: \(searxng\/searxng:[^ ]*\)$/\1/p' deploy/compose.yaml)
[ -n "$image" ] || { echo "no searxng image in deploy/compose.yaml" >&2; exit 1; }
tmp=$(mktemp)
trap 'rm -f "$tmp"' EXIT
# The engines are read inside the image, offline: each engine's module is
# imported for the addresses it names (its base, search and API URLs and
# its website), with the settings' own entries for it.
docker run --rm -i --network none -w /usr/local/searxng \
  --entrypoint /usr/local/searxng/.venv/bin/python "$image" - >"$tmp" <<'PY'
import importlib, re, sys, warnings
warnings.filterwarnings("ignore")
sys.path.insert(0, "/usr/local/searxng")
import yaml

URL = re.compile(r"https?://([^/\s'\"?#]+)")

def hosts_in(v, out):
    if isinstance(v, str):
        for h in URL.findall(v):
            h = h.rsplit("@", 1)[-1].rsplit(":", 1)[0]
            # "{language}.wikipedia.org": the domain after the placeholder.
            h = re.sub(r"^(\{[^}]*\}\.)+", "", h).lower().strip(".")
            if "." in h and re.fullmatch(r"[a-z0-9.-]+", h):
                out.add(h)
    elif isinstance(v, (list, tuple, set)):
        for x in v:
            hosts_in(x, out)
    elif isinstance(v, dict):
        for x in v.values():
            hosts_in(x, out)

def wanted(k):
    k = k.lower()
    return any(w in k for w in ("url", "api", "base", "host")) and "doc" not in k

settings = yaml.safe_load(open("/usr/local/searxng/searx/settings.yml"))
for e in settings["engines"]:
    state = "inactive" if e.get("inactive") else "disabled" if e.get("disabled") else "on"
    hosts, about = set(), {}
    try:
        m = importlib.import_module("searx.engines." + e["engine"])
        for k, v in vars(m).items():
            if not k.startswith("_") and wanted(k):
                hosts_in(v, hosts)
        about = dict(getattr(m, "about", {}) or {})
    except Exception:
        pass
    for k, v in e.items():
        if wanted(k):
            hosts_in(v, hosts)
    about.update(e.get("about") or {})
    hosts_in(about.get("website"), hosts)
    print(f"{e['name']}\t{state}\t{' '.join(sorted(hosts))}")
PY
{
  echo "# Every engine the pinned SearXNG image ships, by the name sesh.toml's"
  echo "# [searxng] engines takes, how SearXNG ships it (on, disabled: off"
  echo "# until enabled, or inactive: left out, often for a missing API key or"
  echo "# a CAPTCHA), and the hosts its code and settings name. sesh turns on"
  echo "# exactly the engines it is given, and SearXNG's way out opens only"
  echo "# their hosts' domains (specs/083); an engine with no host can't be used."
  echo "# Written by scripts/searxng-engines.sh from:"
  echo "# image: $image"
  cat "$tmp"
} >deploy/searxng/engines.txt
echo "wrote deploy/searxng/engines.txt"
