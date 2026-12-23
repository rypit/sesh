# Contract: a pin, and the fetch

## The file

`.claude/skills/<skill>/pin`:

```text
# Whose it is, its licence, and how to move it.
repository=owner/name
commit=<40 hex digits>
path=LICENSE
path=some/folder
```

## The command

```text
python3 -I scripts/pinned-skills.py fetch <skill> [--from <local clone>]
python3 -I scripts/pinned-skills.py selftest
```

`fetch` prints the fetched folder (`target/pinned-skills/<skill>`) on
its last line and exits 0, or says what it refused on stderr and exits
1 with no fetched folder for that skill left behind.

| Case | Outcome |
|---|---|
| the pin's commit, every path a file or a folder of files | each file written under the folder at its upstream path, mode 0644; `.pin` written; an earlier folder replaced whole |
| `commit` is a branch, a tag or a short hash | refused before any fetch |
| `repository` is not `owner/name` | refused before any fetch |
| a `path` is absolute, has `..`, `.`, an empty part or `\`, is listed twice or lies inside another | refused before any fetch |
| an unknown key, a line without `=`, no `path` | refused before any fetch |
| the fetched commit is not the pinned one | refused |
| a `path` the commit does not have | refused |
| a link, or a repository inside the tree, under a `path` | refused |
| an executable file under a `path` | written as a plain file |
| a file of the commit outside every `path` | not written |
| `<skill>` is not a folder name under `.claude/skills/` with a `pin` | refused |

The fetch never checks the commit out and runs nothing from it.
