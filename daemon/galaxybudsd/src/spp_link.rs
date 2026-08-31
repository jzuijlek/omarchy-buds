//! Owns the Bluetooth RFCOMM connection to the Galaxy Buds 3 Pro and the
//! Samsung SPP session running over it: connecting, reconnecting after the
//! socket resets, and translating frames into `Status` updates.

use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result};
use bluer::rfcomm::{Profile, ProfileHandle, ReqError, Role, Stream};
use bluer::{Address, Device, Session, Uuid};
use futures::StreamExt;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::{mpsc, Mutex};

use galaxybuds_common::{
    apply_frame, encode, feed_frames, is_buds3_pro_uuids, looks_like_buds3_pro_name, AncMode,
    Status, MSG_NOISE_CONTROLS, SPP_UUID,
};

use crate::status_writer::StatusWriter;

pub type CommandTx = mpsc::Sender<Command>;

#[derive(Debug, Clone)]
pub enum Command {
    SetAnc(i32),
}

/// Runs forever: connect, serve, and on any disconnect wait briefly and try
/// again.
pub async fn run(
    session: Session,
    addr: Address,
    status: Arc<Mutex<Status>>,
    commands: mpsc::Receiver<Command>,
    writer: StatusWriter,
) -> Result<()> {
    let adapter = session.default_adapter().await?;
    let dev = adapter.device(addr)?;
    let commands = Arc::new(Mutex::new(commands));

    loop {
        {
            let mut st = status.lock().await;
            st.device_name = dev.alias().await.unwrap_or_default();
            st.model_name = "Galaxy Buds 3 Pro".to_string();
            writer.publish(&st).await;
        }

        match run_once(&session, &dev, &status, &commands, &writer).await {
            Ok(()) => tracing::warn!("spp session ended, reconnecting"),
            Err(err) => tracing::warn!(error = ?err, "spp session failed, reconnecting"),
        }

        {
            let still_paired = dev.is_connected().await.unwrap_or(false);
            let mut st = status.lock().await;
            st.connected = still_paired;
            writer.publish(&st).await;
        }

        tokio::time::sleep(Duration::from_millis(1500)).await;
    }
}

async fn run_once(
    session: &Session,
    dev: &Device,
    status: &Arc<Mutex<Status>>,
    commands: &Arc<Mutex<mpsc::Receiver<Command>>>,
    writer: &StatusWriter,
) -> Result<()> {
    tracing::info!("connecting to Galaxy Buds SPP profile");
    let mut stream = connect_spp_rfcomm(session, dev).await?;
    tracing::info!("SPP profile connected");

    {
        let mut st = status.lock().await;
        st.connected = true;
        writer.publish(&st).await;
    }

    // A set of the current mode is ignored by the buds if they already match,
    // but sending Off as a probe is wrong. Just wait; firmware pushes
    // EXTENDED_STATUS_UPDATED after the SPP link comes up.

    let mut buf = Vec::new();
    let mut read_buf = [0u8; 1024];
    loop {
        let mut commands = commands.lock().await;
        tokio::select! {
            biased;
            cmd = commands.recv() => {
                drop(commands);
                match cmd {
                    Some(Command::SetAnc(mode)) => {
                        let Some(anc) = AncMode::from_wire(mode) else {
                            tracing::warn!(mode, "refusing to send unknown anc mode");
                            continue;
                        };
                        let frame = encode(MSG_NOISE_CONTROLS, &[anc as u8]);
                        if let Err(err) = stream.write_all(&frame).await {
                            return Err(err.into());
                        }
                    }
                    None => return Ok(()),
                }
            }
            read = stream.read(&mut read_buf) => {
                drop(commands);
                let n = match read {
                    Ok(0) => anyhow::bail!("spp socket closed"),
                    Ok(n) => n,
                    Err(err) => return Err(err.into()),
                };
                let frames = feed_frames(&mut buf, &read_buf[..n]);
                if frames.is_empty() {
                    continue;
                }
                let mut st = status.lock().await;
                let mut changed = false;
                for frame in frames {
                    tracing::debug!(msg_id = frame.msg_id, payload_len = frame.payload.len(), "spp frame");
                    changed |= apply_frame(&mut st, &frame);
                }
                if changed {
                    writer.publish(&st).await;
                }
            }
        }
    }
}

// Standard Serial Port Profile, which Buds 3 Pro also advertise alongside the
// vendor UUID. SmepSpp is GalaxyBudsClient's "alt mode" UUID, present on this pair.
const SPP_STANDARD: &str = "00001101-0000-1000-8000-00805f9b34fb";
const SPP_SMEP: &str = "f8620674-a1ed-41ab-a8b9-de9ad655729d";

