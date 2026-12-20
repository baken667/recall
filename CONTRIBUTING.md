# Contributing

Thank you for helping. For anything larger than a fix, open an issue first, so that we agree on the approach.

## Setup

Install [Rust](https://rustup.rs) and [Bun](https://bun.sh), then:

```sh
cargo test --workspace
./scripts/build-web.sh
cd apps/web && bun test && bun run check
cd ../../packages/ui && bun test
```

To try the server with sign-in, start the test provider and the server in two terminals:

```sh
cargo run -p recall-server --example dev_idp
```

```sh
OIDC_ISSUER=http://127.0.0.1:4000 OIDC_CLIENT_ID=recall RECALL_FOLDER=/tmp/recall cargo run -p recall-server
```

The storage tests run in memory. To run them against a real S3 server, set `RECALL_TEST_S3`, `AWS_ACCESS_KEY_ID` and
`AWS_SECRET_ACCESS_KEY`, and create a bucket called `recall`.

## Pull requests

`main` is protected: every change comes through a pull request that passes CI and is squashed into one commit, so the
title of the pull request becomes the commit message.

- Run `cargo fmt --all` and `cargo clippy --workspace --all-targets`.
- Use components from `packages/ui` instead of styling buttons and dialogs in place.
- Add a test that fails without your change.
- Write code, comments, documentation and commits in English.
- Add interface texts to both English and Russian.
- Raise `VERSION` in `crates/index` when you change the index schema, block rules or stemming.
- Keep old storage formats readable.

## Releases

Maintainers set the version in `Cargo.toml` and `packages/ui/package.json`, name it in `CHANGELOG.md`, and after merging
put a tag such as `v0.2.0` on `main`. GitHub then builds the
archives and publishes the release with that part of the changelog, then the Docker image. Tags of releases cannot be moved or deleted.

## License

Contributions are licensed under [AGPL-3.0](LICENSE).
