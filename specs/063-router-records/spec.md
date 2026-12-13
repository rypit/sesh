# Spec: The router keeps no record and shows no admin page

- **Feature**: 063-router-records
- **Date**: 2026-12-13
- **Threat model**: finding F23 (the part that needs no decision)
- **Decision**: ADR 0061

## Why

LiteLLM runs at its defaults. It writes a spend log row for each call,
with the request and the reply, and an error log, into its database, so
every conversation sesh doesn't store ends up stored there. It also
serves its admin web page on the router's port, where the master key
signs in and can make keys or read those logs.

## What changes

1. The rendered `litellm.yaml` sets `disable_spend_logs: true` and
   `disable_error_logs: true` under `general_settings`.
2. The `litellm` service (and the eval project's `litellm-eval`) sets
   `DISABLE_ADMIN_UI: "True"`.

Keys, model limits and health checks are unchanged. Nothing in sesh
reads the spend or error logs or uses the admin page.

## Requirements

- FR-001 No call's request or reply is written to the router's database.
- FR-002 The router's port serves no admin page.

## Left for a decision

- `allowed_routes` on each router key (the runtime's key reaches every
  path the router has), which needs a check that LiteLLM 1.113 applies
  it without a licence.
- Allowing only `data:` images in `image_url`, so the inference server
  never fetches a remote picture.
