use anyhow::Result;
use reqwest::multipart::{Form, Part};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct WhisperResponse {
    text: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ChatRespChoice {
    message: ChatMsg,
}
#[derive(Debug, Deserialize)]
struct ChatMsg {
    content: String,
}
#[derive(Debug, Deserialize)]
struct ChatResponse {
    choices: Vec<ChatRespChoice>,
}

pub struct OpenAI {
    client: reqwest::Client,
    key: String,
}

impl OpenAI {
    pub fn new(key: String) -> Self {
        Self {
            client: reqwest::Client::new(),
            key,
        }
    }

    pub async fn transcribe_whisper(
        &self,
        model: &str,
        file_bytes: Vec<u8>,
        filename: &str,
    ) -> Result<String> {
        let part = Part::bytes(file_bytes)
            .file_name(filename.to_string())
            .mime_str("application/octet-stream")?;
        let form = Form::new()
            .text("model", model.to_string())
            .part("file", part);

        let resp = self
            .client
            .post("https://api.openai.com/v1/audio/transcriptions")
            .bearer_auth(&self.key)
            .multipart(form)
            .send()
            .await?
            .error_for_status()?
            .json::<WhisperResponse>()
            .await?;

        Ok(resp.text.unwrap_or_default())
    }

    pub async fn polish_markdown(&self, model: &str, raw_text: &str) -> Result<String> {
        let prompt = format!(
            r#"Format for an Obsidian note. Light touch:
- Fix punctuation & basic grammar; remove fillers.
- Use Markdown headings when topic shifts; lists when I enumerate.
- Add [[WikiLinks]] for clear proper nouns, projects, people, and places to help build out the knowledge graph.
- Keep my wording otherwise.
Output only Markdown.

Text:
"""
{raw}
"""
"#,
            raw = raw_text
        );

        let body = serde_json::json!({
            "model": model,
            "temperature": 0.2,
            "messages": [{ "role": "user", "content": prompt }]
        });

        let resp = self
            .client
            .post("https://api.openai.com/v1/chat/completions")
            .bearer_auth(&self.key)
            .json(&body)
            .send()
            .await?
            .error_for_status()?
            .json::<ChatResponse>()
            .await?;

        Ok(resp
            .choices
            .first()
            .map(|c| c.message.content.trim().to_string())
            .unwrap_or_else(|| raw_text.to_string()))
    }

    pub async fn summarize(&self, model: &str, md_text: &str) -> Result<String> {
        let prompt = format!(
            "Summarize the following as a terse bullet list for the top of an Obsidian note. Keep names and action items. 5 bullets max.\n\n---\n{md}",
            md = md_text
        );

        let body = serde_json::json!({
            "model": model,
            "temperature": 0.1,
            "messages": [{ "role": "user", "content": prompt }]
        });

        let resp = self
            .client
            .post("https://api.openai.com/v1/chat/completions")
            .bearer_auth(&self.key)
            .json(&body)
            .send()
            .await?
            .error_for_status()?
            .json::<ChatResponse>()
            .await?;

        Ok(resp
            .choices
            .first()
            .map(|c| c.message.content.trim().to_string())
            .unwrap_or_default())
    }
}
