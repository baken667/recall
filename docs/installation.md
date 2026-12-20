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
curl -LO https://github.com/baken667/recall/releases/download/v0.1.2/recall-0.1.2-linux-x64.tar.gz
tar -xzf recall-0.1.2-linux-x64.tar.gz
cd recall-0.1.2-linux-x64
```

`SHA256SUMS` in the release has the checksums. The archive holds both programs and the `web` folder, which has to stay
next to `recall-server`.

The programs are not signed by Apple. If macOS refuses to open them after a download in a browser, allow them in
the unpacked folder: `xattr -dr com.apple.quarantine .`

## Docker

`ghcr.io/baken667/recall` has the server for x64 and arm64. `latest` is the newest release, `0.1` the newest 0.1.x, and
`0.1.2` never changes.

```yaml
# compose.yaml
services:
  recall:
    image: ghcr.io/baken667/recall:0.1
    restart: unless-stopped
    ports: ["127.0.0.1:3000:3000"]
    volumes: ["recall:/data"]
    environment:
      RECALL_FOLDER: /data
      RECALL_URL: https://recall.example.com
      OIDC_ISSUER: https://id.example.com
      OIDC_CLIENT_ID: recall
      OIDC_CLIENT_SECRET: ${OIDC_CLIENT_SECRET}
volumes:
  recall:
```

To use a bucket, set `RECALL_BUCKET` and its keys instead of `RECALL_FOLDER`, and leave out the volume. The steps around
it are the same as in [Server for a team](#server-for-a-team).

- The server runs as user 65532. If you mount a folder of the computer in place of the volume, this user has to be able to
  write there.
- The image has no fonts for emoji, Chinese, Japanese and Korean. Mount some for PDF: `/usr/share/fonts:/usr/share/fonts:ro`.
- `RECALL_AUTH=none` does not work with published ports, because then the server would accept connections from outside the
  container. To use Recall alone, take the [archive](#download).

## Render

[Render](https://render.com) can run the image, and its free plan is enough for a small team. Free services have no disk,
so the pages go to a bucket. They also sleep after 15 minutes without visitors and take about a minute to wake up.

1. Create a private bucket in any S3-compatible storage, and keys that can only read and write that bucket.
   Choose one close to the region of the service, `frankfurt` in `render.yaml`: every change waits for the bucket.
2. Register a web application with an OpenID Connect provider. `render.yaml` expects Google; for another one change
   `OIDC_ISSUER` in Render afterwards.
3. Open <https://render.com/deploy?repo=https://github.com/baken667/recall> and enter the bucket and the keys.
4. Copy the address of the new service. Add `https://<address>/auth/callback` to the redirect addresses of the provider.
5. Open the link from the log of the service to become the first administrator.

Render does not update the image by itself: choose **Manual Deploy** after a release.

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
