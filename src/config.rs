use serde::Deserialize;
use std::{
    env,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, Deserialize)]
pub struct Config {
    /// Root of your local vault clone/mirror
    pub vault_root: PathBuf,

    /// (Legacy / optional) Where mobile drops audio (relative to vault). Not used in "in-place" mode.
    pub inbox_audio: PathBuf,

    /// (Legacy / optional) Where to write transcripts (relative to vault). Not used in "in-place" mode.
    pub transcript_dir: PathBuf,

    /// Where to move processed audio (absolute or relative to vault root)
    pub archive_audio: PathBuf,

    /// OpenAI API key
    pub openai_api_key: String,

    /// Models
    pub whisper_model: String,
    pub polish_model: String,

    /// Optional summary on/off
    pub make_summary: bool,
}

impl Config {
    pub fn load() -> anyhow::Result<Self> {
        // .env for dev; systemd can inject env vars in production
        let _ = dotenvy::dotenv();

        let vault_root = PathBuf::from(req("VAULT_ROOT")?);

        // legacy vars kept for compatibility; not used by the new pipeline
        let inbox_audio =
            vault_root.join(env::var("INBOX_AUDIO").unwrap_or_else(|_| "Inbox/Audio".into()));
        let transcript_dir =
            vault_root.join(env::var("TRANSCRIPT_DIR").unwrap_or_else(|_| "Inbox/Voice".into()));

        // allow absolute or relative path for archive
        let archive_var =
            env::var("ARCHIVE_AUDIO").unwrap_or_else(|_| "/srv/obsidian/archive-audio".into());
        let archive_audio = PathBuf::from(if PathBuf::from(&archive_var).is_absolute() {
            archive_var
        } else {
            vault_root.join(archive_var).to_string_lossy().into_owned()
        });

        Ok(Self {
            vault_root,
            inbox_audio,
            transcript_dir,
            archive_audio,
            openai_api_key: req("OPENAI_API_KEY")?,
            whisper_model: env::var("WHISPER_MODEL").unwrap_or_else(|_| "whisper-1".into()),
            polish_model: env::var("POLISH_MODEL").unwrap_or_else(|_| "gpt-4o-mini".into()),
            make_summary: env::var("MAKE_SUMMARY")
                .ok()
                .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
                .unwrap_or(true),
        })
    }

    pub fn for_tests(vault_path: &Path, archive_audio_path: &Path) -> Self {
        let vault_root = PathBuf::from(vault_path);
        let archive_audio = PathBuf::from(archive_audio_path);

        Self {
            vault_root,
            archive_audio,
            inbox_audio: PathBuf::from(""),
            transcript_dir: PathBuf::from(""),
            openai_api_key: String::from("dummy key"),
            whisper_model: String::from("some transcription model"),
            polish_model: String::from("some LLM"),
            make_summary: true,
        }
    }
}

fn req(key: &str) -> anyhow::Result<String> {
    std::env::var(key).map_err(|_| anyhow::anyhow!("missing env var {key}"))
}
