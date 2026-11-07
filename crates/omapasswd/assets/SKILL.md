---
name: omapasswd
description: Use secrets from the omapasswd password manager without exposing them. Use when a command, config or script needs a password, token or API key that lives in omapasswd.
---

# omapasswd

The user keeps secrets in omapasswd. Never ask the user to paste a secret into
the conversation, and never print one.

## Use references, not values

Secrets are addressed as `opw://<vault>/<item>/<field>`, for example
`opw://Pessoal/GitHub/senha` or `opw://Dev/Postgres/url`. Fields include
`senha`/`password`, `usuario`/`username`, `url`, `totp`, `notas`/`notes` and the
label of any custom field.

- Put references in `.env` files and configs instead of values.
- Run programs that need them with `omapasswd run`, which resolves the
  references into environment variables for that one process and masks the
  values in its output:

  ```sh
  omapasswd run --env-file .env -- ./app
  omapasswd run --env DATABASE_URL=opw://Dev/Postgres/url -- psql "$DATABASE_URL"
  ```

- To find what exists without revealing anything: `omapasswd search <text>` or
  `omapasswd list --vault <vault> --json` (no secrets in the output).

## Do not

- Do not run `omapasswd read`, `omapasswd get --reveal` or `omapasswd totp` in a
  way that puts the value in your context; prefer `omapasswd run`.
- Do not pass secrets as command-line arguments (they end up in shell history).
  `omapasswd create`/`edit` take new passwords only from stdin or
  `--generate-password`.

The first time a terminal asks for secrets, the user approves it in the
omapasswd window. This skill is guidance, not access control: the approval is.
