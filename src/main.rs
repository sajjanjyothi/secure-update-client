use clap::{Parser};
mod firmware_checker;
use crate::firmware_checker::firmware_checker::check_firmware;
use std::{env, time::Duration};
use tokio::time;
use anyhow::Result;

const FIRMWARE_CHECK_INTERVAL:u64 = 10;

#[derive(Parser)]
#[command(author, version, about, long_about = None)]
struct Args{
    updater_url : String,
    device_id: String,
}

#[tokio::main]
async fn main() -> Result<()> {
    let args = Args::parse();
    env::set_var("RUST_LOG", "info");
    env_logger::init();
    let interval = time::interval(Duration::from_secs(FIRMWARE_CHECK_INTERVAL));

    tokio::pin!(interval); 
    loop {
        interval.tick().await;
        check_firmware(args.updater_url.clone(),args.device_id.clone()).await?;
    }  
    Ok(())
}
