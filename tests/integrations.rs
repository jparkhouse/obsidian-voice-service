use anyhow::{Context, Ok, Result};
use obsidian_voice::{config::Config, openai::AIProcess, pipeline};
use std::fs;
use tempfile::TempDir;

#[test]
fn mocked_intergration_test_triggers_and_resolves() -> Result<()> {
    struct MockAI {}

    #[allow(unused_variables)]
    impl AIProcess for MockAI {
        async fn transcribe(
            &self,
            model: String,
            file_bytes: Vec<u8>,
            filename: String,
        ) -> Result<String> {
            Ok("I used Rust with Obsidian. remind me to email Alex tomorrow at 9.".into())
        }

        async fn polish_to_md(&self, model: String, raw_text: String) -> Result<String> {
            Ok(format!(
                "> **Summary**\n- demo\n\n## Body\n{raw_text}\n\n## Tasks\n- [ ] email [[Alex]] 📅 2099-01-02 ⏰ 09:00"
            ))
        }

        async fn summarise(&self, model: String, md_text: String) -> Result<String> {
            Ok("• demo".into())
        }
    }

    let mock_ai = MockAI {};

    let tmp_dir = TempDir::new().with_context(|| "creating temp directory using TempDir")?;
    let vault_path = tmp_dir.path().to_path_buf();
    let archive_path = tmp_dir.path().join("archive");
    std::fs::create_dir_all(&archive_path).with_context(|| "creating archive directory")?;
    let cfg = Config::for_tests(&vault_path, &archive_path);

    fs::write(vault_path.join("hello.webm"), b"fake")
        .with_context(|| "writing to fake webm file")?;
    fs::write(vault_path.join("note.md"), "Hi\n![[hello.webm]]\nBye\n")
        .with_context(|| "creating dummy markdown doc")?;

    let rt = tokio::runtime::Runtime::new()?;
    rt.block_on(async {
        let n = pipeline::scan_and_process(&cfg, &mock_ai).await?;
        assert_eq!(n, 1);
        Ok(())
    })?;

    // assert
    let final_note =
        fs::read_to_string(vault_path.join("note.md")).with_context(|| "reading final file")?;
    assert!(final_note.contains("<!-- voice:begin hello -->"));
    assert!(final_note.contains("- [ ]"), "expected a task line");
    assert!(archive_path.join("hello.webm").exists());
    assert!(vault_path.join("hello.webm.ok").exists());

    Ok(())
}
