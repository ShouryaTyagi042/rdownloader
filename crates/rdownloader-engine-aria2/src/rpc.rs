//! Async JSON-RPC 2.0 client for aria2 over WebSocket.
//!
//! One socket carries both request/response traffic and aria2's push
//! notifications. Requests are correlated by id; every request carries the
//! `token:<secret>` parameter aria2 requires.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::sync::{mpsc, oneshot};
use tokio_tungstenite::tungstenite::Message;

const CALL_TIMEOUT: Duration = Duration::from_secs(15);

/// A push notification such as `aria2.onDownloadComplete`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notification {
    pub method: String,
    pub gid: String,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RpcError {
    #[error("could not connect to aria2: {0}")]
    Connect(String),
    #[error("connection to aria2 closed")]
    Disconnected,
    #[error("aria2 did not answer within {0:?}")]
    Timeout(Duration),
    #[error("aria2 error {code}: {message}")]
    Remote { code: i64, message: String },
    #[error("unexpected aria2 response: {0}")]
    Protocol(String),
}

type Pending = Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Value, RpcError>>>>>;

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Connected client. Dropping it closes the socket.
#[derive(Debug)]
pub struct RpcClient {
    token: String,
    next_id: AtomicU64,
    outgoing: mpsc::UnboundedSender<Message>,
    pending: Pending,
}

impl RpcClient {
    /// Connects to `ws://127.0.0.1:<port>/jsonrpc`. Notifications are
    /// forwarded to `notifications` until the socket closes.
    pub async fn connect(
        port: u16,
        secret: &str,
        notifications: mpsc::UnboundedSender<Notification>,
    ) -> Result<Self, RpcError> {
        let url = format!("ws://127.0.0.1:{port}/jsonrpc");
        let (socket, _) = tokio_tungstenite::connect_async(url.as_str())
            .await
            .map_err(|e| RpcError::Connect(e.to_string()))?;
        let (mut sink, mut stream) = socket.split();
        let (outgoing, mut outgoing_rx) = mpsc::unbounded_channel::<Message>();
        let pending: Pending = Arc::default();

        tokio::spawn(async move {
            while let Some(message) = outgoing_rx.recv().await {
                if sink.send(message).await.is_err() {
                    break;
                }
            }
            let _ = sink.close().await;
        });

        let reader_pending = pending.clone();
        tokio::spawn(async move {
            while let Some(Ok(message)) = stream.next().await {
                let Message::Text(text) = message else {
                    continue;
                };
                dispatch(text.as_str(), &reader_pending, &notifications);
            }
            for (_, waiter) in lock(&reader_pending).drain() {
                let _ = waiter.send(Err(RpcError::Disconnected));
            }
        });

        Ok(Self {
            token: format!("token:{secret}"),
            next_id: AtomicU64::new(1),
            outgoing,
            pending,
        })
    }

    /// Calls `method` with `params` (the token is prepended automatically).
    pub async fn call(&self, method: &str, params: Vec<Value>) -> Result<Value, RpcError> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let mut all = Vec::with_capacity(params.len() + 1);
        all.push(Value::String(self.token.clone()));
        all.extend(params);
        let request =
            json!({ "jsonrpc": "2.0", "id": id.to_string(), "method": method, "params": all });

        let (tx, rx) = oneshot::channel();
        lock(&self.pending).insert(id, tx);
        if self
            .outgoing
            .send(Message::text(request.to_string()))
            .is_err()
        {
            lock(&self.pending).remove(&id);
            return Err(RpcError::Disconnected);
        }
        match tokio::time::timeout(CALL_TIMEOUT, rx).await {
            Ok(Ok(result)) => result,
            Ok(Err(_)) => Err(RpcError::Disconnected),
            Err(_) => {
                lock(&self.pending).remove(&id);
                Err(RpcError::Timeout(CALL_TIMEOUT))
            }
        }
    }

    /// True once the socket has closed.
    #[must_use]
    pub fn is_closed(&self) -> bool {
        self.outgoing.is_closed()
    }
}

