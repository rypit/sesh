//! The runtime's streamed reply, split into whole events (ADR 0025;
//! #251): the first thing done to bytes an untrusted runtime sends. What
//! is kept for it is bounded.

/// The most one event of a streamed reply may hold before it ends: a
/// delta is a few hundred bytes, and a whole reply that isn't streamed
/// is read under two of these.
pub const EVENT_MAX: usize = 1 << 20;

/// The most a streamed reply may hold in all: hours of a model's words,
/// and an end to what a runtime that never stops can make the gateway
/// keep for it.
pub const STREAM_MAX: usize = 64 << 20;

/// Splits an SSE byte stream into whole events, so an added event never
/// lands inside another. The runtime is untrusted, so what is kept for it
/// is bounded: an event longer than [`EVENT_MAX`] or a stream longer than
/// its total (by default [`STREAM_MAX`]) is over, and nothing more is taken.
pub struct Events {
    buf: Vec<u8>,
    /// How much of `buf` has been searched for an event's end.
    searched: usize,
    /// Every byte taken so far.
    total: usize,
    /// The most bytes taken in all.
    most: usize,
    over: bool,
}

impl Default for Events {
    /// A streamed reply somebody watches: [`STREAM_MAX`] in all.
    fn default() -> Events {
        Events::most(STREAM_MAX)
    }
}

impl Events {
    /// A splitter that takes at most `most` bytes in all.
    pub fn most(most: usize) -> Events {
        Events {
            buf: Vec::new(),
            searched: 0,
            total: 0,
            most,
            over: false,
        }
    }

    /// Adds bytes; the complete events now available. Each byte is
    /// searched once: a search starts where the last one ended, less the
    /// three bytes an end may have had there already.
    pub fn push(&mut self, chunk: &[u8]) -> Vec<Vec<u8>> {
        if self.over {
            return vec![];
        }
        self.total = self.total.saturating_add(chunk.len());
        if self.total > self.most {
            self.stop();
            return vec![];
        }
        self.buf.extend_from_slice(chunk);
        let mut out = vec![];
        let mut start = 0;
        let mut from = self.searched.saturating_sub(3);
        while let Some((end, len)) = boundary(&self.buf, from) {
            if end + len - start > EVENT_MAX {
                self.stop();
                return out;
            }
            out.push(self.buf[start..end + len].to_vec());
            start = end + len;
            from = start;
        }
        self.buf.drain(..start);
        self.searched = self.buf.len();
        if self.buf.len() > EVENT_MAX {
            self.stop();
        }
        out
    }

    /// Whether the stream was cut for its length: its run has failed.
    pub fn over(&self) -> bool {
        self.over
    }

    fn stop(&mut self) {
        self.over = true;
        self.buf = Vec::new();
        self.searched = 0;
    }

    /// Whatever is left when the stream ends.
    pub fn rest(&mut self) -> Vec<u8> {
        self.searched = 0;
        std::mem::take(&mut self.buf)
    }
}

/// The first event end in `b` at or after `from`: where it starts and
/// how long it is (a blank line, by either line ending).
fn boundary(b: &[u8], from: usize) -> Option<(usize, usize)> {
    (from..b.len().saturating_sub(1)).find_map(|i| {
        if b[i] == b'\n' && b[i + 1] == b'\n' {
            Some((i, 2))
        } else if b[i..].starts_with(b"\r\n\r\n") {
            Some((i, 4))
        } else {
            None
        }
    })
}

#[cfg(test)]
mod tests {
    use super::super::reply;
    use super::*;
    use std::time::Duration;

    #[test]
    fn events_are_split_whole_whatever_the_chunking() {
        // L-OTH-027 (the seam's half)
        let stream = b"data: {\"a\":1}\n\ndata: {\"b\":2}\r\n\r\n: keep\n\ndata: [DONE]\n\n";
        for size in 1..stream.len() {
            let mut e = Events::default();
            let mut got: Vec<Vec<u8>> = vec![];
            for chunk in stream.chunks(size) {
                got.extend(e.push(chunk));
            }
            assert!(e.rest().is_empty());
            assert_eq!(got.concat(), stream.to_vec(), "byte for byte");
            assert_eq!(got.len(), 4);
        }
        let plain = b"data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"hi\"}}]}\n\n";
        let [reply::Event::Chunk(chunk)] = &reply::events(plain)[..] else {
            panic!("a plain event is one chunk and nothing dropped")
        };
        assert_eq!(reply::answer(chunk), Some("hi"));
    }

    #[test]
    fn an_event_or_a_stream_too_long_is_over_and_nothing_more_is_taken() {
        // #251 (CWE-770): the runtime is untrusted, so what the seam keeps
        // of its stream is bounded.
        let mut e = Events::default();
        assert_eq!(e.push(b"data: a\n\ndata: ").len(), 1);
        let piece = vec![b'x'; 64 << 10];
        for _ in 0..(EVENT_MAX / piece.len()) {
            assert!(e.push(&piece).is_empty());
        }
        assert!(e.over(), "an event past its limit");
        assert!(e.push(b"\n\ndata: b\n\n").is_empty(), "nothing more");
        assert!(e.rest().is_empty(), "and nothing was kept");
        // An event of an event's limit passes, with what follows it; one
        // byte longer doesn't, though its end came in the same chunk, and
        // what came before it does.
        for (more, events, over) in [(0, 3, false), (1, 1, true)] {
            let mut e = Events::default();
            let mut big = b"data: a\n\n".to_vec();
            big.resize(big.len() + EVENT_MAX - 2 + more, b'x');
            big.extend_from_slice(b"\n\ndata: b\n\n");
            assert_eq!(e.push(&big).len(), events);
            assert_eq!(e.over(), over);
        }
        // Every event ends, and the stream is too long all the same.
        let mut e = Events::default();
        let mut ev = vec![b'x'; (1 << 20) - 2];
        ev.extend_from_slice(b"\n\n");
        for _ in 0..(STREAM_MAX >> 20) {
            assert_eq!(e.push(&ev).len(), 1);
        }
        assert!(!e.over());
        assert!(e.push(b"data: one more\n\n").is_empty());
        assert!(e.over(), "a stream past its limit");
    }

    #[test]
    fn events_are_split_in_linear_time() {
        // #251 (CWE-407): each byte is searched once for an event's end. An
        // event that comes a few bytes at a time was searched whole again at
        // every chunk, and a chunk of many events to its end for each. The
        // limit is generous so a slow machine never fails it.
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut e = Events::default();
            let slow = vec![b'x'; EVENT_MAX - 16];
            let mut got = 0;
            for chunk in slow.chunks(7) {
                got += e.push(chunk).len();
            }
            got += e.push(b"\r\n\r").len();
            got += e.push(b"\n").len();
            let many = b"\n\n".repeat(256 << 10);
            got += e.push(&many).len();
            let _ = tx.send((got, e.over(), e.rest().len()));
        });
        let got = rx
            .recv_timeout(Duration::from_secs(20))
            .expect("took too long: work that should be linear in the input");
        assert_eq!(got, (1 + (256 << 10), false, 0));
    }

    #[test]
    fn a_kept_replys_total_is_its_own() {
        // specs/114: a reply that is kept is read under a smaller total.
        let mut e = Events::most(16);
        assert_eq!(e.push(b"data: a\n\n").len(), 1);
        assert!(!e.over());
        assert!(e.push(b"data: bbbbbbbb\n\n").is_empty());
        assert!(e.over());
    }
}
