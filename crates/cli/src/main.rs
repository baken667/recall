mod files;
mod mcp;

use std::{
    io::{IsTerminal, Read},
    path::PathBuf,
};

use anyhow::{Context, Result, bail, ensure};
use clap::{Args, Parser, Subcommand};
use recall_config::{Config, Storage};
use recall_engine::{READ_BUDGET, SEARCH_BUDGET};
use recall_storage::{
    Projects, check_format, doctor,
    journal::{Action, Entry, Journal, Source, Who},
};

/// Knowledge base for people and AI.
///
/// Search returns excerpts with references like [id#5]. Pass a reference to
/// `recall read` only if the excerpt is not enough. PAGE is an id or a title.
#[derive(Parser)]
#[command(version)]
struct Cli {
    /// Config file [default: ~/.config/recall/config.toml]
    #[arg(long, env = "RECALL_CONFIG", global = true)]
    config: Option<PathBuf>,
    /// Work with another project, by its id or name
    #[arg(short, long, env = "RECALL_PROJECT", global = true)]
    project: Option<String>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Find facts: keywords in any form, Russian or English; '#tag' limits to pages with it
    Search {
        #[arg(required = true)]
        query: Vec<String>,
        /// Max tokens in the answer
        #[arg(short, long, default_value_t = SEARCH_BUDGET)]
        budget: usize,
    },
    /// Read PAGE, a section PAGE#5 or blocks PAGE#5-9
    Read {
        page: String,
        /// Max tokens in the answer; longer pages return an outline
        #[arg(short, long, default_value_t = READ_BUDGET)]
        budget: usize,
    },
    /// Pages linked from and to PAGE
    Links {
        page: String,
        #[arg(short, long, default_value_t = 1)]
        depth: usize,
    },
    /// Create PAGE or add to its end; text comes from the argument or stdin
    Write {
        page: String,
        text: Option<String>,
        /// Folder for a new page, such as Work/Plans
        #[arg(short, long, default_value = "")]
        folder: String,
    },
    /// Put PAGE into a folder, such as Work/Plans; / is the top level
    Move { page: String, folder: String },
    /// Replace text that occurs on PAGE exactly once
    Edit { page: String, old: String, new: String },
    /// Connect two pages, e.g. `recall link API Postgres --as "depends on"`
    Link {
        from: String,
        to: String,
        #[arg(long = "as", default_value = "")]
        relation: String,
    },
    /// Delete PAGE
    Delete { page: String },
    /// List all pages
    List,
    /// List tags, or rename one everywhere: `recall tags old new`
    Tags {
        #[arg(requires = "new")]
        old: Option<String>,
        new: Option<String>,
    },
    /// List projects; the current one is marked with *
    Projects {
        /// Create a project with this name
        #[arg(long, value_name = "NAME")]
        create: Option<String>,
    },
    /// Import a folder of .md files, such as an Obsidian vault
    Import { folder: PathBuf },
    /// Export all pages as .md files into a new folder
    Export { folder: PathBuf },
    /// Run an MCP server over stdio
    Mcp {
        /// Do not offer tools that change pages
        #[arg(long)]
        read_only: bool,
    },
    /// Connect to a storage
    Init(Init),
    /// Compact the storage and publish the index for a fast start on other machines
    Compact,
    /// Check that the storage supports everything Recall needs
    Doctor,
}

#[derive(Args)]
struct Init {
    /// Keep pages in a local folder
    #[arg(long, conflicts_with = "bucket", required_unless_present = "bucket")]
    folder: Option<PathBuf>,
    /// Keep pages in an S3 bucket; keys come from AWS_ACCESS_KEY_ID and AWS_SECRET_ACCESS_KEY
    #[arg(long)]
    bucket: Option<String>,
    #[arg(long, requires = "bucket")]
    endpoint: Option<String>,
    #[arg(long, default_value = "auto")]
    region: String,
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    let path = cli.config.map_or_else(recall_config::default_path, Ok)?;
    let command = match cli.command {
        Command::Init(init) => {
            let storage = match (init.folder, init.bucket) {
                (Some(folder), _) => Storage::Folder {
                    path: std::path::absolute(folder)?,
                },
                (_, Some(bucket)) => Storage::S3 {
                    bucket,
                    region: init.region,
                    endpoint: init.endpoint,
                },
                _ => bail!("choose --folder or --bucket"),
            };
            let config = Config {
                project: cli.project.unwrap_or_else(|| "main".into()),
                storage,
            };
            check_format(&*config.store()?).await?;
            config.save(&path)?;
            println!("Connected. Settings are in {}", path.display());
            return Ok(());
        }
        Command::Doctor => {
            let mut healthy = true;
            for (name, result) in doctor(Config::load(&path)?.store()?).await {
                match result {
                    Ok(()) => println!("ok    {name}"),
                    Err(e) => {
                        healthy = false;
                        println!("FAIL  {name}: {e:#}");
                    }
                }
            }
            ensure!(healthy, "the storage lacks something Recall needs");
            return Ok(());
        }
        other => other,
    };