fn dispatch(text: &str, pending: &Pending, notifications: &mpsc::UnboundedSender<Notification>) {
    let Ok(value) = serde_json::from_str::<Value>(text) else {
        tracing::warn!("aria2 sent invalid JSON");
        return;
    };
    if let Some(method) = value.get("method").and_then(Value::as_str) {
        if let Some(gid) = value.pointer("/params/0/gid").and_then(Value::as_str) {
            let _ = notifications.send(Notification {
                method: method.to_owned(),
                gid: gid.to_owned(),
            });
        }
        return;
    }
    let id = value.get("id").and_then(|v| {
        v.as_str()
            .and_then(|s| s.parse().ok())
            .or_else(|| v.as_u64())
    });
    let Some(id) = id else {
        return;
    };
    let Some(waiter) = lock(pending).remove(&id) else {
        return;
    };
    let result = if let Some(error) = value.get("error") {
        Err(RpcError::Remote {
            code: error.get("code").and_then(Value::as_i64).unwrap_or(0),
            message: error
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("unknown error")
                .to_owned(),
        })
    } else if let Some(result) = value.get("result") {
        Ok(result.clone())
    } else {
        Err(RpcError::Protocol(
            "response has neither result nor error".into(),
        ))
    };
    let _ = waiter.send(result);
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::net::TcpListener;

    /// A scripted aria2 stand-in: answers each request with `respond`.
    async fn mock_server<F>(respond: F) -> (u16, mpsc::UnboundedReceiver<Value>)
    where
        F: Fn(&Value) -> Vec<Value> + Send + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let (seen_tx, seen_rx) = mpsc::unbounded_channel();
        tokio::spawn(async move {
            let (tcp, _) = listener.accept().await.unwrap();
            let mut ws = tokio_tungstenite::accept_async(tcp).await.unwrap();
            while let Some(Ok(Message::Text(text))) = ws.next().await {
                let request: Value = serde_json::from_str(text.as_str()).unwrap();
                let _ = seen_tx.send(request.clone());
                for reply in respond(&request) {
                    ws.send(Message::text(reply.to_string())).await.unwrap();
                }
            }
        });
        (port, seen_rx)
    }

    #[tokio::test]
    async fn sends_token_and_correlates_responses() {
        let (port, mut seen) = mock_server(|req| {
            vec![json!({"jsonrpc":"2.0","id":req["id"],"result":{"version":"1.37.0"}})]
        })
        .await;
        let (ntx, _nrx) = mpsc::unbounded_channel();
        let client = RpcClient::connect(port, "abc", ntx).await.unwrap();

        let result = client.call("aria2.getVersion", vec![]).await.unwrap();

        assert_eq!(result["version"], "1.37.0");
        let request = seen.recv().await.unwrap();
        assert_eq!(request["method"], "aria2.getVersion");
        assert_eq!(request["params"][0], "token:abc");
    }

    #[tokio::test]
    async fn forwards_notifications() {
        let (port, _seen) = mock_server(|req| {
            vec![
                json!({"jsonrpc":"2.0","method":"aria2.onDownloadStart","params":[{"gid":"00000000000000aa"}]}),
                json!({"jsonrpc":"2.0","id":req["id"],"result":"OK"}),
            ]
        })
        .await;
        let (ntx, mut nrx) = mpsc::unbounded_channel();
        let client = RpcClient::connect(port, "s", ntx).await.unwrap();
        client.call("aria2.unpause", vec![]).await.unwrap();

        let n = nrx.recv().await.unwrap();
        assert_eq!(n.method, "aria2.onDownloadStart");
        assert_eq!(n.gid, "00000000000000aa");
    }

    #[tokio::test]
    async fn maps_remote_errors() {
        let (port, _seen) = mock_server(|req| {
            vec![
                json!({"jsonrpc":"2.0","id":req["id"],"error":{"code":1,"message":"Unauthorized"}}),
            ]
        })
        .await;
        let (ntx, _nrx) = mpsc::unbounded_channel();
        let client = RpcClient::connect(port, "wrong", ntx).await.unwrap();

        let err = client.call("aria2.getVersion", vec![]).await.unwrap_err();
        assert_eq!(
            err,
            RpcError::Remote {
                code: 1,
                message: "Unauthorized".into()
            }
        );
    }

    #[tokio::test]
    async fn pending_calls_fail_when_the_socket_closes() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            let (tcp, _) = listener.accept().await.unwrap();
            let mut ws = tokio_tungstenite::accept_async(tcp).await.unwrap();
            let _ = ws.next().await; // read the request, then hang up
            let _ = ws.close(None).await;
        });
        let (ntx, _nrx) = mpsc::unbounded_channel();
        let client = RpcClient::connect(port, "s", ntx).await.unwrap();

        let err = client.call("aria2.getVersion", vec![]).await.unwrap_err();
        assert_eq!(err, RpcError::Disconnected);
    }

    #[tokio::test]
    async fn connect_fails_cleanly_when_nothing_listens() {
        let port = {
            let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            l.local_addr().unwrap().port()
        };
        let (ntx, _nrx) = mpsc::unbounded_channel();
        assert!(matches!(
            RpcClient::connect(port, "s", ntx).await,
            Err(RpcError::Connect(_))
        ));
    }
}
