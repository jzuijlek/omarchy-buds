//! Background daemon for the Galaxy Buds Omarchy panel.
//!
//! Connects to the Samsung SPP RFCOMM channel, reads battery, wear and ANC
//! updates, and publishes them to `$XDG_STATE_HOME/galaxybuds/status.json`
//! on change. A Unix socket at `$XDG_RUNTIME_DIR/galaxybuds.sock` accepts
//! control verbs from `galaxybudsctl`.

mod codec;
mod spp_link;
mod status_writer;

use std::sync::Arc;

use anyhow::{Context, Result};
use clap::Parser;
use tokio::sync::{mpsc, Mutex};

use galaxybuds_common::Status;

#[derive(Debug, Parser)]
#[command(
    author,
    version,
    about = "Daemon that publishes Galaxy Buds status for the Omarchy panel"
)]
struct Args {
    /// Bluetooth address of the Galaxy Buds (searches paired devices
    /// if unspecified).
    #[arg(short, long)]
    device: Option<String>,
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();

    let args = Args::parse();

    let state_path = galaxybuds_common::state_path();
    let socket_path = galaxybuds_common::socket_path().context(
        "XDG_RUNTIME_DIR is not set; refusing to fall back to a world-visible socket location",
    )?;

    let status = Arc::new(Mutex::new(Status::default()));
    let (cmd_tx, cmd_rx) = mpsc::channel(8);

    let writer = status_writer::StatusWriter::new(state_path.clone());

    let session = bluer::Session::new()
        .await
        .context("failed to open a BlueZ session")?;
    let resolved = spp_link::resolve_device(&session, args.device.as_deref()).await?;

    tracing::info!(%resolved.addr, model = resolved.model.slug(), "targeting device");
    {
        let mut st = status.lock().await;
        st.apply_model(resolved.model);
        writer.publish(&st).await;
    }

    let link_task = spp_link::run(
        session,
        resolved.addr,
        resolved.model,
        status.clone(),
        cmd_rx,
        writer.clone(),
    );
    let control_task = control_socket::serve(
        socket_path.clone(),
        resolved.addr,
        status.clone(),
        cmd_tx,
        writer.clone(),
    );
    let codec_task = codec::run(resolved.addr, status.clone(), writer.clone());

    tokio::select! {
        res = link_task => {
            if let Err(err) = res {
                tracing::error!(error = ?err, "spp link task ended");
            }
        }
        res = control_task => {
            if let Err(err) = res {
                tracing::error!(error = ?err, "control socket task ended");
            }
        }
        res = codec_task => {
            if let Err(err) = res {
                tracing::error!(error = ?err, "codec watch ended");
            }
        }
        _ = shutdown_signal() => {
            tracing::info!("shutting down");
        }
    }

    // An absent state file is how a watcher (the Omarchy panel's FileView)
    // learns the daemon stopped, so this is not an optional cleanup step.
    let _ = tokio::fs::remove_file(&state_path).await;
    let _ = tokio::fs::remove_file(&socket_path).await;

    Ok(())
}

async fn shutdown_signal() -> Result<()> {
    use tokio::signal::unix::{signal, SignalKind};

    let mut sigterm = signal(SignalKind::terminate())?;
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {}
        _ = sigterm.recv() => {}
    }
    Ok(())
}

mod control_socket {
    use std::os::unix::fs::PermissionsExt;
    use std::sync::Arc;

    use anyhow::{Context, Result};
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    use tokio::net::UnixListener;
    use tokio::sync::Mutex;

    use galaxybuds_common::{parse_verb, Status, Verb};

    use crate::spp_link::Command;
    use crate::status_writer::StatusWriter;

    pub async fn serve(
        path: std::path::PathBuf,
        addr: bluer::Address,
        status: Arc<Mutex<Status>>,
        commands: crate::spp_link::CommandTx,
        writer: StatusWriter,
    ) -> Result<()> {
        let _ = std::fs::remove_file(&path);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).ok();
        }

        let listener = UnixListener::bind(&path)
            .with_context(|| format!("failed to bind control socket at {}", path.display()))?;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700))
            .context("failed to restrict control socket permissions")?;

        tracing::info!(path = %path.display(), "control socket listening");

        loop {
            let (stream, _) = listener.accept().await?;
            if let Err(err) = handle_connection(
                stream,
                addr,
                status.clone(),
                commands.clone(),
                writer.clone(),
            )
            .await
            {
                tracing::debug!(error = ?err, "control connection ended with an error");
            }
        }
    }

    async fn handle_connection(
        stream: tokio::net::UnixStream,
        addr: bluer::Address,
        status: Arc<Mutex<Status>>,
        commands: crate::spp_link::CommandTx,
        writer: StatusWriter,
    ) -> Result<()> {
        let (read_half, mut write_half) = stream.into_split();
        let mut lines = BufReader::new(read_half).lines();

        let Some(line) = lines.next_line().await? else {
            return Ok(());
        };

        let response = match parse_verb(&line) {
            Ok(verb) => apply_verb(verb, addr, &status, &commands, &writer).await,
            Err(msg) => format!("error: {msg}"),
        };

        write_half.write_all(response.as_bytes()).await?;
        write_half.write_all(b"\n").await?;
        Ok(())
    }

    async fn apply_verb(
        verb: Verb,
        addr: bluer::Address,
        status: &Arc<Mutex<Status>>,
        commands: &crate::spp_link::CommandTx,
        writer: &StatusWriter,
    ) -> String {
        match verb {
            Verb::Refresh => {
                let snapshot = status.lock().await.clone();
                writer.publish(&snapshot).await;
                "ok".to_string()
            }
            Verb::Codec(profile) => crate::codec::set_profile(addr, &profile, status, writer).await,
            Verb::Anc(mode) => {
                if !status.lock().await.connected {
                    return "error: not connected to Galaxy Buds".to_string();
                }
                if !status.lock().await.supports_anc(mode) {
                    return "error: this pair does not support that listening mode".to_string();
                }
                if commands.send(Command::SetAnc(mode)).await.is_err() {
                    return "error: spp link is gone".to_string();
                }
                "ok".to_string()
            }
            Verb::Spatial(on) => {
                if !status.lock().await.connected {
                    return "error: not connected to Galaxy Buds".to_string();
                }
                if !status.lock().await.model.has_spatial() {
                    return "error: this pair does not support 360 Audio".to_string();
                }
                if commands.send(Command::SetSpatial(on)).await.is_err() {
                    return "error: spp link is gone".to_string();
                }
                "ok".to_string()
            }
            Verb::Seamless(on) => {
                if !status.lock().await.connected {
                    return "error: not connected to Galaxy Buds".to_string();
                }
                if !status.lock().await.model.has_seamless() {
                    return "error: this pair does not support Quick connect".to_string();
                }
                if commands.send(Command::SetSeamless(on)).await.is_err() {
                    return "error: spp link is gone".to_string();
                }
                "ok".to_string()
            }
        }
    }
}
