//! `holdmap changes`: the kept local timeline of names, ports and times.

use anyhow::Result;
use clap::Args;
use holdmap_core::store::Store;

#[derive(Args, Debug)]
pub struct ChangesArgs {
    /// Machine-readable JSON output.
    #[arg(long)]
    pub json: bool,
    /// How many newest events to show.
    #[arg(long, default_value_t = 20)]
    pub limit: usize,
}

pub fn run(a: &ChangesArgs) -> Result<u8> {
    let store = Store::open_default();
    let events = holdmap_core::changes::list(store.dir(), a.limit.clamp(1, 200));
    if a.json {
        println!("{}", serde_json::to_string_pretty(&events)?);
    } else if events.is_empty() {
        println!("No recent changes.");
    } else {
        for event in events {
            println!("{}", event.text);
        }
    }
    Ok(crate::exit::OK)
}
