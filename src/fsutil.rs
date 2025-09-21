use anyhow::{Context, Result};
use chrono::Local;
use std::{
    fs,
    path::{Path, PathBuf},
};

pub fn ensure_dir(p: &Path) -> Result<()> {
    fs::create_dir_all(p).with_context(|| format!("create_dir_all {}", p.display()))
}

pub fn mark_processed(audio: &Path) -> PathBuf {
    let mut p = audio.to_path_buf();
    let ext = p.extension().and_then(|s| s.to_str()).unwrap_or("");
    p.set_extension(format!("{ext}.ok"));
    p
}

pub fn stamp() -> String {
    Local::now().format("%Y-%m-%d %H:%M").to_string()
}

pub fn write_markdown(target_dir: &Path, base_name: &str, content: &str) -> Result<PathBuf> {
    ensure_dir(target_dir)?;
    let file = target_dir.join(format!("{base_name}.md"));
    let mut final_content = String::new();
    final_content.push_str(&format!("---\ncreated: {}\n---\n\n", stamp()));
    final_content.push_str(content);
    std::fs::write(&file, final_content).with_context(|| format!("write {}", file.display()))?;
    Ok(file)
}

pub fn move_file(src: &Path, dest_dir: &Path) -> Result<PathBuf> {
    ensure_dir(dest_dir)?;
    let dest = dest_dir.join(src.file_name().unwrap());
    std::fs::rename(src, &dest)
        .with_context(|| format!("move {} -> {}", src.display(), dest.display()))?;
    Ok(dest)
}