    let mut config = Config::load(&path)?;
    let store = config.store()?;
    let projects = Projects::new(store.clone(), &config.project);
    if let Some(wanted) = cli.project {
        let found = projects.find(&wanted).await?;
        config.project = found
            .with_context(|| format!("no project {wanted}, see `recall projects`"))?
            .id;
    }
    let who = Who {
        source: match command {
            Command::Mcp { .. } => Source::Mcp,
            _ => Source::Cli,
        },
        name: std::env::var("USER").unwrap_or_default(),
    };
    let journal = Journal::new(store);
    if let Command::Projects { create } = command {
        if let Some(name) = create {
            let project = projects.create(&name).await?;
            let project = project.with_context(|| format!("a project {name} already exists"))?;
            let entry = Entry {
                who,
                action: Action::ProjectCreated,
                project: Some(project.id.clone()),
                page: None,
                subject: project.name.clone(),
                detail: None,
            };
            journal.add(entry).await?;
            println!("Created [{}] {}", project.id, project.name);
            return Ok(());
        }
        for project in projects.list().await? {
            let mark = if project.id == config.project { "*" } else { " " };
            println!("{mark} [{}] {}", project.id, project.name);
        }
        return Ok(());
    }

    let engine = config.open().await?.with_author(journal, who, &config.project);
    let answer = match command {
        Command::Search { query, budget } => engine.search(&query.join(" "), budget).await?,
        Command::Read { page, budget } => engine.read(&page, budget).await?,
        Command::Links { page, depth } => engine.links(&page, depth).await?,
        Command::Write { page, text, folder } => {
            engine
                .write_in(&folder, &page, &text.map_or_else(stdin, Ok)?)
                .await?
        }
        Command::Move { page, folder } => match engine.move_page(&page, &folder).await?.as_str() {
            "" => "Moved to the top level.".into(),
            folder => format!("Moved to {folder}."),
        },
        Command::Edit { page, old, new } => engine.edit(&page, &old, &new).await?,
        Command::Link { from, to, relation } => engine.link(&from, &relation, &to).await?,
        Command::Delete { page } => engine.delete(&page).await?,
        Command::List => {
            let pages = engine.list().await?;
            pages
                .iter()
                .map(|page| match page.folder.as_str() {
                    "" => format!("[{}] {}", page.id, page.title),
                    folder => format!("[{}] {} (in {folder})", page.id, page.title),
                })
                .collect::<Vec<_>>()
                .join("\n")
        }
        Command::Tags {
            old: Some(old),
            new: Some(new),
        } => {
            let old = old.trim_start_matches('#');
            format!("Renamed on {} pages.", engine.rename_tag(old, &new).await?)
        }
        Command::Tags { .. } => engine.tags().await?,
        Command::Import { folder } => files::import(&engine, &folder).await?,
        Command::Export { folder } => files::export(&engine, &folder).await?,
        Command::Compact => engine.maintain().await?,
        Command::Mcp { read_only } => return mcp::serve(engine, read_only).await,
        Command::Init(_) | Command::Doctor | Command::Projects { .. } => unreachable!("handled above"),
    };
    println!("{answer}");
    Ok(())
}

fn stdin() -> Result<String> {
    let mut input = std::io::stdin();
    ensure!(
        !input.is_terminal(),
        "pass the text as an argument or through stdin"
    );
    let mut text = String::new();
    input.read_to_string(&mut text).context("cannot read stdin")?;
    Ok(text)
}
