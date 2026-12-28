//! Native messaging host. Chrome starts one per `connectNative` call and
//! talks to it over stdin/stdout. The host validates every request, then
//! relays it to the running app over the bridge socket.
//!
//! Logs go to stderr, which Chrome records in its own log; stdout carries
//! only protocol frames.

mod link;
mod origin;

use std::collections::HashSet;
use std::io::{self, Write};
use std::process::ExitCode;
use std::time::Duration;

use rdownloader_protocol::framing::{FrameError, read_frame, write_frame};
use rdownloader_protocol::{
    Command, MAX_REQUEST_BYTES, MAX_TO_EXTENSION_BYTES, Reply, error_codes, parse_request,
};
use serde_json::{Value, json};
use tokio::sync::mpsc;

use crate::link::{AppEvent, AppLink};

const RECONNECT_EVERY: Duration = Duration::from_secs(2);
/// Requests the host makes on its own behalf; their replies aren't forwarded.
const INTERNAL_PREFIX: &str = "host-";

fn main() -> ExitCode {
    let origin = std::env::args().nth(1);
    if !origin::is_allowed(origin.as_deref()) {
        eprintln!("rdownloader-host: refusing caller {origin:?}");
        return ExitCode::from(2);
    }
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("rdownloader-host: no runtime: {e}");
            return ExitCode::FAILURE;
        }
    };
    runtime.block_on(run())
}

enum FromChrome {
    Message(Vec<u8>),
    Closed,
    Broken(String),
}

async fn run() -> ExitCode {
    // Chrome → host: a blocking thread reads frames from stdin.
    let (chrome_tx, mut chrome_rx) = mpsc::unbounded_channel();
    std::thread::spawn(move || {
        let mut stdin = io::stdin().lock();
        loop {
            let msg = match read_frame(&mut stdin, MAX_REQUEST_BYTES) {
                Ok(Some(bytes)) => FromChrome::Message(bytes),
                Ok(None) => FromChrome::Closed,
                Err(e) => FromChrome::Broken(e.to_string()),
            };
            let stop = !matches!(msg, FromChrome::Message(_));
            if chrome_tx.send(msg).is_err() || stop {
                break;
            }
        }
    });
    // Host → Chrome: a blocking thread writes frames to stdout.
    let (out_tx, mut out_rx) = mpsc::unbounded_channel::<Vec<u8>>();
    let writer = std::thread::spawn(move || {
        let mut stdout = io::stdout().lock();
        while let Some(bytes) = out_rx.blocking_recv() {
            match write_frame(&mut stdout, &bytes, MAX_TO_EXTENSION_BYTES) {
                Ok(()) => {}
                Err(FrameError::TooLarge { size, .. }) => {
                    eprintln!("rdownloader-host: dropped a {size}-byte reply");
                }
                Err(_) => break,
            }
        }
        let _ = stdout.flush();
    });

    let (app_tx, mut app_rx) = mpsc::unbounded_channel::<AppEvent>();
    let mut session = Session {
        out: out_tx,
        app_tx,
        link: None,
        pending: HashSet::new(),
        subscribed: false,
    };
    let mut reconnect = tokio::time::interval(RECONNECT_EVERY);
    reconnect.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

    let code = loop {
        tokio::select! {
            msg = chrome_rx.recv() => match msg {
                Some(FromChrome::Message(bytes)) => session.on_request(&bytes).await,
                Some(FromChrome::Closed) | None => break ExitCode::SUCCESS,
                Some(FromChrome::Broken(reason)) => {
                    eprintln!("rdownloader-host: unreadable message from Chrome: {reason}");
                    session.send(&Reply::error(None, error_codes::TOO_LARGE, reason));
                    break ExitCode::FAILURE;
                }
            },
            Some(event) = app_rx.recv() => session.on_app(event),
            _ = reconnect.tick(), if session.subscribed && session.link.is_none() => {
                session.try_reconnect().await;
            }
        }
    };
    drop(session);
    let _ = writer.join();
    code
}

/// State of one Chrome connection.
struct Session {
    out: mpsc::UnboundedSender<Vec<u8>>,
    app_tx: mpsc::UnboundedSender<AppEvent>,
    link: Option<AppLink>,
    /// Requests forwarded to the app and not yet answered.
    pending: HashSet<String>,
    /// The extension asked for events; keep reconnecting while it's true.
    subscribed: bool,
}

impl Session {
    fn send(&self, reply: &Reply) {
        if let Ok(bytes) = serde_json::to_vec(reply) {
            let _ = self.out.send(bytes);
        }
    }

    /// Validates a request from Chrome and forwards it to the app.
    async fn on_request(&mut self, bytes: &[u8]) {
        let request = match parse_request(bytes) {
            Ok(r) => r,
            Err(e) => {
                self.send(&Reply::error(
                    request_id(bytes),
                    error_codes::INVALID_REQUEST,
                    e.to_string(),
                ));
                return;
            }
        };
        if request.command == Command::Subscribe {
            self.subscribed = true;
        }
        if self.link.is_none() {
            self.link = AppLink::connect(self.app_tx.clone()).await.ok();
            if self.link.is_some() {
                self.send(&connection_event(true));
            }
        }
        let id = request.id.clone();
        let sent = match &self.link {
            Some(link) => link.send(&request).await.is_ok(),
            None => false,
        };
        if sent {
            self.pending.insert(id);
        } else {
            self.link = None;
            self.send(&Reply::error(
                Some(id),
                error_codes::APP_NOT_RUNNING,
                "RDownloader isn't running. Open the app and try again.",
            ));
        }
    }

    /// Relays a line from the app, or reacts to the app going away.
    fn on_app(&mut self, event: AppEvent) {
        match event {
            AppEvent::Line(bytes) => {
                if let Some(id) = reply_id(&bytes) {
                    self.pending.remove(&id);
                    if id.starts_with(INTERNAL_PREFIX) {
                        return;
                    }
                }
                let _ = self.out.send(bytes);
            }
            AppEvent::Closed => {
                self.link = None;
                for id in std::mem::take(&mut self.pending) {
                    if !id.starts_with(INTERNAL_PREFIX) {
                        self.send(&Reply::error(
                            Some(id),
                            error_codes::APP_NOT_RUNNING,
                            "RDownloader closed before answering.",
                        ));
                    }
                }
                self.send(&connection_event(false));
            }
        }
    }

    /// Reconnects to the app and restores the event subscription.
    async fn try_reconnect(&mut self) {
        let Ok(link) = AppLink::connect(self.app_tx.clone()).await else {
            return;
        };
        let resubscribe = rdownloader_protocol::Request {
            id: format!("{INTERNAL_PREFIX}resubscribe"),
            command: Command::Subscribe,
        };
        if link.send(&resubscribe).await.is_ok() {
            self.link = Some(link);
            self.send(&connection_event(true));
        }
    }
}

fn connection_event(connected: bool) -> Reply {
    Reply::Event {
        event: "connection".into(),
        payload: json!({ "connected": connected }),
    }
}

/// Best-effort id of an invalid request, so the extension can match the error.
fn request_id(bytes: &[u8]) -> Option<String> {
    let value: Value = serde_json::from_slice(bytes).ok()?;
    let id = value.get("id")?.as_str()?;
    (id.len() <= 64).then(|| id.to_owned())
}

fn reply_id(bytes: &[u8]) -> Option<String> {
    let value: Value = serde_json::from_slice(bytes).ok()?;
    value.get("id")?.as_str().map(str::to_owned)
}
