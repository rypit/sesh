# Quickstart: One command that builds sesh from the checkout, then sets it up

1. **Unit tests.** `cargo test -p sesh-cli build::` and `cargo test -p
   sesh-cli --test principles`: the stamp's forms, the images a stack
   runs, the refusals before any write, the doctor check, the Makefile
   target and CI's labels.
2. **Everything.** `make check`.
3. **By hand, on a Mac or Linux box with Docker.**
   - In a clean checkout run `make setup STUB=1`: the images and the
     command build, then `sesh setup --stub` asks its first question.
   - `docker image inspect --format '{{index .Config.Labels "org.sesh.build"}}' sesh-gateway:dev`
     prints the same stamp as `git rev-parse HEAD`.
   - Make an edit, run `cargo install --path crates/sesh-cli --force`
     alone, then `sesh up`: it refuses, naming both stamps and `make
     setup`, and `docker ps` shows nothing new.
   - `sesh doctor` shows `build` failing the same way; `make setup
     STUB=1` again, then `sesh doctor` shows it passing.
4. **CI.** Every job green on the pull request's latest commit; the
   stack jobs run `sesh up` against labelled images.
