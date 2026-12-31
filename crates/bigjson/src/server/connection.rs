//! Connections that the server can close while an answer is on its way.
//!
//! As long as a client reads nothing, the library that writes the answer waits,
//! and asks nobody whether it should go on. So the way out is below it: the
//! connection itself fails.

use std::io;
use std::net::{IpAddr, SocketAddr};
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

/// Any stream, so that a test can have one that takes only a few bytes.
pub(super) struct Connection<S = TcpStream> {
    stream: S,
    closer: Closer,
}

/// What a request can know of its connection.
#[derive(Clone, Debug)]
pub(super) struct Link {
    pub closer: Closer,
    /// The address of the other end.
    from: IpAddr,
    /// The address of this end. `None` when the system does not tell it.
    to: Option<IpAddr>,
}

impl Link {
    /// Whether the other end is on this computer. `from` takes the place of its address, for
    /// tests. A tunnel that ends here cannot be told from a program here.
    pub fn is_from_here(&self, from: Option<IpAddr>) -> bool {
        // An IPv4 address can come as one of IPv6.
        let from = from.unwrap_or(self.from).to_canonical();
        from.is_loopback() || self.to.is_some_and(|to| to.to_canonical() == from)
    }
}

impl Connected<IncomingStream<'_, Connections>> for Link {
    fn connect_info(stream: IncomingStream<'_, Connections>) -> Self {
        let Connection { stream: io, closer } = stream.io();
        Self {
            closer: closer.clone(),
            from: stream.remote_addr().ip(),
            to: io.local_addr().ok().map(|address| address.ip()),
        }
    }
}

impl<S: AsyncRead + Unpin> AsyncRead for Connection<S> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        self.closer.check(context)?;
        Pin::new(&mut self.stream).poll_read(context, buffer)
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for Connection<S> {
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
    use std::task::{Wake, Waker};

    use super::*;

    /// Notes whether the task was woken.
    #[derive(Default)]
    struct Woken(AtomicBool);

    impl Wake for Woken {
        fn wake(self: Arc<Self>) {
            self.0.store(true, Ordering::Relaxed);
        }
    }

    /// The client does nothing at all, so nothing but `close` can wake the task
    /// that writes.
    #[test]
    fn a_write_that_waits_ends_when_the_connection_is_closed() {
        // The other end takes 16 bytes and never reads.
        let (stream, _client) = tokio::io::duplex(16);
        let closer = Closer::default();
        let mut connection = Connection {
            stream,
            closer: closer.clone(),
        };
        let woken = Arc::new(Woken::default());
        let waker = Waker::from(Arc::clone(&woken));
        let mut context = Context::from_waker(&waker);
        let mut write = || Pin::new(&mut connection).poll_write(&mut context, &[7; 16]);

        assert!(matches!(write(), Poll::Ready(Ok(16))));
        assert!(write().is_pending());
        assert!(!woken.0.load(Ordering::Relaxed));
        closer.close();
        assert!(woken.0.load(Ordering::Relaxed));
        let Poll::Ready(Err(error)) = write() else {
            panic!("the write goes on");
        };
        assert_eq!(error.kind(), io::ErrorKind::ConnectionAborted);
    }

    #[test]
    fn only_an_address_of_this_computer_is_from_here() {
        for (from, to, is_here) in [
            ("127.0.0.1", Some("127.0.0.1"), true),
            ("127.0.0.1", None, true),
            ("::1", Some("::1"), true),
            ("::ffff:127.0.0.1", Some("::ffff:127.0.0.1"), true),
            // This computer, by the address that it has in the network.
            ("192.0.2.7", Some("192.0.2.7"), true),
            ("192.0.2.7", Some("::ffff:192.0.2.7"), true),
            ("192.0.2.8", Some("192.0.2.7"), false),
            ("192.0.2.8", None, false),
            ("2001:db8::8", Some("2001:db8::7"), false),
            // From a container, through the port that it has here.
            ("172.17.0.1", Some("172.17.0.2"), false),
        ] {
            let address = |text: &str| text.parse::<IpAddr>().expect("an address");
            let link = Link {
                closer: Closer::default(),
                from: address(from),
                to: to.map(address),
            };
            assert_eq!(link.is_from_here(None), is_here, "{from} to {to:?}");
        }
    }

    #[test]
    fn a_small_answer_does_not_wait_for_the_next_one() {
        let runtime = super::super::testing::runtime().expect("a runtime");
        runtime.block_on(async {
            let listener = TcpListener::bind(("127.0.0.1", 0)).await.expect("a port");
            let mut connections = Connections(listener);
            let address = connections.local_addr().expect("an address");
            let _client = TcpStream::connect(address).await.expect("it listens");
            let (connection, _) = connections.accept().await;
            assert!(connection.stream.nodelay().expect("the system tells it"));
        });
    }
}
