//! kb: one doc store per space for agents; HTML pages for people.
mod access;
mod commands;
mod error;
mod ledger;
mod mdsplit;
mod render;
mod search;
mod sections;
mod space;
mod store;
mod target;

use access::Ctx;
use clap::{Parser, Subcommand};
use commands::{ImportArgs, PutArgs};
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "kb", version, about = "Shared doc store: read/write one section at a time; HTML pages for people")]
struct Cli {
    /// Space to act as (default: the ~/spaces/<name> the cwd is in)
    #[arg(long, global = true)]
    space: Option<String>,
    /// Machine-readable output
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// List this space's docs
    Ls,
    /// Print one section ([space:]doc#section), or a doc's section list
    Get { target: String },
    /// Replace one section's body from -f file or stdin
    Put {
        target: String,
        #[arg(short = 'f', long)]
        file: Option<PathBuf>,
        /// Refuse unless the section's updated_at still equals this
        #[arg(long)]
        if_updated: Option<String>,
        /// Heading line for the section, e.g. "## Now"
        #[arg(long)]
        heading: Option<String>,
    },
    /// The one current resume note (progress#resume)
    Resume { space: Option<String> },
    /// Append-only step log
    Ledger {
        #[command(subcommand)]
        cmd: LedgerCmd,
    },
    /// Search sections; --all-public adds other spaces' public docs
    Find {
        #[arg(required = true)]
        words: Vec<String>,
        #[arg(long)]
        all_public: bool,
    },
    /// Render a doc as one self-contained HTML page
    Page {
        doc: String,
        #[arg(short = 'o', long)]
        out: Option<PathBuf>,
    },
    /// Split a .md file into a doc's sections (replaces that doc)
    Import {
        file: PathBuf,
        /// Doc id (default: path relative to the space, no .md)
        #[arg(long)]
        doc: Option<String>,
        /// Force visibility (default: keep the stored one; new docs are public under reports/ results/ etc.)
        #[arg(long, conflicts_with = "private")]
        public: bool,
        #[arg(long)]
        private: bool,
        /// Deepest heading level that starts a section
        #[arg(long, default_value_t = 2, value_parser = clap::value_parser!(u8).range(1..=6))]
        level: u8,
        /// One section per list entry / dated line (always on for LESSONS and LEDGER)
        #[arg(long)]
        entries: bool,
    },
    /// Write a doc back out as markdown
    Export {
        doc: String,
        #[arg(short = 'o', long)]
        out: Option<PathBuf>,
    },
    /// Remove a doc from this space's store (not the .md file; ledger untouched)
    Rm { doc: String },
    /// Check a proof target: kb://space/doc#section or a file path
    CheckProof { target: String },
}

#[derive(Subcommand)]
enum LedgerCmd {
    /// Append one line
    Add {
        what: String,
        result: String,
        #[arg(long)]
        proof: Option<String>,
    },
    /// Show the last n lines
    Tail {
        #[arg(default_value_t = 10)]
        n: u32,
    },
}

fn main() {
    // `kb get x | head` must end quietly, not panic on a closed pipe.
    unsafe { libc::signal(libc::SIGPIPE, libc::SIG_DFL) };
    let cli = Cli::parse();
    let json = cli.json;
    if let Err(e) = run(cli) {
        if json {
            eprintln!("{}", serde_json::json!({"error": e.to_string(), "code": e.exit_code()}));
        } else {
            eprintln!("kb: {e}");
        }
        std::process::exit(e.exit_code());
    }
}

fn run(cli: Cli) -> error::Result<()> {
    let root = space::root();
    let flag = match &cli.cmd {
        Cmd::Resume { space: Some(s) } => Some(s.as_str()),
        _ => cli.space.as_deref(),
    };
    let ctx = Ctx { own: space::resolve(&root, flag)?, root };
    dispatch(&ctx, cli.cmd, cli.json)
}

fn dispatch(ctx: &Ctx, cmd: Cmd, json: bool) -> error::Result<()> {
    match cmd {
        Cmd::Ls => commands::ls(ctx, json),
        Cmd::Get { target } => commands::get(ctx, &target, json),
        Cmd::Put { target, file, if_updated, heading } => {
            let args = PutArgs { target: &target, file: file.as_deref(), if_updated: if_updated.as_deref(), heading: heading.as_deref() };
            commands::put(ctx, args, json)
        }
        Cmd::Resume { .. } => commands::resume(ctx, json),
        Cmd::Ledger { cmd: LedgerCmd::Add { what, result, proof } } => {
            commands::ledger_add(ctx, &what, &result, proof.as_deref(), json)
        }
        Cmd::Ledger { cmd: LedgerCmd::Tail { n } } => commands::ledger_tail(ctx, n, json),
        Cmd::Find { words, all_public } => commands::find(ctx, &words, all_public, json),
        Cmd::Page { doc, out } => commands::page(ctx, &doc, out.as_deref(), json),
        Cmd::Import { file, doc, public, private, level, entries } => {
            let public = if public { Some(true) } else if private { Some(false) } else { None };
            commands::import(ctx, ImportArgs { file: &file, doc: doc.as_deref(), public, level, entries }, json)
        }
        Cmd::Export { doc, out } => commands::export(ctx, &doc, out.as_deref(), json),
        Cmd::Rm { doc } => commands::rm(ctx, &doc, json),
        Cmd::CheckProof { target } => commands::check_proof(ctx, &target, json),
    }
}
