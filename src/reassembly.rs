//! The receiving node's side of APS: it takes a data frame whole, puts the
//! blocks of a fragmented transmission back together under their counter,
//! and acknowledges what asked to be — every unfragmented frame, and the
//! last block of a transmission once every block is in. The same reassembly
//! runs inside the loopback radio and behind a real one.

use std::collections::VecDeque;

use transport::error::{Result, protocol_error};

use crate::frame::{Fragment, Frame, Header};

/// What the node has to say back, and what it has taken whole.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Response {
    /// Acknowledgements for the sender, in order.
    pub acks: Vec<Frame<'static>>,
    /// A transmission that just completed: its header and its bytes.
    pub complete: Option<(Header, Vec<u8>)>,
}

/// One transmission being put together.
#[derive(Debug)]
struct Transmission {
    header: Header,
    blocks: Vec<Option<Vec<u8>>>,
}

impl Transmission {
    fn complete(&self) -> bool {
        self.blocks.iter().all(Option::is_some)
    }

    fn join(self) -> (Header, Vec<u8>) {
        let bytes = self.blocks.into_iter().flatten().flatten().collect();
        (self.header, bytes)
    }
}

/// One node's APS receive side.
#[derive(Debug, Default)]
pub struct Reassembly {
    transmission: Option<Transmission>,
    complete: VecDeque<(Header, Vec<u8>)>,
}

impl Reassembly {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// One frame from the radio, its payload copied once, into what keeps
    /// it.
    ///
    /// # Errors
    /// A block of a transmission that did not start, a block beyond the
    /// count, or a first block while another transmission is under way.
    pub fn handle(&mut self, frame: Frame<'_>) -> Result<Response> {
        let mut response = Response::default();
        if frame.ack {
            return Ok(response);
        }
        let ack = frame.ack_request.then(|| frame.acknowledging());
        let Frame {
            header,
            fragment,
            payload,
            ..
        } = frame;
        let payload = payload.into_owned();
        match fragment {
            None => self.complete.push_back((header, payload)),
            Some(Fragment::First { count }) => {
                if self.transmission.is_some() {
                    return Err(protocol_error("a first block while another is under way"));
                }
                let mut blocks = vec![Some(payload)];
                blocks.resize(usize::from(count).max(1), None);
                self.transmission = Some(Transmission { header, blocks });
            }
            Some(Fragment::Block { index }) => {
                let transmission = self.transmission.as_mut().ok_or_else(|| {
                    protocol_error("a block of a transmission that did not start")
                })?;
                if transmission.header.counter != header.counter {
                    return Err(protocol_error("a block under another counter"));
                }
                let slot = transmission
                    .blocks
                    .get_mut(usize::from(index))
                    .ok_or_else(|| protocol_error("a block beyond the count"))?;
                *slot = Some(payload);
            }
        }
        if let Some(transmission) = self.transmission.take_if(|t| t.complete()) {
            self.complete.push_back(transmission.join());
        }
        if let Some(ack) = ack.filter(|_| fragment.is_none() || self.transmission.is_none()) {
            response.acks.push(ack);
        }
        response.complete = self.complete.pop_front();
        Ok(response)
    }
}

#[cfg(test)]
mod tests {
    use std::assert_matches;

    use super::*;
    use crate::frame;

    fn header() -> Header {
        Header {
            destination: 0,
            source: 0x1a2b,
            endpoint: 1,
            cluster: 0x0402,
            profile: 0x0104,
            counter: 9,
        }
    }

    #[test]
    fn blocks_come_back_together_and_the_last_is_acknowledged() {
        let mut node = Reassembly::new();
        let long = transport::payload::patterned(300);
        let mut frames = frame::frames(&header(), &long).expect("frames");
        let last = frames.pop().expect("blocks");
        for frame in frames {
            let response = node.handle(frame).expect("block");
            assert_eq!(response, Response::default(), "nothing until the last");
        }
        let response = node.handle(last).expect("last");
        let [ack] = response.acks.as_slice() else {
            panic!("one acknowledgement, not {}", response.acks.len());
        };
        assert!(ack.ack);
        assert_eq!(response.complete, Some((header(), long)));
    }

    #[test]
    fn an_unfragmented_frame_is_whole_and_acknowledged_at_once() {
        let mut node = Reassembly::new();
        let frame = Frame::data(header(), None, b"on").expect("frame");
        let ack = frame.acknowledging();
        let response = node.handle(frame).expect("data");
        assert_eq!(response.acks.len(), 1);
        assert_eq!(response.complete, Some((header(), b"on".to_vec())));
        let response = node.handle(ack).expect("an ack");
        assert_eq!(response, Response::default(), "an ack is not data");
    }

    #[test]
    fn a_block_out_of_place_is_refused() {
        let mut node = Reassembly::new();
        let stray = Frame::data(header(), Some(Fragment::Block { index: 1 }), b"x").expect("f");
        assert_matches!(node.handle(stray.clone()), Err(_), "no transmission");
        let first = Frame::data(header(), Some(Fragment::First { count: 2 }), b"a").expect("f");
        node.handle(first.clone()).expect("first");
        assert_matches!(node.handle(first), Err(_), "another first");
        let beyond = Frame::data(header(), Some(Fragment::Block { index: 2 }), b"x").expect("f");
        assert_matches!(node.handle(beyond), Err(_), "beyond the count");
        let mut other = header();
        other.counter = 10;
        let elsewhere = Frame::data(other, Some(Fragment::Block { index: 1 }), b"x").expect("f");
        assert_matches!(node.handle(elsewhere), Err(_), "another counter");
        let response = node.handle(stray).expect("the block that was due");
        assert_eq!(response.complete, Some((header(), b"ax".to_vec())));
    }
}
