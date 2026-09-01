//! Host codec side channel: `pactl` against this pair's BlueZ card.
//! Failures omit the codec object rather than taking the daemon down.

use std::sync::Arc;
use std::time::Duration;

use bluer::Address;
use tokio::sync::Mutex;

use galaxybuds_common::{read_codecs, Status};

use crate::status_writer::StatusWriter;

const PACTL_TIMEOUT: Duration = Duration::from_secs(3);
const POLL_INTERVAL: Duration = Duration::from_secs(3);

pub async fn run(
    addr: Address,
    status: Arc<Mutex<Status>>,
    writer: StatusWriter,
) -> anyhow::Result<()> {
    let mut interval = tokio::time::interval(POLL_INTERVAL);
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        interval.tick().await;
        refresh(addr, &status, &writer).await;
    }
}

pub async fn refresh(addr: Address, status: &Arc<Mutex<Status>>, writer: &StatusWriter) {
    let address = addr.to_string().to_ascii_uppercase();
    let cards = pactl(&["-f", "json", "list", "cards"]).await;
    let sinks = pactl(&["-f", "json", "list", "sinks"]).await;
    let next = if cards.is_empty() {
        None
    } else {
        read_codecs(&cards, &sinks, &address)
    };

    let mut st = status.lock().await;
    if st.codec != next {
        st.codec = next;
        writer.publish(&st).await;
    }
}

pub async fn set_profile(
    addr: Address,
    profile: &str,
    status: &Arc<Mutex<Status>>,
    writer: &StatusWriter,
) -> String {
    refresh(addr, status, writer).await;

    let card = {
        let st = status.lock().await;
        let Some(codec) = st.codec.as_ref() else {
            return "error: no PipeWire card for this pair".to_string();
        };
        if !codec.options.iter().any(|option| option.value == profile) {
            return "error: that codec is not offered".to_string();
        }
        codec.card.clone()
    };

    let ok = pactl_ok(&["set-card-profile", &card, profile]).await;
    if !ok {
        return format!("error: pactl refused set-card-profile {card} {profile}");
    }
    refresh(addr, status, writer).await;
    "ok".to_string()
}

async fn pactl(args: &[&str]) -> String {
    match tokio::time::timeout(
        PACTL_TIMEOUT,
        tokio::process::Command::new("pactl").args(args).output(),
    )
    .await
    {
        Ok(Ok(output)) if output.status.success() => {
            String::from_utf8_lossy(&output.stdout).into_owned()
        }
        _ => String::new(),
    }
}

async fn pactl_ok(args: &[&str]) -> bool {
    match tokio::time::timeout(
        PACTL_TIMEOUT,
        tokio::process::Command::new("pactl").args(args).output(),
    )
    .await
    {
        Ok(Ok(output)) => output.status.success(),
        _ => false,
    }
}
