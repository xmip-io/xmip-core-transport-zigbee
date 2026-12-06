# xmip-core-transport-zigbee

Zigbee transport: the APS (application support sublayer) above Zigbee's
network layer, on IEEE 802.15.4 radios. A Stream is one APS data frame, or a
fragmented transmission of numbered blocks the receiver acknowledges once
every block is in. A Receive Location is a node taking what is sent to it; a
Send Location sends to a node and endpoint, in a profile and a cluster. A
technology of
[xmip-core-transport](https://github.com/xmip-io/xmip-core-transport).

A send gathers the Message, sends it as one transmission and waits for its
acknowledgement. One frame carries up to 100 bytes; a longer Stream goes in
blocks of 98, at most 255 of them (`frame::MAX_STREAM`), and more is refused.
A Send Location's address may name the node and endpoint after the radio,
`zigbee://wpan0/0x0002/1`, as a target may, the node a `0x` number read by
`codec::hex::prefixed_number`; where it names none, the coordinator,
`0x0000`, at its first endpoint. An arrival's origin names the radio, the
sender and the cluster: `zigbee://wpan0/0x1a2b/1?cluster=0x0402`.

## The radio

The radio is the transport capability's `ieee802154::Radio`, and a frame's
MAC (medium access control) header and check sequence are the radio's: this
crate hands it the network frame, to the short address the network header
names — one hop, no route — and takes frames back with the short address
that sent them (ADR-0051, amendment 2026-11-27). What one frame carries
above the MAC, `frame::MAX_NPDU`, is the radio's
`net::ieee802154::MAX_PAYLOAD`. A Location's address names the radio:

- **an interface of Linux's kernel**, `zigbee://wpan0`, an `AF_IEEE802154`
  datagram socket bound to the interface's own PAN (personal area network)
  and short address (`net::ieee802154::Interface`), which asks for no
  `CAP_NET_RAW`. The Location's `short_address` must be the interface's,
  since the kernel's MAC sends from it; another is refused, naming both.
  Elsewhere, and on a Linux whose kernel carries no 802.15.4 sockets, it is
  refused in words, so `xmip-service` links Zigbee on Linux alone;
- **`loopback`**, the receiving node in process, the coordinator
  reassembling and acknowledging, which every test and the System Tests
  drive (`src/loopback.rs`).

Proven through a node on Linux's two virtual radios, `mac802154_hwsim`'s
`wpan0` and `wpan1`, by the estate's service test (`aired.rs`), the far end
acknowledging as it takes.

## Acknowledgement

The sender is acknowledged after the whole receive cycle. The APS
acknowledgement of the frame that completes a transmission, the unfragmented
frame or the last block, is sent on Accepted and withheld on Failed, so the
sender's retries send the transmission again. APS has no negative
acknowledgement (Zigbee Specification, chapter 2.2, the APS sub-layer), so
nothing tells a sender not to send again: on Refused the acknowledgement is
sent, the transmission taken and not sent again, and the refusal is what the
runtime audited. A transmission that asked for no acknowledgement waits for
nobody and is at-most-once. Each transmission arrives whole.

## Security

- **The wire.** On the air unprotected both ways: no frame carries a
  network or APS security header, and this crate holds no key
  (`src/frame.rs`). A receive hands the identity gates the sender's short
  address as its link-layer address, ADR-0050's `mac`, which nothing
  proves.
- **What it presents.** Nothing; naming a `secret` refuses the Location as
  the node starts.
- **Not spoken yet.** Zigbee's network security: frames encrypted and
  authenticated by AES-CCM* under the network key a trust center hands out
  at join (open problem 278).

## The declaration

`src/declaration.rs` declares the settings and the scheme `zigbee`, which
`Configured` reads; the crate builds with its `declaration` feature alone,
as the capability's guide says:
[The declaration](https://github.com/xmip-io/xmip-core-transport/blob/main/doc/adding-a-transport.md#the-declaration).
`PROFILE`, `CLUSTER` and `TIMEOUT` are declared there too, and the code
reads them from there.

| setting | side | default | what it sets |
| --- | --- | --- | --- |
| `short_address` | both | required | this node's short address; on an interface, the interface's own |
| `profile` | send | `0x0104`, Home Automation | the profile each frame sent names |
| `cluster` | send | `0x0402`, temperature measurement | the cluster each frame sent names |
| `timeout` | both | 5 seconds | the wait for a frame or an acknowledgement |

## Verification

The included workflow is manual-only and calls the versioned shared workflow at
`xmip-io/.github@v1`.
