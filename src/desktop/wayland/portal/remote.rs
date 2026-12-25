use super::*;

const REMOTE: &str = "org.freedesktop.portal.RemoteDesktop";

#[derive(Clone, Copy)]
struct Geometry {
    bounds: Rect,
    scale: f64,
}

enum Command {
    PointerMotionAbsolute { stream: u32, x: f64, y: f64 },
    PointerButton { button: i32, state: u32 },
    PointerAxis { dx: f64, dy: f64 },
    KeyboardKeysym { keysym: i32, state: u32 },
}

type Reply = std::sync::mpsc::SyncSender<Result<(), String>>;

/// Pointer and keyboard injection through a combined RemoteDesktop session.
/// Clones share the call queue and the geometry of the granted monitor.
#[derive(Clone)]
pub(in crate::desktop::wayland) struct Remote {
    tx: tokio::sync::mpsc::UnboundedSender<(Command, Reply)>,
    node: u32,
    geometry: Arc<Mutex<Geometry>>,
}

/// Input calls must run on the connection that created the portal session; the
/// portal rejects input from any other D-Bus peer with "Invalid session".
pub(super) fn spawn(bus: Connection, path: OwnedObjectPath, node: u32) -> Remote {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<(Command, Reply)>();
    tokio::spawn(async move {
        while let Some((command, reply)) = rx.recv().await {
            let _ = reply.send(dispatch(&bus, &path, command).await);
        }
    });
    Remote {
        tx,
        node,
        geometry: Arc::new(Mutex::new(Geometry {
            bounds: Rect {
                x: 0,
                y: 0,
                width: 1,
                height: 1,
            },
            scale: 1.0,
        })),
    }
}

async fn dispatch(
    bus: &Connection,
    path: &OwnedObjectPath,
    command: Command,
) -> Result<(), String> {
    let options = Properties::new();
    tokio::time::timeout(Duration::from_secs(5), async {
        match command {
            Command::PointerMotionAbsolute { stream, x, y } => {
                bus.call_method(
                    Some(SERVICE),
                    ROOT,
                    Some(REMOTE),
                    "NotifyPointerMotionAbsolute",
                    &(path, options, stream, x, y),
                )
                .await
            }
            Command::PointerButton { button, state } => {
                bus.call_method(
                    Some(SERVICE),
                    ROOT,
                    Some(REMOTE),
                    "NotifyPointerButton",
                    &(path, options, button, state),
                )
                .await
            }
            Command::PointerAxis { dx, dy } => {
                bus.call_method(
                    Some(SERVICE),
                    ROOT,
                    Some(REMOTE),
                    "NotifyPointerAxis",
                    &(path, options, dx, dy),
                )
                .await
            }
            Command::KeyboardKeysym { keysym, state } => {
                bus.call_method(
                    Some(SERVICE),
                    ROOT,
                    Some(REMOTE),
                    "NotifyKeyboardKeysym",
                    &(path, options, keysym, state),
                )
                .await
            }
        }
    })
    .await
    .map_err(|_| "portal input call timed out".to_string())?
    .map_err(|e| e.to_string())?;
    Ok(())
}

impl Remote {
    /// The portal reports stream coordinates in the monitor's logical space.
    pub(in crate::desktop::wayland) fn set_geometry(&self, bounds: Rect, scale: f64) {
        *self.geometry.lock().unwrap() = Geometry {
            bounds,
            scale: if scale.is_finite() && scale > 0.0 {
                scale
            } else {
                1.0
            },
        };
    }

    fn send(&self, command: Command) -> Result<(), DesktopError> {
        let (reply, response) = std::sync::mpsc::sync_channel(1);
        self.tx
            .send((command, reply))
            .map_err(|_| unavailable("input session ended"))?;
        response
            .recv()
            .map_err(|_| unavailable("input session ended"))?
            .map_err(|e| DesktopError::Backend(format!("Wayland RemoteDesktop: {e}")))
    }

