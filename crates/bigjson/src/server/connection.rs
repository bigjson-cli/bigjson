//! Connections that the server can close while an answer is on its way.
//!
//! As long as a client reads nothing, the library that writes the answer waits,
//! and asks nobody whether it should go on. So the way out is below it: the
//! connection itself fails.

use std::io;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::task::{Context, Poll};

use axum::extract::connect_info::Connected;
use axum::serve::{IncomingStream, Listener};
use futures_util::task::AtomicWaker;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::{TcpListener, TcpStream};

/// Closes one connection. Every request of the connection has a clone.
#[derive(Clone, Debug, Default)]
pub(super) struct Closer(Arc<Signal>);

#[derive(Debug, Default)]
struct Signal {
    is_closed: AtomicBool,
    /// The task that reads and writes.
    waiting: AtomicWaker,
}

impl Closer {
    /// What is written already may still arrive. Nothing more follows.
    pub fn close(&self) {
        self.0.is_closed.store(true, Ordering::Release);
        self.0.waiting.wake();
    }

    fn check(&self, context: &Context<'_>) -> io::Result<()> {
        // In this order, so that a `close` in between is not missed.
        self.0.waiting.register(context.waker());
        if self.0.is_closed.load(Ordering::Acquire) {
            return Err(io::ErrorKind::ConnectionAborted.into());
        }
        Ok(())
    }
}

/// Listens as the [`TcpListener`] in it does.
pub(super) struct Connections(pub TcpListener);

impl Listener for Connections {
    type Io = Connection;
    type Addr = SocketAddr;

    async fn accept(&mut self) -> (Connection, SocketAddr) {
        // The one of the trait: it waits when the system has no more room.
        let (stream, address) = Listener::accept(&mut self.0).await;
        // Answers are small and many: none may wait for the next one.
        let _ = stream.set_nodelay(true);
        let closer = Closer::default();
        (Connection { stream, closer }, address)
    }

    fn local_addr(&self) -> io::Result<SocketAddr> {
        self.0.local_addr()
    }
}

pub(super) struct Connection {
    stream: TcpStream,
    closer: Closer,
}

impl Connected<IncomingStream<'_, Connections>> for Closer {
    fn connect_info(stream: IncomingStream<'_, Connections>) -> Self {
        stream.io().closer.clone()
    }
}

impl AsyncRead for Connection {
    fn poll_read(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        self.closer.check(context)?;
        Pin::new(&mut self.stream).poll_read(context, buffer)
    }
}

impl AsyncWrite for Connection {
    fn poll_write(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        self.closer.check(context)?;
        Pin::new(&mut self.stream).poll_write(context, bytes)
    }

    fn poll_write_vectored(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        parts: &[io::IoSlice<'_>],
    ) -> Poll<io::Result<usize>> {
        self.closer.check(context)?;
        Pin::new(&mut self.stream).poll_write_vectored(context, parts)
    }

    fn is_write_vectored(&self) -> bool {
        self.stream.is_write_vectored()
    }

    fn poll_flush(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.closer.check(context)?;
        Pin::new(&mut self.stream).poll_flush(context)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_shutdown(context)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use tokio::io::AsyncWriteExt;
    use tokio::time::timeout;

    use super::*;

    /// The client does nothing at all, so nothing but `close` can wake the task
    /// that writes.
    #[test]
    fn a_write_that_waits_ends_when_the_connection_is_closed() {
        let runtime = super::super::testing::runtime().expect("a runtime");
        runtime.block_on(async {
            let listener = TcpListener::bind(("127.0.0.1", 0)).await.expect("a port");
            let mut connections = Connections(listener);
            let address = connections.local_addr().expect("an address");
            let client = TcpStream::connect(address).await.expect("it listens");
            let (mut connection, _) = connections.accept().await;
            let closer = connection.closer.clone();
            // More than the system takes for a client that does not read.
            let bytes = vec![7; 100 * 1024 * 1024];
            // In a task of its own: a time limit around the write itself would ask
            // it again at the end, as if it had been woken.
            let write = tokio::spawn(async move { connection.write_all(&bytes).await });
            // Until the system takes no more. When this is too early, the test
            // proves less and does not fail.
            tokio::time::sleep(Duration::from_millis(100)).await;
            assert!(!write.is_finished(), "nobody reads");
            closer.close();
            let written = timeout(Duration::from_secs(20), write).await;
            let written = written.expect("the write ends").expect("no panic");
            let error = written.expect_err("it was closed");
            assert_eq!(error.kind(), io::ErrorKind::ConnectionAborted);
            drop(client);
        });
    }
}
