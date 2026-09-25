//! Owns the Bluetooth RFCOMM connection to a Galaxy Buds pair and the
//! Samsung SPP session running over it: connecting, reconnecting after the
//! socket resets, and translating frames into `Status` updates.

use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result};
use bluer::rfcomm::{Profile, ProfileHandle, ReqError, Role, Stream};
use bluer::{Address, Device, DeviceEvent, DeviceProperty, Session, Uuid};
use futures::StreamExt;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::{mpsc, Mutex};

use galaxybuds_common::{
    apply_frame, encode_for_model, feed_frames_for_model, identify, looks_like_galaxy_buds_name,
    AncMode, Model, Status, MSG_NOISE_CONTROLS, MSG_SET_SEAMLESS_CONNECTION, MSG_SET_SPATIAL_AUDIO,
    SPP_LEGACY, SPP_NEW, SPP_SMEP, SPP_STANDARD,
};

use crate::status_writer::StatusWriter;

pub type CommandTx = mpsc::Sender<Command>;

#[derive(Debug, Clone)]
pub enum Command {
    SetAnc(i32),
    SetSpatial(bool),
    SetSeamless(bool),
}

/// Runs forever: connect, serve, and on any disconnect wait briefly and try
/// again.
pub async fn run(
    session: Session,
    addr: Address,
    model: Model,
    status: Arc<Mutex<Status>>,
    commands: mpsc::Receiver<Command>,
    writer: StatusWriter,
) -> Result<()> {
    let adapter = session.default_adapter().await?;
    let dev = adapter.device(addr)?;
    let commands = Arc::new(Mutex::new(commands));

    loop {
        if !dev.is_connected().await.unwrap_or(false) {
            {
                let mut st = status.lock().await;
                st.connected = false;
                st.device_name = dev.alias().await.unwrap_or_default();
                st.apply_model(model);
                writer.publish(&st).await;
            }
            wait_for_connection(&dev).await;
        }

        {
            let mut st = status.lock().await;
            st.device_name = dev.alias().await.unwrap_or_default();
            st.apply_model(model);
            writer.publish(&st).await;
        }

        match run_once(&session, &dev, model, &status, &commands, &writer).await {
            Ok(()) => tracing::warn!("spp session ended, reconnecting"),
            Err(err) => tracing::warn!(error = ?err, "spp session failed, reconnecting"),
        }

        let still_connected = dev.is_connected().await.unwrap_or(false);
        {
            let mut st = status.lock().await;
            st.connected = still_connected;
            writer.publish(&st).await;
        }

        if still_connected {
            tokio::time::sleep(Duration::from_secs(3)).await;
        }
    }
}

async fn wait_for_connection(dev: &Device) {
    tracing::info!("waiting for Galaxy Buds to connect to BlueZ");
    let mut events = match dev.events().await {
        Ok(events) => events,
        Err(err) => {
            tracing::warn!(error = ?err, "failed to listen for device events");
            tokio::time::sleep(Duration::from_secs(5)).await;
            return;
        }
    };

    if dev.is_connected().await.unwrap_or(false) {
        tracing::info!("device connected to BlueZ");
        return;
    }

    while let Some(event) = events.next().await {
        if let DeviceEvent::PropertyChanged(DeviceProperty::Connected(true)) = event {
            tracing::info!("device connected to BlueZ");
            return;
        }
    }

    tokio::time::sleep(Duration::from_secs(5)).await;
}

