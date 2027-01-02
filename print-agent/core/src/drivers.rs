//! How a slip gets to a printer. Adding a kind of connection means adding one
//! driver here and one line in `driver_for`.

use std::{net::Ipv4Addr, sync::Arc, time::Duration};

use async_trait::async_trait;
use print_protocol::{agent::PrinterState, draw::Paper};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpStream, UdpSocket},
    time::{Instant, timeout, timeout_at},
};

use crate::{
    commands::{DONE_YET, QUESTIONS, question, slip_commands, understand},
    settings::Connection,
};

/// Why a slip didn't print, and how the printer is now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SendError {
    /// Nothing reached the printer, so trying again is safe.
    NotStarted(PrinterState),
    /// Some of it did. It may be on paper.
    PartWay(PrinterState),
}

#[async_trait]
pub trait PrinterDriver: Send + Sync {
    async fn state(&self) -> PrinterState;
    /// Prints one slip and comes back before the deadline. The state is
    /// `Unknown` for a printer that can't say how it is.
    async fn print(&self, paper: &Paper, deadline: Instant) -> Result<PrinterState, SendError>;
}

pub(crate) fn driver_for(connection: &Connection) -> Arc<dyn PrinterDriver> {
    match connection {
        Connection::Network { host, port } => Arc::new(NetworkPrinter::new(host, *port)),
        Connection::Screen => Arc::new(ScreenPrinter),
    }
}

/// Shows its slips on the screen, so it never fails.
struct ScreenPrinter;

#[async_trait]
impl PrinterDriver for ScreenPrinter {
    async fn state(&self) -> PrinterState {
        PrinterState::Ready
    }

    async fn print(&self, _: &Paper, _: Instant) -> Result<PrinterState, SendError> {
        Ok(PrinterState::Ready)
    }
}

/// A printer on the restaurant's network that listens for raw data.
pub struct NetworkPrinter {
    address: String,
}

const CONNECT: Duration = Duration::from_secs(3);
/// A printer on the same network answers within a few milliseconds.
const ANSWER: Duration = Duration::from_millis(800);
/// How long a printer may take nothing before we call it stuck.
const STALL: Duration = Duration::from_secs(15);
const FINISH: Duration = Duration::from_secs(8);

impl NetworkPrinter {
    pub fn new(host: &str, port: u16) -> Self {
        Self { address: format!("{host}:{port}") }
    }

    async fn connect(&self) -> Option<TcpStream> {
        let line = timeout(CONNECT, TcpStream::connect(&self.address)).await.ok()?.ok()?;
        let _ = line.set_nodelay(true);
        Some(line)
    }
}

/// `Err` when the line is dead, `Unknown` when the printer keeps silent.
async fn ask(line: &mut TcpStream) -> std::io::Result<PrinterState> {
    let mut answers = [0; 4];
    for (answer, wanted) in answers.iter_mut().zip(QUESTIONS) {
        line.write_all(&question(wanted)).await?;
        let mut byte = [0];
        match timeout(ANSWER, line.read(&mut byte)).await {
            Err(_) => return Ok(PrinterState::Unknown),
            Ok(Ok(0)) => return Err(std::io::ErrorKind::UnexpectedEof.into()),
            Ok(read) => read?,
        };
        *answer = byte[0];
    }
    Ok(understand(&answers).unwrap_or(PrinterState::Unknown))
}

#[async_trait]
impl PrinterDriver for NetworkPrinter {
    async fn state(&self) -> PrinterState {
        let Some(mut line) = self.connect().await else {
            return PrinterState::Offline;
        };
        ask(&mut line).await.unwrap_or(PrinterState::Offline)
    }

    async fn print(&self, paper: &Paper, deadline: Instant) -> Result<PrinterState, SendError> {
        let off = SendError::NotStarted(PrinterState::Offline);
        let mut line = self.connect().await.ok_or(off)?;
        let before = ask(&mut line).await.map_err(|_| off)?;
        if !before.can_print() {
            return Err(SendError::NotStarted(before));
        }
        let data = slip_commands(paper);
        let gone = SendError::PartWay(PrinterState::Offline);
        let mut sent = 0;
        while sent < data.len() {
            let next = &data[sent..data.len().min(sent + 4096)];
            let stall = deadline.min(Instant::now() + STALL);
            match timeout_at(stall, line.write(next)).await {
                Ok(Ok(count)) if count > 0 => sent += count,
                // Full or broken. One that still answers can say why.
                Err(_) => {
                    let now = timeout_at(deadline, self.state()).await;
                    return Err(SendError::PartWay(now.unwrap_or(PrinterState::Trouble)));
                }
                _ if sent == 0 => return Err(off),
                _ => return Err(gone),
            }
        }
        if before == PrinterState::Unknown {
            // It can't tell us more. Wait a moment for a broken line to show.
            line.shutdown().await.map_err(|_| gone)?;
            let mut byte = [0];
            return match timeout(ANSWER, line.read(&mut byte)).await {
                Ok(Err(_)) => Err(gone),
                _ => Ok(PrinterState::Unknown),
            };
        }
        // Answered after the last line is on paper. Some printers don't know
        // this question, so silence alone means nothing.
        line.write_all(&DONE_YET).await.map_err(|_| gone)?;
        let mut byte = [0];
        let finish = deadline.min(Instant::now() + FINISH);
        match timeout_at(finish, line.read(&mut byte)).await {
            Ok(Ok(0) | Err(_)) => Err(gone),
            Ok(Ok(_)) | Err(_) => match ask(&mut line).await {
                Err(_) => Err(gone),
                Ok(now) if now.can_print() => Ok(now),
                Ok(now) => Err(SendError::PartWay(now)),
            },
        }
    }
}

/// Looks for printers on the network this computer is in: every address that
/// takes a connection on port 9100.
pub async fn find_on_network() -> Vec<String> {
    let Some(own) = own_address().await else {
        return vec![];
    };
    let [a, b, c, me] = own.octets();
    let others = (1..=254).filter(|last| *last != me);
    let tries = others.map(|last| async move {
        let address = Ipv4Addr::new(a, b, c, last);
        let found = timeout(Duration::from_millis(600), TcpStream::connect((address, 9100))).await;
        matches!(found, Ok(Ok(_))).then(|| address.to_string())
    });
    futures::future::join_all(tries).await.into_iter().flatten().collect()
}

/// No packet is sent: the system only picks the way it would take.
async fn own_address() -> Option<Ipv4Addr> {
    let socket = UdpSocket::bind("0.0.0.0:0").await.ok()?;
    socket.connect("192.0.2.1:9").await.ok()?;
    match socket.local_addr().ok()?.ip() {
        std::net::IpAddr::V4(own) if !own.is_loopback() => Some(own),
        _ => None,
    }
}
