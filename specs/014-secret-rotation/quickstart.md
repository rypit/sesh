# Quickstart: Durable secret-store setup and secret rotation

## Prerequisites

- Docker, and the dev images: `make images`.
- A stub stack: `sesh init --stub && sesh up`.

## 1. Setup resumes after a failure

These are the unit tests in `infisical.rs`, which use a fake Infisical that fails at each step in turn. Each test reruns setup and checks it ends with one project, one identity and a saved client secret.

```
cargo test -p sesh-cli infisical
```

## 2. The up guard

```
sesh credential request testcred TOKEN     # store something
sed -i '/^INFISICAL_ENCRYPTION_KEY=/d' "$SESH_DATA_DIR/secrets.env"
sesh up                                    # exits 2; names the key and the backup; nothing changes
cp "$SESH_DATA_DIR"/backups/secrets/<newest> "$SESH_DATA_DIR/secrets.env"
sesh up                                    # ok; the credential reads back
```

## 3. List and rotate

```
sesh secret list
sesh secret rotate GATEWAY_DB_PASSWORD
sesh secret rotate WEBUI_SECRET_KEY        # refused: signs people out
sesh secret rotate WEBUI_SECRET_KEY --yes
sesh secret rotate INFISICAL_ENCRYPTION_KEY   # refused: keep
sesh doctor                                # secret-store: pass
```

## 4. The whole set

```
cargo test -p sesh-cli --test stack every_rotatable_secret_is_rotated_by_a_stack_test
make stack-test STACK_TESTS=secrets_stack
```

Each feature's stack test rotates its own secrets and checks its service afterwards (research R9). The guard test, which needs no Docker, fails if a rotatable secret is rotated by none of them. `secrets_stack` also runs the up guard and `reset-store`.
