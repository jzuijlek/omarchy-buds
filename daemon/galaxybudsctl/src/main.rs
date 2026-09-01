//! Small control client for `galaxybudsd`, in the same spirit as
//! `librepods-ctl`: send one verb over the daemon's Unix socket, print
//! whatever it says back, and exit non-zero if it refused.

use std::process::ExitCode;
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    let Some(verb) = std::env::args().nth(1) else {
        eprintln!("usage: galaxybudsctl <verb>");
        eprintln!("  e.g.: galaxybudsctl anc:ambient");
        eprintln!("       galaxybudsctl spatial:on");
        eprintln!("       galaxybudsctl seamless:off");
        eprintln!("       galaxybudsctl codec:a2dp-sink");
        return ExitCode::from(2);
    };

    if let Err(msg) = galaxybuds_common::parse_verb(&verb) {
        eprintln!("{msg}");
        return ExitCode::from(2);
    }

    match send(&verb).await {
        Ok(response) if response == "ok" => ExitCode::SUCCESS,
        Ok(response) => {
            eprintln!("{response}");
            ExitCode::FAILURE
        }
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::FAILURE
        }
    }
}

async fn send(verb: &str) -> anyhow::Result<String> {
    let Some(path) = galaxybuds_common::socket_path() else {
        anyhow::bail!("XDG_RUNTIME_DIR is not set; galaxybudsd cannot be reached");
    };

    let stream = tokio::time::timeout(Duration::from_secs(3), UnixStream::connect(&path))
        .await
        .map_err(|_| anyhow::anyhow!("timed out connecting to galaxybudsd"))?
        .map_err(|err| {
            anyhow::anyhow!("could not reach galaxybudsd at {}: {err}", path.display())
        })?;

    let (read_half, mut write_half) = stream.into_split();
    write_half.write_all(verb.as_bytes()).await?;
    write_half.write_all(b"\n").await?;

    let mut line = String::new();
    BufReader::new(read_half).read_line(&mut line).await?;
    Ok(line.trim_end().to_string())
}
