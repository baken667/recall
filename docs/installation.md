# Installation

Recall has two programs:

- `recall`, the command line tool and MCP server. It works with the storage directly.
- `recall-server`, the web interface and its API.

Both can use the same storage at the same time.

## Requirements

- A folder, or a bucket in any S3-compatible storage
- For emoji, Chinese, Japanese and Korean in exported PDF: any fonts with them on the server. Latin, Greek and
  Cyrillic fonts are built in.
- A browser from 2024 or later: Chrome 123, Firefox 120, Safari 17.5

## Download

The [latest release](https://github.com/baken667/recall/releases/latest) has archives for these systems:

| Archive | System |
| --- | --- |
| `linux-x64` | Linux with glibc 2.35 or later, such as Ubuntu 22.04 and Debian 12 |
| `linux-arm64` | The same on arm64 |
| `macos-arm64` | macOS on Apple silicon |

```sh
curl -LO https://github.com/baken667/recall/releases/download/v0.1.1/recall-0.1.1-linux-x64.tar.gz
tar -xzf recall-0.1.1-linux-x64.tar.gz
cd recall-0.1.1-linux-x64
```

`SHA256SUMS` in the release has the checksums. The archive holds both programs and the `web` folder, which has to stay
next to `recall-server`.

The programs are not signed by Apple. If macOS refuses to open them after a download in a browser, allow them in
the unpacked folder: `xattr -dr com.apple.quarantine .`

## From source

You need a recent stable [Rust](https://rustup.rs), and [Bun](https://bun.sh) for the web interface.

```sh
git clone https://github.com/baken667/recall.git
cd recall
./scripts/build-web.sh
cargo build --release
```

The programs are `target/release/recall` and `target/release/recall-server`. Copy `apps/web/dist` next to the server as
`web`, or point `RECALL_WEB` to it.

## Command line tool

Put `recall` into a folder from your `PATH`, then choose where the pages are:

```sh
sudo install recall /usr/local/bin/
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
RECALL_AUTH=none RECALL_FOLDER=~/recall ./recall-server
```

Open <http://localhost:3000>.

## Server for a team

1. Register an application with any OpenID Connect provider, such as Keycloak, Authentik, Google or Auth0.
   The redirect address is `https://recall.example.com/auth/callback`.
2. [Download](#download) or [build](#from-source) the server.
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
