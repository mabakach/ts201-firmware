//! `ts201-web serve`: answers lighttpd on a Unix socket.

use std::io::BufReader;
use std::os::unix::fs::{chown, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::http::{self, Response};
use crate::ui::{self, State};

/// The group of lighttpd, the only one that may connect.
const WWW_DATA: u32 = 33;

fn connection(stream: UnixStream, state: &Mutex<State>) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(30)));
    // Read before taking the lock: a slow sender must not stop the others.
    let lock = || state.lock().unwrap_or_else(PoisonError::into_inner);
    let mut upload = false;
    let request = http::read_with(&mut BufReader::new(&stream), |request| {
        upload = true;
        ui::accept_upload(&mut lock(), request)
    });
    let response = match request {
        Ok(request) => ui::handle(&mut lock(), &request),
        Err(status) if upload => ui::upload_refused(&lock(), status),
        Err(status) => Response { status, headers: Vec::new(), body: String::new() },
    };
    let _ = http::write(&mut &stream, &response);
}

pub fn serve(socket: &Path, state: State) -> Result<(), String> {
    let text = |e: std::io::Error| format!("{}: {e}", socket.display());
    let _ = std::fs::remove_file(socket);
    let listener = UnixListener::bind(socket).map_err(text)?;
    std::fs::set_permissions(socket, std::fs::Permissions::from_mode(0o660)).map_err(text)?;
    chown(socket, None, Some(WWW_DATA)).map_err(text)?;
    let state = Arc::new(Mutex::new(state));
    let ticking = Arc::clone(&state);
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(1));
        ticking.lock().unwrap_or_else(PoisonError::into_inner).tick(Instant::now());
    });
    for stream in listener.incoming() {
        let Ok(stream) = stream else { continue };
        let state = Arc::clone(&state);
        std::thread::spawn(move || connection(stream, &state));
    }
    Ok(())
}
