use crate::{config::Config, fsutil, openai::AIProcess};
use anyhow::{Context, Result};
use regex::Regex;
use std::path::Path;
use tokio::{fs as tfs, fs::File, io::AsyncReadExt};

fn is_audio(p: &Path) -> bool {
    matches!(
        p.extension()
            .and_then(|s| s.to_str())
            .map(|s| s.to_ascii_lowercase()),
        Some(ref ext) if ["m4a","mp3","wav","flac","ogg","webm"].contains(&ext.as_str())
    )
}

fn is_markdown(p: &Path) -> bool {
    p.extension()
        .and_then(|s| s.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("md"))
}

fn escape_regex(s: &str) -> String {
    regex::escape(s)
}

/// Replace any embed of this audio in markdown files with the transcript.
/// Returns how many notes were modified across the vault.
pub async fn replace_embeds_in_vault(
    vault_root: &Path,
    audio_path: &Path,
    transcript_md: &str,
) -> Result<usize> {
    let base = audio_path
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or_else(|| anyhow::anyhow!("audio missing stem"))?;
    let base_re = escape_regex(base);

    // Accept optional path segments and optional extension
    // 1) Wiki embeds: ![[ ... /? basename ( .ext )? (|alias)? ]]
    let wiki = Regex::new(&format!(
        r#"!\[\[\s*(?:[^\]\|/]*/)*{base}(?:\.[^\]\|./]+)?\s*(?:\|[^\]]*)?\]\]"#,
        base = base_re
    ))?;
    // 2) Markdown embeds/images: ![](... /? basename .ext) or with <> to allow spaces
    let mdimg = Regex::new(&format!(
        r#"!?\[\]\(\s*<?(?:[^)<>]*/)?{base}\.[a-zA-Z0-9]+>?\s*\)"#,
        base = base_re
    ))?;

    let injected = format!(
        "\n<!-- voice:begin {b} -->\n{md}\n<!-- voice:end {b} -->\n",
        b = base,
        md = transcript_md
    );

    let mut total_changed = 0usize;

    for ent in walkdir::WalkDir::new(vault_root)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_file() && is_markdown(e.path()))
    {
        let p = ent.path();

        // read
        let mut content = match tfs::read_to_string(p).await {
            Ok(s) => s,
            Err(_) => continue,
        };
        let before = content.clone();

        // Avoid double-inserting if markers already exist for this base
        if content.contains(&format!("<!-- voice:begin {base} -->")) {
            continue;
        }

        // Replace all matching embeds
        let mut changed = false;
        if wiki.is_match(&content) {
            content = wiki.replace_all(&content, injected.as_str()).to_string();
            changed = true;
        }
        if mdimg.is_match(&content) {
            content = mdimg.replace_all(&content, injected.as_str()).to_string();
            changed = true;
        }

        if changed && content != before {
            tfs::write(p, content).await?;
            total_changed += 1;
        }
    }

    Ok(total_changed)
}

/// returns true if inline md is updated, false if file was not embedded
pub async fn process_one<T: AIProcess>(
    cfg: &Config,
    ai: &T,
    audio_path: &Path,
) -> Result<Option<bool>> {
    // idempotency: skip if .ok exists
    let ok = fsutil::mark_processed(audio_path);
    if ok.exists() {
        return Ok(None);
    }

    // read bytes
    let mut f = File::open(audio_path)
        .await
        .with_context(|| format!("open {}", audio_path.display()))?;
    let mut bytes = Vec::new();
    f.read_to_end(&mut bytes).await?;

    // STT
    let filename = audio_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("audio.bin")
        .to_string();
    let raw = ai
        .transcribe(cfg.whisper_model.clone(), bytes, filename)
        .await
        .with_context(|| "whisper transcription failed")?;

    // LLM polish
    let polished = ai
        .polish_to_md(cfg.polish_model.clone(), raw)
        .await
        .with_context(|| "polish markdown failed")?;

    // Optional summary at top
    let final_md = if cfg.make_summary {
        match ai
            .summarise(cfg.polish_model.clone(), polished.clone())
            .await
        {
            Ok(s) if !s.trim().is_empty() => {
                format!("> **Summary**\n{}\n\n---\n\n{}", s.trim(), polished)
            }
            _ => polished,
        }
    } else {
        polished
    };

    // Try to inline into any notes that embed this audio
    let replaced_count = replace_embeds_in_vault(&cfg.vault_root, audio_path, &final_md).await?;

    let is_inlined = if replaced_count > 0 {
        true
    } else {
        // If no note referenced it, write a standalone .md next to the audio
        let base = audio_path
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or_else(|| anyhow::anyhow!("audio missing stem"))?
            .to_string();
        let parent = audio_path.parent().unwrap_or(&cfg.vault_root);
        let _ = fsutil::write_markdown(parent, &base, &final_md)?;
        false
    };

    // Move audio to archive and mark processed
    let _moved = fsutil::move_file(audio_path, &cfg.archive_audio)?;
    std::fs::write(ok, b"")?;

    Ok(Some(is_inlined))
}

pub async fn scan_and_process<T: AIProcess>(cfg: &Config, ai: &T) -> Result<usize> {
    let mut count = 0;
    for entry in walkdir::WalkDir::new(&cfg.vault_root)
        .into_iter()
        .filter_entry(|e| {
            // skip archive folder
            !e.path().starts_with(&cfg.archive_audio)
        })
    {
        let entry = entry?;
        let p = entry.path();
        if entry.file_type().is_file() && is_audio(p) {
            let did_process_one = process_one(cfg, ai, p).await?.is_some();
            if did_process_one {
                count += 1;
            }
        }
    }
    Ok(count)
}