    pub(in crate::desktop::wayland) fn move_to(&self, x: i32, y: i32) -> Result<(), DesktopError> {
        let geometry = *self.geometry.lock().unwrap();
        let sx = f64::from(x - geometry.bounds.x) / geometry.scale;
        let sy = f64::from(y - geometry.bounds.y) / geometry.scale;
        self.send(Command::PointerMotionAbsolute {
            stream: self.node,
            x: sx,
            y: sy,
        })
    }

    pub(in crate::desktop::wayland) fn button(
        &self,
        button: MouseButton,
        pressed: bool,
    ) -> Result<(), DesktopError> {
        let code = match button {
            MouseButton::Left => 272,
            MouseButton::Right => 273,
            MouseButton::Middle => 274,
        };
        self.send(Command::PointerButton {
            button: code,
            state: u32::from(pressed),
        })
    }

    pub(in crate::desktop::wayland) fn wheel(&self, delta: i32) -> Result<(), DesktopError> {
        // Wayland's vertical axis is positive downwards; DeskDive's delta is
        // positive for scrolling up.
        self.send(Command::PointerAxis {
            dx: 0.0,
            dy: f64::from(-delta) * 10.0,
        })
    }

    pub(in crate::desktop::wayland) fn key(
        &self,
        key: &str,
        pressed: bool,
    ) -> Result<(), DesktopError> {
        let keysym = symbol(key).ok_or_else(|| DesktopError::InvalidInput(format!("key {key}")))?;
        self.send(Command::KeyboardKeysym {
            keysym: keysym as i32,
            state: u32::from(pressed),
        })
    }

    pub(in crate::desktop::wayland) fn type_text(&self, text: &str) -> Result<(), DesktopError> {
        for ch in text.chars() {
            let keysym = char_symbol(ch) as i32;
            self.send(Command::KeyboardKeysym { keysym, state: 1 })?;
            self.send(Command::KeyboardKeysym { keysym, state: 0 })?;
        }
        Ok(())
    }
}

// The portal delivers X keysyms, so these names must match the X11 driver. That
// table is private to the X11 backend, so keep an identical local copy.
const SHIFT: u32 = 0xffe1;

fn symbol(key: &str) -> Option<u32> {
    let lower = key.to_ascii_lowercase();
    Some(match lower.as_str() {
        "ctrl" | "control" => 0xffe3,
        "shift" => SHIFT,
        "alt" => 0xffe9,
        "super" | "win" | "meta" | "cmd" => 0xffeb,
        "esc" | "escape" => 0xff1b,
        "enter" | "return" => 0xff0d,
        "backspace" => 0xff08,
        "delete" | "del" => 0xffff,
        "tab" => 0xff09,
        "space" => 0x20,
        "home" => 0xff50,
        "left" | "arrowleft" => 0xff51,
        "up" | "arrowup" => 0xff52,
        "right" | "arrowright" => 0xff53,
        "down" | "arrowdown" => 0xff54,
        "pageup" => 0xff55,
        "pagedown" => 0xff56,
        "end" => 0xff57,
        "insert" => 0xff63,
        s if s.chars().count() == 1 => char_symbol(s.chars().next()?),
        s if s.starts_with('f') => {
            0xffbd
                + s[1..]
                    .parse::<u32>()
                    .ok()
                    .filter(|n| (1..=24).contains(n))?
        }
        _ => return None,
    })
}

fn char_symbol(ch: char) -> u32 {
    match ch {
        '\r' | '\n' => 0xff0d,
        '\t' => 0xff09,
        '\u{8}' => 0xff08,
        '\u{20}'..='\u{7e}' | '\u{a0}'..='\u{ff}' => ch as u32,
        _ => 0x01000000 | ch as u32,
    }
}

/// Open a combined RemoteDesktop + ScreenCast session and grant both devices.
/// `Ok(None)` means the portal cannot inject input, so the caller keeps a
/// capture-only session instead.
pub(super) async fn combined(
    bus: &Connection,
    responses: &mut MessageStream,
    store: &token::TokenStore<'_>,
) -> Result<Option<(OwnedObjectPath, Properties, u32)>, DesktopError> {
    match establish(bus, responses, store).await {
        Ok(session) => Ok(Some(session)),
        Err(DesktopError::Cancelled) => Err(DesktopError::Cancelled),
        Err(error) => {
            tracing::warn!(
                "Wayland RemoteDesktop input unavailable ({error}); continuing capture-only"
            );
            Ok(None)
        }
    }
}

