mod config;
mod fsutil;
mod openai;
mod pipeline;

use anyhow::Result;
use config::Config;
use notify::{
    Config as NotifyConfig, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher,
};
use openai::OpenAI;
use std::sync::mpsc::channel;
use tokio::runtime::Runtime;

fn main() -> Result<()> {
    let cfg = Config::load()?;
    fsutil::ensure_dir(&cfg.vault_root)?;
    fsutil::ensure_dir(&cfg.archive_audio)?;

    let ai = OpenAI::new(cfg.openai_api_key.clone());

    // initial scan
    let rt = Runtime::new()?;
    rt.block_on(async {
        let n = pipeline::scan_and_process(&cfg, &ai).await?;
        if n > 0 {
            eprintln!("processed {n} existing audio file(s)");
        }
        Ok::<_, anyhow::Error>(())
    })?;

    // notify v6: callback + Config
    let (tx, rx) = channel::<notify::Result<Event>>();
    let mut watcher = RecommendedWatcher::new(
        move |res| {
            // forward into our channel
            let _ = tx.send(res);
        },
        NotifyConfig::default(),
    )?;
    watcher.watch(&cfg.vault_root, RecursiveMode::Recursive)?;

    eprintln!("Watching {}", cfg.vault_root.display());

    loop {
        match rx.recv() {
            Ok(Ok(ev)) => {
                // only react to creates/modifies
                if matches!(ev.kind, EventKind::Create(_) | EventKind::Modify(_)) {
                    let cfg2 = cfg.clone();
                    let ai2 = OpenAI::new(cfg.openai_api_key.clone());
                    rt.block_on(async {
                        // light, safe to run on every burst
                        let _ = pipeline::scan_and_process(&cfg2, &ai2).await;
                    });
                }
            }
            Ok(Err(e)) => eprintln!("watch error: {e:?}"),
            Err(e) => eprintln!("channel error: {e:?}"),
        }
    }
}
