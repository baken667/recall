# Using Recall with AI

An AI can use Recall through the `recall` command or through MCP. Both give the same answers.

The command costs no tokens until it is used. MCP needs no shell access, but its tool descriptions are part of
every session.

## MCP

```sh
claude mcp add --scope user recall -- recall mcp
```

For other clients, run `recall mcp` as a stdio server. If the client cannot find the command, give its full path.
With a bucket, the client must also pass `AWS_ACCESS_KEY_ID` and `AWS_SECRET_ACCESS_KEY`.

| Tool | What it does |
| --- | --- |
| `search` | Finds excerpts, each with a reference like `[id#5]` |
| `read` | Opens a page, a section or a range of blocks |
| `links` | Shows pages linked from and to a page |
| `write` | Creates a page, in a folder if asked, or adds to the end of one |
| `edit` | Replaces text that occurs on a page exactly once |
| `link` | Connects two pages, optionally with a relation |

`#tag` in a search keeps only pages with this tag or one inside it: `timeout #server`. A tag alone lists its pages, and
`#` alone lists all tags.

To give an AI another project, use `recall --project mobile-app mcp`.

Changes made by an AI are marked in the journal.

`recall mcp --read-only` offers only the first three. Deleting pages is never offered.

## Command line

Put this into the instructions of your agent:

```md
My knowledge base is in Recall. Run `recall search <words>` before answering questions about my projects.
Open a reference with `recall read <id#n>` only if the excerpt is not enough.
```

## Token budgets

Answers are cut to a budget: 400 tokens for search and 2000 for reading, unless asked otherwise. A page over the
budget comes back as an outline with the size of each section. Budgets are estimates, because every model counts
tokens differently.

### Measurement

Twelve questions about the documentation of Rust libraries, 1594 pages, written before the first run. The comparison
is with the best case for reading whole pages: opening the right one at once. Tokens are counted with `o200k_base`.

| Budget | Answer is in the excerpts | Times fewer tokens, median |
| --- | --- | --- |
| 200 | 9 of 12 | 10.0 |
| 400 | 11 of 12 | 4.9 |
| 600 | 11 of 12 | 3.5 |
| 1200 | 12 of 12 | 1.7 |

The sample is small. Pages under 500 tokens save almost nothing.
The questions are in `crates/bench/questions.tsv`; run them on your own folder with

```sh
cargo run --release -p recall-bench --bin tokens -- <folder> <questions.tsv>
```
