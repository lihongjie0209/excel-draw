//! Ship the skill with the binary. Never merge into an existing installation.
use anyhow::{Result, ensure};
use std::{fs, path::Path};
macro_rules! resources {
    ($($name:literal),+ $(,)?) => {
        &[$(($name,include_str!(concat!("../../../skills/excel-draw/",$name)))),+]
    };
}
const FILES: &[(&str, &str)] = resources![
    "SKILL.md",
    "agents/openai.yaml",
    "references/workbook.md",
    "references/inspection.md",
    "assets/components.tsx",
    "assets/report.tsx",
    "assets/sales.json",
];
pub fn install(parent: &Path) -> Result<()> {
    let target = parent.join("excel-draw");
    ensure!(
        !target.try_exists()?,
        "{} already exists, choose a fresh directory",
        target.display()
    );
    fs::create_dir_all(parent)?;
    let dir = tempfile::tempdir_in(parent)?;
    for (name, text) in FILES {
        let path = dir.path().join(name);
        fs::create_dir_all(path.parent().unwrap())?;
        fs::write(path, text)?;
    }
    fs::rename(dir.path(), &target)?;
    println!("{}", target.display());
    Ok(())
}
