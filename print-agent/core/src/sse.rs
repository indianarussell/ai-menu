//! Reads the server's live stream. Only the names of events matter here: what
//! there is to print comes from the job list.

use futures::{Stream, StreamExt, stream::BoxStream};

pub(crate) struct LiveStream {
    body: BoxStream<'static, Option<Vec<u8>>>,
    buffer: Vec<u8>,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Live {
    /// `hello`, `resync`, or something happened: look again.
    Look,
    /// The server ends every stream after a while. Call again at once.
    Bye,
    /// The line broke.
    Lost,
}

impl LiveStream {
    pub fn new<B, E>(body: impl Stream<Item = Result<B, E>> + Send + 'static) -> Self
    where
        B: AsRef<[u8]>,
    {
        let body = body.map(|part| part.ok().map(|bytes| bytes.as_ref().to_vec()));
        Self { body: body.boxed(), buffer: vec![] }
    }

    pub async fn next(&mut self) -> Live {
        loop {
            if let Some(end) = self.buffer.windows(2).position(|two| two == b"\n\n") {
                let message: Vec<u8> = self.buffer.drain(..end + 2).collect();
                let text = String::from_utf8_lossy(&message);
                let name = text.lines().find_map(|line| line.strip_prefix("event:"));
                match name.map(str::trim) {
                    Some("bye") => return Live::Bye,
                    Some(_) => return Live::Look,
                    // A heartbeat.
                    None => continue,
                }
            }
            match self.body.next().await {
                Some(Some(part)) if self.buffer.len() < 1 << 20 => self.buffer.extend(part),
                _ => return Live::Lost,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn events_are_found_however_the_network_cuts_them() {
        let parts =
            ["event: hel", "lo\ndata: {}\n", "\n:\n\nevent: update\ndata: {}\n\nevent: bye\n\n"];
        let parts = parts.map(|part| Ok::<_, std::io::Error>(part.as_bytes().to_vec()));
        let mut stream = LiveStream::new(futures::stream::iter(parts));
        assert_eq!(stream.next().await, Live::Look);
        assert_eq!(stream.next().await, Live::Look);
        assert_eq!(stream.next().await, Live::Bye);
        assert_eq!(stream.next().await, Live::Lost);
    }
}
