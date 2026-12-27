# Contract: `make setup`

```text
make setup           # builds every image and the command, then `sesh setup`
make setup STUB=1    # also builds the stub image, then `sesh setup --stub`
```

In order, stopping at the first that fails:

1. The stamp, computed once (`scripts/build-stamp.sh`).
2. Every image `make images` builds (`scripts/dev-images.sh`), plus
   `stub` with `STUB=1`, each labelled with that stamp.
3. `cargo install --locked --force --path crates/sesh-cli`, with
   `SESH_BUILD` set to that stamp.
4. The command just installed (`$CARGO_HOME/bin/sesh`, by default
   `~/.cargo/bin/sesh`) runs `setup`, with `--stub` under `STUB=1`.

A failed step prints Make's own error naming the step's command and
exits non-zero before `sesh setup` starts.
