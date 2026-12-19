# Installation

Recall has two programs:

- `recall`, the command line tool and MCP server. It works with the storage directly.
- `recall-server`, the web interface and its API.

Both can use the same storage at the same time.

## Requirements

- A recent stable [Rust](https://rustup.rs)
- [Bun](https://bun.sh), for the web interface only
- A folder, or a bucket in any S3-compatible storage
- For emoji, Chinese, Japanese and Korean in exported PDF: any fonts with them on the server. Latin, Greek and
  Cyrillic fonts are built in.
- A browser from 2024 or later: Chrome 123, Firefox 120, Safari 17.5

Get the source first; the commands below run in its folder:

```sh
git clone https://github.com/baken667/recall.git
cd recall
```

## Command line tool

```sh
cargo install --path crates/cli
recall init --folder ~/recall
```

To use a bucket, pass the keys through the environment. They are never written to disk.

```sh
export AWS_ACCESS_KEY_ID=... AWS_SECRET_ACCESS_KEY=...
recall init --bucket notes --endpoint https://s3.example.com --region auto
recall doctor
```

`recall doctor` checks that the storage does what Recall relies on. Run it once for every new provider.

## Server on your own computer

Without sign-in, Recall only accepts connections from the same computer.

```sh
./scripts/build-web.sh
RECALL_AUTH=none RECALL_FOLDER=~/recall cargo run --release -p recall-server
```

Open <http://localhost:3000>.

## Server for a team

1. Register an application with any OpenID Connect provider, such as Keycloak, Authentik, Google or Auth0.
   The redirect address is `https://recall.example.com/auth/callback`.
2. Build the web interface and the server: `./scripts/build-web.sh`, then `cargo build --release -p recall-server`. The
   program is `target/release/recall-server`. Keep `apps/web/dist` next to it and point `RECALL_WEB` there.
3. Set the [variables](configuration.md) and start the server behind a reverse proxy that handles HTTPS.

   ```sh
   RECALL_URL=https://recall.example.com \
   RECALL_BUCKET=notes RECALL_ENDPOINT=https://s3.example.com \
   OIDC_ISSUER=https://id.example.com OIDC_CLIENT_ID=recall OIDC_CLIENT_SECRET=... \
   recall-server
   ```

4. Open the link from the log to become the first administrator. It stops working once there is one.
5. Invite others in **Settings, People**.

## Backups and moving

Everything that matters is in the folder or bucket. Copy it to make a backup; point another server at it to move.
The search index is rebuilt when missing.

To move one project, export it as a Recall archive in the settings of the project, and import it in **Settings,
Projects** on the other server.
