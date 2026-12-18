use std::fs;
use std::path::{Path, PathBuf};

/// Embedded Field Notes starter project files so the native binary is completely
/// self-contained with zero external asset lookup needed on first launch.
const STARTER_FILES: &[(&str, &str)] = &[
    ("main.tex", include_str!("../starter/main.tex")),
    ("draftroom.sty", include_str!("../starter/draftroom.sty")),
    ("references.bib", include_str!("../starter/references.bib")),
    (
        "sections/observations.tex",
        include_str!("../starter/sections/observations.tex"),
    ),
];

pub fn write_starter_project(directory: &Path) -> std::io::Result<()> {
    fs::create_dir_all(directory)?;
    for (rel, content) in STARTER_FILES {
        let target = directory.join(rel);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(target, content)?;
    }
    Ok(())
}

pub fn ensure_example_project(user_data: &Path) -> std::io::Result<PathBuf> {
    let dir = user_data.join("projects").join("Field Notes");
    if !dir.exists() {
        write_starter_project(&dir)?;
    }
    Ok(dir)
}

pub fn default_new_project_tex() -> &'static str {
    concat!(
        "\\documentclass[11pt]{article}\n",
        "\\usepackage[margin=1in]{geometry}\n",
        "\n",
        "\\begin{document}\n",
        "\n",
        "\\section{Introduction}\n",
        "\n",
        "\\end{document}\n"
    )
}
