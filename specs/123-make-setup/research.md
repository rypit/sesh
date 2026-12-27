# Research: One command that builds sesh from the checkout, then sets it up

## R1. Where a mismatch comes from today

- Decision: the cause is two builds with nothing tying them: `cargo
  install --path crates/sesh-cli` builds the command, `make images`
  (`scripts/dev-images.sh`) builds the images, and `sesh setup` /
  `sesh up` read the schema (`gateway_image::schema`) and the features
  (`gateway_image::features`) from whatever `sesh-gateway:dev` is.
  `up::schema` refuses a database holding a step the image doesn't
  know, but nothing compares the image with the command.
- Rationale: read from main at 3295bd6 (`up/mod.rs` `schema()`,
  `setup.rs` `prerequisites()`).
- Alternatives considered: have `sesh up` build the images itself.
  Rejected: the CLI would then reach the build tools (a component it
  doesn't reach today) and a `sesh up` after a rotation would rebuild.

## R2. What a build's stamp is

- Decision: `scripts/build-stamp.sh` prints the full commit of `HEAD`;
  when `git status --porcelain` lists anything, it appends `+dirty-`
  and the first 12 hex digits of a SHA-256 over `git diff HEAD
  --binary` and each untracked, unignored file's name and content.
  With no git, or not in a repository, it prints `none`.
- Rationale: the commit alone would take two builds of the same commit
  with different edits as a match (spec edge case); the hash tells
  them apart, and the same edits give the same hash.
- Alternatives considered: `git describe --dirty` (no way to tell two
  dirty builds apart); a timestamp (two builds of the same tree would
  never match).

## R3. How the command carries its stamp

- Decision: `crates/sesh-cli/build.rs` sets `SESH_BUILD` for the
  compiler: the environment's `SESH_BUILD` when given (as `make setup`
  gives it), else the stamp script's output, else `none`. It asks to
  run again when `SESH_BUILD`, `.git/HEAD` or `.git/index` changes.
  The CLI reads it with `env!("SESH_BUILD")`.
- Rationale: a plain `cargo install --path crates/sesh-cli` still
  stamps the command; `make setup` computes the stamp once and passes
  it to both builds, so an edit that touches no file the build script
  watches can't leave a stale stamp there.
- Alternatives considered: the Makefile alone setting the value (a
  plain `cargo install` would carry none and always be refused).

## R4. How an image carries its stamp

- Decision: a Docker label, `org.sesh.build`, given on the command
  line (`docker build --label`) by `scripts/dev-images.sh` and by CI's
  `docker/build-push-action` steps (`labels:`), with the value the
  stamp script prints for that checkout. Read back with `docker image
  inspect --format '{{index .Config.Labels "org.sesh.build"}}'`.
- Rationale: a label changes only the image's config, so Docker's
  layer cache still serves an unchanged build; no Dockerfile changes.
- Alternatives considered: a file in the image read by running it
  (`image_output`) costs a container per image.

## R5. Which images a check covers

- Decision: setup's check, before any agent exists, covers the gateway
  image (and the stub's in stub mode). `sesh up` covers the images the
  stack it is about to start runs: the gateway (which also runs the
  forwarders and proxies) and the converter always, the stub in stub
  mode, an executor when an agent has scripts, a runtime when an agent
  has one, the browser when an agent has the browser feature. Each by
  the name the stack uses: the default `sesh-<name>:dev`, or in stub
  mode the override (`SESH_<NAME>_IMAGE`) when one is set. The doctor
  covers the images the running services of sesh's own run.
- Rationale: an image a stack doesn't run can't disagree with it, and
  a stub install built with `make images IMAGES="stub gateway
  executor"` isn't refused for an old browser image it never starts.
- Alternatives considered: every image tagged `sesh-*` on the machine
  (refuses for images nobody runs).

## R6. CI

- Decision: the `images` jobs label each of sesh's images with the
  checkout's stamp (a step runs the stamp script; its output goes to
  `labels:`), so the stack tests, whose `sesh` is built by `cargo test`
  in the same commit, pass the check. A test in `principles.rs` checks
  that every build step of sesh's own images in `ci.yml` carries the
  label.
- Rationale: the stack tests run `sesh up` in stub mode against CI's
  images; without the label every one would be refused.