async fn establish(
    bus: &Connection,
    responses: &mut MessageStream,
    store: &token::TokenStore<'_>,
) -> Result<(OwnedObjectPath, Properties, u32), DesktopError> {
    let token = || Variant::from(format!("deskdive_{}", uuid::Uuid::new_v4().simple()));
    let options = HashMap::from([("handle_token", token()), ("session_handle_token", token())]);
    let mut created = request(bus, responses, REMOTE, "CreateSession", &options).await?;
    // The portal returns a string here, but subsequent calls require 'o'.
    let value = created
        .remove("session_handle")
        .ok_or_else(|| failed("missing session handle"))?;
    let path =
        OwnedObjectPath::try_from(String::try_from(value).map_err(failed)?).map_err(failed)?;
    let options = HashMap::from([
        ("handle_token", token()),
        ("types", Variant::from(3u32)), // Keyboard and pointer.
    ]);
    request(bus, responses, REMOTE, "SelectDevices", &(&path, options)).await?;
    let mut options = HashMap::from([
        ("handle_token", token()),
        ("types", Variant::from(1u32)),
        ("multiple", Variant::from(false)),
        ("cursor_mode", Variant::from(2u32)),
    ]);
    // Selection tokens are single-use. Consume before sending, including
    // timeout/cancellation, then install only a validated Start replacement.
    if store.select_sources(&mut options).unwrap_or(false) {
        store
            .replace(None)
            .map_err(|_| failed("cannot retire ScreenCast selection"))?;
    }
    request(bus, responses, CAST, "SelectSources", &(&path, options)).await?;
    let options = HashMap::from([("handle_token", token())]);
    let mut result = request(bus, responses, REMOTE, "Start", &(&path, "", options)).await?;
    let devices = result
        .remove("devices")
        .and_then(|value| u32::try_from(value).ok())
        .unwrap_or(0);
    if devices & 3 != 3 {
        return Err(failed(format!(
            "portal granted devices {devices:#x}, expected keyboard and pointer"
        )));
    }
    let node = match result.get("streams") {
        Some(streams) => {
            let streams: Vec<(u32, Properties)> = streams.clone().try_into().map_err(failed)?;
            streams
                .first()
                .map(|(node, _)| *node)
                .ok_or_else(|| failed("expected one shared monitor"))?
        }
        None => return Err(failed("missing streams")),
    };
    Ok((path, result, node))
}

#[cfg(test)]
mod tests {
    use super::*;

    // The portal speaks evdev codes, X keysyms and logical stream coordinates.
    #[test]
    fn commands_follow_the_granted_monitor() {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<(Command, Reply)>();
        let remote = Remote {
            tx,
            node: 9,
            geometry: Arc::new(Mutex::new(Geometry {
                bounds: Rect {
                    x: 100,
                    y: 40,
                    width: 1280,
                    height: 720,
                },
                scale: 2.0,
            })),
        };
        let collector = std::thread::spawn(move || {
            let mut seen = Vec::new();
            while let Some((command, reply)) = rx.blocking_recv() {
                seen.push(match command {
                    Command::PointerMotionAbsolute { stream, x, y } => {
                        format!("motion {stream} {x} {y}")
                    }
                    Command::PointerButton { button, state } => format!("button {button} {state}"),
                    Command::PointerAxis { dx, dy } => format!("axis {dx} {dy}"),
                    Command::KeyboardKeysym { keysym, state } => format!("keysym {keysym} {state}"),
                });
                let _ = reply.send(Ok(()));
            }
            seen
        });
        remote.move_to(300, 140).unwrap();
        remote.button(MouseButton::Left, true).unwrap();
        remote.wheel(3).unwrap();
        remote.key("ctrl", true).unwrap();
        remote.type_text("A").unwrap();
        drop(remote);
        assert_eq!(
            collector.join().unwrap(),
            [
                "motion 9 100 50",
                "button 272 1",
                "axis 0 -30",
                "keysym 65507 1",
                "keysym 65 1",
                "keysym 65 0",
            ]
        );
    }
}