async fn connect_spp_rfcomm(session: &Session, dev: &Device) -> Result<Stream> {
    if !dev.is_connected().await.unwrap_or(false) {
        match tokio::time::timeout(Duration::from_secs(5), dev.connect()).await {
            Ok(Ok(())) => tracing::debug!("bluez connect succeeded"),
            Ok(Err(err)) => tracing::warn!(error = ?err, "bluez connect failed, trying spp anyway"),
            Err(_) => tracing::warn!("bluez connect timed out, trying spp anyway"),
        }
    }

    for uuid_str in [SPP_UUID, SPP_SMEP, SPP_STANDARD] {
        match tokio::time::timeout(Duration::from_secs(6), connect_via_profile(session, dev, uuid_str))
            .await
        {
            Ok(Ok(stream)) => {
                tracing::info!(uuid = uuid_str, "spp profile connected");
                return Ok(stream);
            }
            Ok(Err(err)) => tracing::warn!(uuid = uuid_str, error = ?err, "spp profile connect failed"),
            Err(_) => tracing::warn!(uuid = uuid_str, "spp profile connect timed out"),
        }
    }

    // SDP-less fallback used when BlueZ never delivers a NewConnection for the
    // profile UUID. Galaxy Buds typically bind the manager channel on 1 or 2.
    let addr = dev.address();
    for channel in [1u8, 2, 3, 4, 5, 8] {
        let sa = bluer::rfcomm::SocketAddr::new(addr, channel);
        match tokio::time::timeout(Duration::from_secs(3), Stream::connect(sa)).await {
            Ok(Ok(stream)) => {
                tracing::info!(channel, "rfcomm channel connected");
                return Ok(stream);
            }
            Ok(Err(err)) => tracing::debug!(channel, error = ?err, "rfcomm channel failed"),
            Err(_) => tracing::debug!(channel, "rfcomm channel timed out"),
        }
    }

    anyhow::bail!("could not open an SPP/RFCOMM session to the Galaxy Buds")
}

async fn connect_via_profile(session: &Session, dev: &Device, uuid_str: &str) -> Result<Stream> {
    let uuid = Uuid::parse_str(uuid_str).expect("SPP UUID is valid");
    let profile = Profile {
        uuid,
        role: Some(Role::Client),
        require_authentication: Some(false),
        require_authorization: Some(false),
        auto_connect: Some(false),
        ..Default::default()
    };

    let mut handle = session.register_profile(profile).await?;

    let stream = tokio::try_join!(
        try_connect_profile(dev, uuid),
        accept_profile_request(&mut handle, dev.address()),
    )?
    .1;

    Ok(stream)
}

async fn try_connect_profile(dev: &Device, uuid: Uuid) -> Result<()> {
    const MAX_TRIES: u32 = 3;
    let mut attempt = 0;

    loop {
        match tokio::time::timeout(Duration::from_secs(4), dev.connect_profile(&uuid)).await {
            Ok(Ok(())) => return Ok(()),
            Ok(Err(err)) if attempt < MAX_TRIES => {
                attempt += 1;
                tracing::warn!(error = ?err, attempt, "connecting spp profile failed, retrying");
                tokio::time::sleep(Duration::from_millis(400)).await;
            }
            Ok(Err(err)) => return Err(err.into()),
            Err(_) if attempt < MAX_TRIES => {
                attempt += 1;
                tracing::warn!(attempt, "connecting spp profile timed out, retrying");
            }
            Err(_) => anyhow::bail!("connecting spp profile timed out"),
        }
    }
}

async fn accept_profile_request(handle: &mut ProfileHandle, address: Address) -> Result<Stream> {
    while let Some(req) = handle.next().await {
        if req.device() == address {
            return Ok(req.accept()?);
        }
        req.reject(ReqError::Rejected);
    }
    anyhow::bail!("profile handle closed without a connection request")
}

pub async fn resolve_device_address(session: &Session, device: Option<&str>) -> Result<Address> {
    use std::str::FromStr;

    if let Some(device) = device {
        return Address::from_str(device)
            .with_context(|| format!("invalid device address: {device}"));
    }

    let adapter = session.default_adapter().await?;
    let spp = Uuid::parse_str(SPP_UUID).expect("SPP_UUID is a valid UUID");

    let mut fallback = None;
    for addr in adapter.device_addresses().await? {
        let dev = adapter.device(addr)?;
        let alias = dev.alias().await.unwrap_or_default();
        let Ok(Some(uuids)) = dev.uuids().await else {
            if looks_like_buds3_pro_name(&alias) {
                fallback = Some(addr);
            }
            continue;
        };

        let uuid_strings: Vec<String> = uuids.iter().map(|u| u.to_string()).collect();
        if is_buds3_pro_uuids(&uuid_strings) {
            return Ok(addr);
        }
        if uuids.contains(&spp) && looks_like_buds3_pro_name(&alias) {
            return Ok(addr);
        }
        if uuids.contains(&spp) && fallback.is_none() {
            fallback = Some(addr);
        }
        if looks_like_buds3_pro_name(&alias) {
            fallback = Some(addr);
        }
    }

    fallback.ok_or_else(|| {
        anyhow::anyhow!(
            "no paired Galaxy Buds 3 Pro found; pair them first, or pass --device <MAC>"
        )
    })
}
