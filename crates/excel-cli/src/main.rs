mod skill;
use anyhow::{Context, Result};
use clap::{Args, Parser, Subcommand};
use excel_draw_core::{Document, Project, reverse};
use std::{
    io::Write,
    path::{Path, PathBuf},
};

#[derive(Parser)]
#[command(
    version,
    about = "Compile JSX/TSX workbooks, inspect their cells and export editable Excel files."
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}
#[derive(Args)]
struct Input {
    /// JSX or TSX module exporting a Workbook or a data function
    entry: PathBuf,
    /// JSON input passed to the default export
    #[arg(long)]
    data: Option<PathBuf>,
    /// Workspace boundary for imports (default: directory of the entry)
    #[arg(long)]
    root: Option<PathBuf>,
}
impl Input {
    fn evaluate(self) -> Result<Document> {
        let entry = self
            .entry
            .canonicalize()
            .with_context(|| self.entry.display().to_string())?;
        let project = Project::open(
            self.root
                .as_deref()
                .unwrap_or(entry.parent().context("missing parent")?),
        )?;
        let data = match self.data {
            Some(p) => serde_json::from_slice(
                &std::fs::read(&p).with_context(|| p.display().to_string())?,
            )?,
            None => serde_json::Value::Null,
        };
        project.compile(entry, &data)
    }
}
#[derive(Args)]
struct Output {
    #[arg(short, long)]
    output: PathBuf,
    #[arg(long)]
    force: bool,
}
impl Output {
    fn write(&self, ext: &str, bytes: &[u8]) -> Result<()> {
        let p = &self.output;
        anyhow::ensure!(
            p.extension().is_some_and(|s| s.eq_ignore_ascii_case(ext)),
            "expected .{ext} output"
        );
        let mut tmp = tempfile::NamedTempFile::new_in(p.parent().unwrap_or(Path::new(".")))?;
        tmp.write_all(bytes)?;
        if self.force {
            tmp.persist(p)?;
        } else {
            tmp.persist_noclobber(p)
                .context("cannot create output (use --force to replace)")?;
        }
        println!("{}", p.display());
        Ok(())
    }
}
#[derive(Subcommand)]
enum SkillAction {
    /// Write the bundled skill to PARENT/excel-draw
    Install { parent: PathBuf },
}
#[derive(Subcommand)]
enum Command {
    /// Manage the bundled Excel Draw skill
    Skill {
        #[command(subcommand)]
        action: SkillAction,
    },
    /// Validate workbook semantics without writing files
    #[command(alias = "validate")]
    Check {
        #[command(flatten)]
        input: Input,
        /// Return an error if a formula could not be evaluated
        #[arg(long)]
        strict: bool,
    },
    /// Return the incremental preview patch between two versions
    Diff {
        before: PathBuf,
        after: PathBuf,
        #[arg(long)]
        root: Option<PathBuf>,
        #[arg(long)]
        before_data: Option<PathBuf>,
        #[arg(long)]
        after_data: Option<PathBuf>,
    },
    /// Emit JSON rows, A1 addresses, formatting and source locations
    Preview(Input),
    /// Export an editable .xlsx workbook
    #[command(alias = "render")]
    Build {
        #[command(flatten)]
        input: Input,
        #[command(flatten)]
        output: Output,
    },
    /// Convert a supported workbook to TSX
    Reverse {
        input: PathBuf,
        #[command(flatten)]
        output: Output,
    },
    /// Print the DSL contract
    Spec {
        #[arg(long)]
        json: bool,
    },
}
fn main() -> Result<()> {
    match Cli::parse().command {
        Command::Skill {
            action: SkillAction::Install { parent },
        } => skill::install(&parent)?,
        Command::Diff {
            before,
            after,
            root,
            before_data,
            after_data,
        } => {
            let mut session = excel_draw_core::Session::default();
            session.update(
                Input {
                    entry: before,
                    data: before_data,
                    root: root.clone(),
                }
                .evaluate()?,
            );
            let patch = session.update(
                Input {
                    entry: after,
                    data: after_data,
                    root,
                }
                .evaluate()?,
            );
            serde_json::to_writer(std::io::stdout().lock(), &patch)?;
            println!();
        }
        Command::Check { input, strict } => {
            let doc = input.evaluate()?;
            let sheets: Vec<_> = doc
                .ir()
                .workbook
                .children
                .iter()
                .filter(|s| matches!(s["type"].as_str(), Some("Worksheet" | "Chartsheet")))
                .map(|s| &s["props"]["name"])
                .collect();
            let snapshot = doc.snapshot();
            let ok = snapshot["diagnostics"].as_array().unwrap().is_empty();
            println!(
                "{}",
                serde_json::json!({"valid":!strict||ok,"sheets":sheets,"calculation":snapshot["calculation"],"diagnostics":snapshot["diagnostics"]})
            );
            anyhow::ensure!(!strict || ok, "formula diagnostics reported");
        }
        Command::Preview(input) => {
            serde_json::to_writer(std::io::stdout().lock(), input.evaluate()?.snapshot())?;
            println!();
        }
        Command::Build { input, output } => output.write("xlsx", &input.evaluate()?.xlsx()?)?,
        Command::Reverse { input, output } => output.write("tsx", reverse(&input)?.as_bytes())?,
        Command::Spec { json } => print!(
            "{}",
            if json {
                include_str!("../../../spec/ir-v1.schema.json")
            } else {
                include_str!("../../../docs/dsl.md")
            }
        ),
    }
    Ok(())
}