async fn run_once(
    session: &Session,
    dev: &Device,
    model: Model,
    status: &Arc<Mutex<Status>>,
    commands: &Arc<Mutex<mpsc::Receiver<Command>>>,
    writer: &StatusWriter,
) -> Result<()> {
    tracing::info!(
        model = model.slug(),
        "connecting to Galaxy Buds SPP profile"
    );
    let mut stream = connect_spp_rfcomm(session, dev, model).await?;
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
                        let frame = encode_for_model(model, MSG_NOISE_CONTROLS, &[anc as u8]);
                        if let Err(err) = stream.write_all(&frame).await {
                            return Err(err.into());
                        }
                    }
                    Some(Command::SetSpatial(on)) => {
                        let frame = encode_for_model(model, MSG_SET_SPATIAL_AUDIO, &[u8::from(on)]);
                        if let Err(err) = stream.write_all(&frame).await {
                            return Err(err.into());
                        }
                    }
                    Some(Command::SetSeamless(on)) => {
                        let frame =
                            encode_for_model(model, MSG_SET_SEAMLESS_CONNECTION, &[u8::from(!on)]);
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
                let frames = feed_frames_for_model(model, &mut buf, &read_buf[..n]);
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

fn spp_uuid_candidates(model: Model) -> Vec<&'static str> {
    let preferred = model.preferred_spp_uuid();
    let mut uuids = vec![preferred];
    for extra in [SPP_NEW, SPP_SMEP, SPP_STANDARD, SPP_LEGACY] {
        if extra != preferred {
            uuids.push(extra);
        }
    }
    uuids
}

async fn connect_spp_rfcomm(session: &Session, dev: &Device, model: Model) -> Result<Stream> {
    if !dev.is_connected().await.unwrap_or(false) {
        anyhow::bail!("device is not connected to BlueZ");
    }

    for uuid_str in spp_uuid_candidates(model) {
        match tokio::time::timeout(
            Duration::from_secs(6),
            connect_via_profile(session, dev, uuid_str),
        )
        .await
        {
            Ok(Ok(stream)) => {
                tracing::info!(uuid = uuid_str, "spp profile connected");
                return Ok(stream);
            }
            Ok(Err(err)) => {
                tracing::warn!(uuid = uuid_str, error = ?err, "spp profile connect failed")
            }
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

pub struct ResolvedDevice {
    pub addr: Address,
    pub model: Model,
}

pub async fn resolve_device(session: &Session, device: Option<&str>) -> Result<ResolvedDevice> {
    use std::str::FromStr;

    let adapter = session.default_adapter().await?;

    if let Some(device) = device {
        let addr = Address::from_str(device)
            .with_context(|| format!("invalid device address: {device}"))?;
        let dev = adapter.device(addr)?;
        let model = identify_device(&dev).await.unwrap_or(Model::Unknown);
        return Ok(ResolvedDevice { addr, model });
    }

    let mut named = None;
    let mut spp_new = None;
    let mut connected = None;

    for addr in adapter.device_addresses().await? {
        let dev = adapter.device(addr)?;
        let Some(model) = identify_device(&dev).await else {
            continue;
        };
        let is_connected = dev.is_connected().await.unwrap_or(false);
        let candidate = ResolvedDevice { addr, model };
        if is_connected {
            connected = Some(candidate);
            break;
        }
        // A colour-id or alias match beats the SPP-new "probably Buds 2" fallback.
        if model == Model::Buds2 {
            if spp_new.is_none() {
                spp_new = Some(candidate);
            }
        } else if named.is_none() {
            named = Some(candidate);
        }
    }

    connected.or(named).or(spp_new).ok_or_else(|| {
        anyhow::anyhow!("no paired Galaxy Buds found; pair them first, or pass --device <MAC>")
    })
}

async fn identify_device(dev: &Device) -> Option<Model> {
    let alias = dev.alias().await.unwrap_or_default();
    let uuid_strings: Vec<String> = match dev.uuids().await {
        Ok(Some(uuids)) => uuids.iter().map(|u| u.to_string()).collect(),
        _ => Vec::new(),
    };
    if uuid_strings.is_empty() {
        return if looks_like_galaxy_buds_name(&alias) {
            identify(std::iter::empty::<String>(), &alias)
        } else {
            None
        };
    }
    identify(&uuid_strings, &alias)
}
