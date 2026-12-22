//! Logs to the terminal and to `~/.local/state/control-center/control-center.log`,
//! so there is something to read after the terminal is gone.

use std::fs::{File, OpenOptions, create_dir_all};
use std::io::{self, Write};
use std::path::PathBuf;

/// Quiets libraries that log a great deal at "info". `RUST_LOG` overrides it.
const DEFAULT_FILTER: &str = "info,zbus=warn,tracing=warn,egui_wgpu=warn,wgpu=warn,wgpu_core=warn,\
                              wgpu_hal=warn,naga=warn,eframe=warn,egui=warn,arboard=warn,calloop=warn";

struct TwoPlaces {
    file: Option<File>,
}

impl Write for TwoPlaces {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        // Neither target may stop the other: the terminal can be gone, and a
        // full disk must not stop the app.
        if let Some(file) = self.file.as_mut() {
            let _ = file.write_all(buffer);
        }
        let _ = io::stderr().write_all(buffer);
        Ok(buffer.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        io::stderr().flush()
    }
}

fn log_file_path() -> Option<PathBuf> {
    let state = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/state")))?;
    let folder = state.join("control-center");
    create_dir_all(&folder).ok()?;
    Some(folder.join("control-center.log"))
}

pub fn start() {
    let file = log_file_path().and_then(|path| match OpenOptions::new().create(true).append(true).open(&path) {
        Ok(file) => Some(file),
        Err(error) => {
            eprintln!("cannot open the log file {}: {error}", path.display());
            None
        }
    });
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or(DEFAULT_FILTER))
        .target(env_logger::Target::Pipe(Box::new(TwoPlaces { file })))
        .init();
}
