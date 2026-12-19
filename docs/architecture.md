# Architecture

Recall keeps everything in S3-compatible storage or a folder. There is no database to run. SQLite is used only as a
search index that can be deleted and rebuilt at any time.

## Crates

| Crate | Role |
| --- | --- |
| `core` | Document, CRDT, Markdown blocks and links. No I/O, builds for `wasm32` |
| `storage` | Layout of the bucket, compaction, users and invites |
| `index` | SQLite full-text search, links and tags |
| `engine` | Operations shared by the command, MCP and the server |
| `pdf` | Export of a page to PDF |
| `config` | Where the storage is |
| `cli` | The `recall` command and MCP over stdio |
| `server` | HTTP API, sign-in and the web interface |
| `wasm` | The document for the browser |
| `bench` | Measurements |

The web interface is in `apps/web`, its components in `packages/ui`.

## Storage layout

```text
recall.json                    format version
ws/{project}/log/{ulid}-{doc}  updates of all pages, append only
ws/{project}/log/{ulid}-{doc}-n  notice: the page changed, but its updates are in a snapshot
ws/{project}/docs/{doc}/{ulid} snapshots
ws/{project}/blobs/{sha256}.*  pictures
ws/{project}/titles/{hash}/{n} which page took a title
ws/{project}/folders/{hash}    folders that stay when they are empty
ws/{project}/index/{v}/{ulid}  packed search index, by index version
sys/projects/{id}              names of projects, who can open them, when they were deleted
sys/journal/{month}/{ulid}     who did what
sys/users, invites, shares     accounts and links
sys/settings/{user}            preferences of a person
```

## Writing without transactions

- **Updates never collide.** Each gets its own key. Pages are [Loro](https://loro.dev) CRDTs, so updates merge in any
  order and merging one twice is harmless.
- **Readers list the log before snapshots.** Compaction writes a snapshot before deleting what it merged. Whatever is
  gone from the log is therefore in a snapshot the reader will see.
- **Incomplete pages are not compacted.** An update that depends on one that has not arrived would be lost.
- **Compaction leaves a notice** in place of recent updates, so indexes that follow the log reload the page.
- **Titles are reserved** with a conditional write. Two processes creating the same page end up with one.

The log is shared by all pages, so one `LIST` request tells an index everything new. An index that slept for more than
about an hour compares all snapshots instead.

## Document format

A page is Markdown text inside a CRDT. The AI, the command and the editors all change the same text, and export is
exact. A relation is written as `depends on:: [[Postgres]]`, so it stays visible and portable.

A tag is plain text too: `#work/plans`, or `tags:` at the top of a page. What counts as a tag is decided in one place,
`crates/core/src/tags.rs`. Code, links and numbers do not count.

The folder of a page is a property of the page, such as `Work/Plans`. Links use titles, so moving a page breaks
nothing. Renaming a folder changes every page in it: new places are written first, and a repeated attempt finishes
what an interrupted one left. Deleting a folder moves its contents one level up and never deletes pages.

## Editor

The editor is [ProseMirror](https://prosemirror.net) over the Markdown text. Each block remembers the source it came
from, and only blocks that were changed are written anew. Opening a page or fixing a word never reformats the rest.
What has no visual form, such as HTML, is shown as source.

Code gets its colors from [highlight.js](https://highlightjs.org), loaded only for pages that have code in a known
language. Colors and tags are drawn over the text and never saved.

The browser holds the same CRDT as the server, compiled from Rust to WebAssembly. After a pause in typing it sends the
difference. Every ten seconds and on focus it looks for changes made elsewhere and merges them, keeping the cursor in
place. Real-time collaboration will replace this polling.

## Components

`packages/ui` is built on [bits-ui](https://bits-ui.com), which handles focus and keyboard, and Tailwind. Icons are
from [Lucide](https://lucide.dev); `Icon.svelte` names them after what they mean here.

A theme is fourteen colors for light and dark in `theme.css`, and an entry in `themes.ts`. `theme.test.ts` checks that text
is readable in each, and that muted text differs from the main one. The `marker` color is reserved for selected text and
what was searched for. Hover and the open page are shades of the text color. The sizes of controls follow
[Winc](https://github.com/DEEIX-AI/Winc). Fonts are those of the system; Inter and JetBrains Mono are the fallback.

Things open and close with the `popup`, `popup-window`, `scrim` and `fade-in` classes of `theme.css`. What leaves the page
by an `{#if}` needs `out:fade` from `motion.ts`, otherwise it vanishes at once. A window keeps its contents until it has
closed. Nothing moves if the system asks for less motion.

Settings belong to the account. The browser keeps a copy, so that the next start looks right at once. The server
stores them without looking inside.

## Server

- Sessions are signed cookies without a record on the server. Accounts are read again every 30 seconds.
- Changes are accepted only with the `Origin` of the server, so other sites cannot act for a signed-in person.
- Pictures go through the server, up to 20 MB. Their type is decided by the content, and SVG is refused.
- The size and the caption of a picture are part of the Markdown: `![Scheme|420](/files/... "Caption")`.
- The web interface exports a page as one `.md` file, whose pictures stay on the server, or as a zip with them. Both can
  be imported back. A page whose title is taken is skipped, like in `recall import`.
- PDF is made on the server from the Markdown of the page, by [Typst](https://typst.app) in `crates/pdf`. Text of the
  page gets there only as strings, never as code. Nothing is loaded from the network: pictures from other sites become
  links, and AVIF pictures, which Typst cannot draw, are replaced with their description.
- A link to a page opens that page and its pictures, nothing else.

## Project archives

An archive of a project is a zip. Importing one always makes a new project, and the whole archive is checked before
anything is written.

```text
recall.json        comes first: version of the format, name, folders
pages/{id}.loro    pages with their history
files/{sha256}.*   pictures
```

Ids of pages stay the same, so links between pages work in the new project. Access, shared links and the journal are
not in the archive. The other format is plain Markdown: folders with `.md` files, and pictures in `files`.

## Journal

Each action is a small record. Saving happens after every pause in typing, so edits of one page by one person within
ten minutes make a single record. Records are kept for about a year. The journal says that a page was changed, not
what exactly was changed in it.

## Measurements

Apple M5, RustFS 1.0.6 on the same machine, 40 ms added to every request, synthetic pages of about 4.5 KB. Bandwidth
was not limited, and a `LIST` was delayed once rather than per thousand keys.

| | 1,000 pages | 5,000 | 20,000 |
| --- | --- | --- | --- |
| Index from scratch | 1.2 s | 5.4 s | 20.7 s |
| Packed index | 2.4 MB | 11 MB | 43 MB |
| Cold start to first answer | 0.15 s | 0.19 s | 0.28 s |
| Search, three words, median | 0.6 ms | 1.2 ms | 4.2 ms |
| Save an edit | 51 ms | 50 ms | 50 ms |

```sh
cargo run --release -p recall-bench -- 5000 40
```

It needs `RECALL_TEST_S3`, AWS keys and a bucket called `recall`.

## Limits

- Comfortable up to about 20,000 pages in a project.
- Deleting a page hides it. Its text stays in the storage.
- A storage without conditional writes may get duplicate pages or let an invite be used twice. `recall doctor` tells.
- AWS S3, R2 and others have not been tested yet, only RustFS and local folders.
