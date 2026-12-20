<p align="center"><img src="docs/images/logo.svg" width="96" alt=""></p>
<h1 align="center">Recall</h1>
<p align="center">A self-hosted knowledge base for people and AI.</p>
<p align="center">
  <a href="https://github.com/baken667/recall/actions/workflows/ci.yml"><img src="https://github.com/baken667/recall/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
</p>

![A page about a payments service: a relation, tags, a code block and a checklist](docs/images/editor.jpg)

People get an editor that works with blocks and keeps Markdown. AI gets short excerpts with references instead of
whole pages. Everything lives in your own S3 bucket or a folder, with no database to run.

> [!WARNING]
> This is an early version. Keep backups: the storage format may still change before 1.0.

## Features

- **Search made for AI.** Answers fit a token budget. In [our small test](docs/ai.md#measurement) the answer was in
  the excerpts for 11 questions of 12, with 4.9 times fewer tokens than reading the right page.
- **Two ways to connect an AI**: an MCP server or a plain command.
- **An editor for Markdown.** Blocks, to-do lists, tables, pictures, colors for code, `/` for commands. Text you did not
  touch keeps its exact source.
- **Links with a meaning**: `depends on:: [[Postgres]]`, and a graph of them.
- **Tags**: `#work/plans` anywhere in the text, or `tags:` at the top of a page, as in Obsidian.
- **Projects and folders.** Each project has its own pages and search.
- **Teams.** Sign-in through any OpenID Connect provider, invites, three roles, links to a page or a whole project.
- **A journal** of who changed what, including your AI.
- **Nothing is locked in.** Pages go out as Markdown or PDF, whole projects as archives. Markdown comes in, including
  Obsidian vaults.
- **Shortcuts** for everything common, and you can change them.
- **Six themes**, light and dark, and settings that follow your account.
- English and Russian, in the interface and in search.

## Quick start

Download the archive for your system from the [latest release](https://github.com/baken667/recall/releases/latest):
Linux on x64 or arm64, or macOS on Apple silicon. Unpack it and run the server in its folder:

```sh
RECALL_AUTH=none RECALL_FOLDER=~/recall ./recall-server
```

Open <http://localhost:3000>. For a team, see [Installation](docs/installation.md#server-for-a-team).
There is also a [Docker image](docs/installation.md#docker). Other systems can [build from source](docs/installation.md#from-source).

### Command line and AI

```sh
sudo install recall /usr/local/bin/
recall init --folder ~/recall
recall import ~/my-notes
recall search server timeout
claude mcp add --scope user recall -- recall mcp
```

## Documentation

- [Installation](docs/installation.md)
- [Configuration](docs/configuration.md)
- [Using Recall with AI](docs/ai.md)
- [Architecture](docs/architecture.md)
- [Roadmap](docs/roadmap.md)
- [Changelog](CHANGELOG.md)

## Contributing

If Recall is useful to you, a star helps others find it. [Report a problem or suggest an idea](https://github.com/baken667/recall/issues/new/choose).

See [CONTRIBUTING.md](CONTRIBUTING.md). Report vulnerabilities as described in [SECURITY.md](SECURITY.md).

## License

[AGPL-3.0](LICENSE)
