# Configuration

## Server

The server reads environment variables.

### Address

| Variable | Default | Meaning |
| --- | --- | --- |
| `RECALL_LISTEN` | `127.0.0.1:3000` | Address and port to listen on |
| `RECALL_URL` | `http://localhost:<port>` | Address people open, without a path. On Render its own address is the default |
| `RECALL_WEB` | `web` next to the program, else `apps/web/dist` | Folder with the built web interface |

### Storage

Set `RECALL_FOLDER` or `RECALL_BUCKET`. With neither, the server uses the settings of the `recall` command.

| Variable | Default | Meaning |
| --- | --- | --- |
| `RECALL_FOLDER` | | Keep everything in this folder |
| `RECALL_BUCKET` | | Keep everything in this S3 bucket |
| `RECALL_ENDPOINT` | AWS | Address of an S3-compatible storage |
| `RECALL_REGION` | `auto` | Region of the bucket |
| `AWS_ACCESS_KEY_ID`, `AWS_SECRET_ACCESS_KEY` | | Keys for the bucket |
| `RECALL_PROJECT` | `main` | Project that exists from the start. Others are created in the interface |

### Sign-in

| Variable | Default | Meaning |
| --- | --- | --- |
| `OIDC_ISSUER` | | Address of the OpenID Connect provider |
| `OIDC_CLIENT_ID` | | Client ID |
| `OIDC_CLIENT_SECRET` | | Client secret, if the provider gave one |
| `RECALL_SIGNUP` | `invite` | Who gets an account: `invite`, `open`, or `domain:example.com,example.org` |
| `RECALL_SIGNUP_ROLE` | `viewer` | Role of people who came without an invite: `viewer` or `editor` |
| `RECALL_AUTH` | | `none` turns sign-in off. Only works on a loopback address |

`domain:` admits only addresses the provider marks as verified.

### Legal information

These links appear in Settings, under Legal.

| Variable | Meaning |
| --- | --- |
| `RECALL_SOURCE_URL` | Source code of the version you run. Set it if you changed Recall: the AGPL requires that. Otherwise the link leads to this repository |
| `RECALL_PRIVACY_URL` | Your privacy policy |
| `RECALL_TERMS_URL` | Your terms of use |

The interface asks each person once for a star on GitHub. It loads nothing from there: only links a person opens lead
to GitHub.

### Roles

| | Viewer | Editor | Admin |
| --- | :-: | :-: | :-: |
| Read and search | ✓ | ✓ | ✓ |
| Create, edit, move and delete pages and folders | | ✓ | ✓ |
| Share a page by link | | ✓ | ✓ |
| See the journal of changes to pages | | ✓ | ✓ |
| Create, rename and delete projects, choose who can open them | | | ✓ |
| Share a whole project by link | | | ✓ |
| Invite people, change roles, see this in the journal | | | ✓ |

A role is the same in all projects. A project is open to everyone with an account until an administrator
chooses who can open it; administrators can always open every project. This limits the web interface only:
the command line tool and the MCP server work with the storage directly, so whoever has its keys sees everything.

A deleted project can be restored for 30 days in Settings, under Projects. After that the server removes its data.
The project from `RECALL_PROJECT` cannot be deleted.

## Command line tool

`recall init` writes `~/.config/recall/config.toml`. Use another file with `--config` or `RECALL_CONFIG`.

```toml
project = "main"

[storage]
kind = "s3"
bucket = "notes"
region = "auto"
endpoint = "https://s3.example.com"
```

`project` is the one commands use. Choose another with `--project` or `RECALL_PROJECT`:

```sh
recall projects
recall projects --create "Mobile app"
recall --project mobile-app search release
```

For a folder, `kind = "folder"` and `path = "/home/me/recall"`.
