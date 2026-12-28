//! On Linux the desktop takes the picture, through the portal that all of them have. Its own tool lets the user choose.
//! On Wayland nothing else is allowed to look at the screen.

pub use crate::unix::{cancel, copy, is_special_screen, panel, paste, preview, refresh_panel};
use crate::{
    unix::{no_video, outcome, read},
    Look, Mode, Outcome, Shot, Snip,
};
use std::{
    collections::HashMap,
    io,
    path::PathBuf,
    sync::atomic::{AtomicU32, Ordering::Relaxed},
    time::Duration,
};
use zbus::{
    blocking::{Connection, Proxy},
    zvariant::{OwnedObjectPath, OwnedValue, Value},
};

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const PLACE: &str = "/org/freedesktop/portal/desktop";

fn failed(error: impl std::fmt::Display) -> io::Error {
    io::Error::other(error.to_string())
}

/// `file:///home/me/a%20b.png` as a path.
fn path_of(uri: &str) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStringExt;
    let mut rest = uri.strip_prefix("file://")?.bytes();
    let mut path = Vec::new();
    while let Some(byte) = rest.next() {
        path.push(match byte {
            b'%' => {
                let digits = [rest.next()?, rest.next()?];
                u8::from_str_radix(std::str::from_utf8(&digits).ok()?, 16).ok()?
            }
            byte => byte,
        });
    }
    Some(std::ffi::OsString::from_vec(path).into())
}

/// `None` if the user did not want to after all.
fn ask(interactive: bool) -> zbus::Result<Option<PathBuf>> {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let connection = Connection::session()?;
    let token = format!("snapclutch{}", COUNT.fetch_add(1, Relaxed));
    let name = connection
        .unique_name()
        .map(|name| name.as_str().to_owned())
        .unwrap_or_default();
    let sender = name.trim_start_matches(':').replace('.', "_");
    // The answer can come before the call returns, so its place is listened to before.
    let request = format!("{PLACE}/request/{sender}/{token}");
    let request = Proxy::new(
        &connection,
        PORTAL,
        request,
        "org.freedesktop.portal.Request",
    )?;
    let mut answers = request.receive_signal("Response")?;
    let portal = Proxy::new(
        &connection,
        PORTAL,
        PLACE,
        "org.freedesktop.portal.Screenshot",
    )?;
    let options = HashMap::from([
        ("handle_token", Value::from(token)),
        ("interactive", Value::from(interactive)),
    ]);
    let _: OwnedObjectPath = portal.call("Screenshot", &("", options))?;
    let Some(answer) = answers.next() else {
        return Ok(None);
    };
    let (code, found): (u32, HashMap<String, OwnedValue>) = answer.body().deserialize()?;
    let uri = found
        .get("uri")
        .and_then(|uri| uri.downcast_ref::<String>().ok());
    Ok(uri.filter(|_| code == 0).and_then(|uri| path_of(&uri)))
}

pub fn snip(_: &Look, mode: Mode, _: &dyn Fn(Duration)) -> io::Result<Outcome> {
    if mode == Mode::Video {
        return no_video();
    }
    outcome(ask(true).map_err(failed)?.as_deref())
}

pub fn shoot(_: Shot) -> io::Result<Snip> {
    let file = ask(false).map_err(failed)?;
    read(&file.ok_or_else(|| failed("the desktop did not allow a picture of the screen"))?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_of_files_become_paths() {
        assert_eq!(
            path_of("file:///tmp/a%20b%C3%A9.png"),
            Some("/tmp/a bé.png".into())
        );
        assert_eq!(path_of("https://a.b/c.png"), None);
        assert_eq!(path_of("file:///a%2"), None);
    }
}
