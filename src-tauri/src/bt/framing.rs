// Wire framing for the RedmiBuds control protocol.
// Header FE DC BA, type, opcode, payload_len (BE, u16), [00 if response], seq, payload, trailer EF.
// See research/PROTOCOL.md.

pub const MESSAGE_HEADER: [u8; 3] = [0xFE, 0xDC, 0xBA];
pub const MESSAGE_TRAILER: u8 = 0xEF;

pub const TYPE_PHONE_REQUEST: u8 = 0xC4;
pub const TYPE_RESPONSE: u8 = 0x04;
pub const TYPE_EARBUDS_REQUEST: u8 = 0xC0;
pub const TYPE_EARBUDS_NOTIFY: u8 = 0xC7;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MessageType {
    PhoneRequest,
    Response,
    EarbudsRequest,
    EarbudsNotify,
    Unknown(u8),
}

impl MessageType {
    pub fn code(self) -> u8 {
        match self {
            MessageType::PhoneRequest => TYPE_PHONE_REQUEST,
            MessageType::Response => TYPE_RESPONSE,
            MessageType::EarbudsRequest => TYPE_EARBUDS_REQUEST,
            MessageType::EarbudsNotify => TYPE_EARBUDS_NOTIFY,
            MessageType::Unknown(c) => c,
        }
    }

    pub fn from_code(code: u8) -> Self {
        match code {
            TYPE_PHONE_REQUEST => MessageType::PhoneRequest,
            TYPE_RESPONSE => MessageType::Response,
            TYPE_EARBUDS_REQUEST => MessageType::EarbudsRequest,
            TYPE_EARBUDS_NOTIFY => MessageType::EarbudsNotify,
            c => MessageType::Unknown(c),
        }
    }

    /// Request types carry the 0x40 bit and have a shorter (no 0x00 pad) header.
    pub fn is_request(self) -> bool {
        self.code() & 0x40 != 0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Opcode {
    GetDeviceInfo = 0x02,
    Anc = 0x08,
    GetDeviceRunInfo = 0x09,
    ReportStatus = 0x0E,
    AuthChallenge = 0x50,
    AuthConfirm = 0x51,
    SetConfig = 0xF2,
    GetConfig = 0xF3,
    NotifyConfig = 0xF4,
    Unknown = 0xFF,
}

impl Opcode {
    pub fn from_code(code: u8) -> Self {
        match code {
            0x02 => Opcode::GetDeviceInfo,
            0x08 => Opcode::Anc,
            0x09 => Opcode::GetDeviceRunInfo,
            0x0E => Opcode::ReportStatus,
            0x50 => Opcode::AuthChallenge,
            0x51 => Opcode::AuthConfirm,
            0xF2 => Opcode::SetConfig,
            0xF3 => Opcode::GetConfig,
            0xF4 => Opcode::NotifyConfig,
            _ => Opcode::Unknown,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Message {
    pub msg_type: MessageType,
    pub opcode: Opcode,
    pub opcode_raw: u8,
    pub sequence: u8,
    pub payload: Vec<u8>,
}

impl Message {
    pub fn new(msg_type: MessageType, opcode: Opcode, sequence: u8, payload: Vec<u8>) -> Self {
        Message {
            msg_type,
            opcode,
            opcode_raw: opcode as u8,
            sequence,
            payload,
        }
    }

    pub fn encode(&self) -> Vec<u8> {
        let size_add: usize = if self.msg_type.is_request() { 1 } else { 2 };
        let payload_len = self.payload.len() + size_add;

        let mut buf = Vec::with_capacity(payload_len + 8);
        buf.extend_from_slice(&MESSAGE_HEADER);
        buf.push(self.msg_type.code());
        buf.push(self.opcode_raw);
        buf.push((payload_len >> 8) as u8);
        buf.push((payload_len & 0xFF) as u8);
        if !self.msg_type.is_request() {
            buf.push(0x00);
        }
        buf.push(self.sequence);
        buf.extend_from_slice(&self.payload);
        buf.push(MESSAGE_TRAILER);
        buf
    }

    /// Parse exactly one frame: header, declared length, trailer. Returns None
    /// for anything that is not a complete, self-consistent frame.
    pub fn from_bytes(bytes: &[u8]) -> Option<Message> {
        if bytes.len() < 7 || bytes[..3] != MESSAGE_HEADER {
            return None;
        }
        let msg_type = MessageType::from_code(bytes[3]);
        let opcode_raw = bytes[4];
        let payload_offset = 3 + if msg_type.is_request() { 5 } else { 6 };
        if bytes.len() < payload_offset + 1 || bytes[bytes.len() - 1] != MESSAGE_TRAILER {
            return None;
        }
        // payload_len counts the seq byte (plus the response pad), so the
        // whole frame is always 8 bytes longer than the declared value.
        let declared = u16::from_be_bytes([bytes[5], bytes[6]]) as usize;
        if declared + 8 != bytes.len() {
            return None;
        }
        let sequence = bytes[payload_offset - 1];
        let payload = bytes[payload_offset..bytes.len() - 1].to_vec();
        Some(Message {
            msg_type,
            opcode: Opcode::from_code(opcode_raw),
            opcode_raw,
            sequence,
            payload,
        })
    }
}

/// Largest frame accepted by the decoder. Protocol messages are tiny; a larger
/// declared length means the stream lost sync, so rescan instead of buffering.
const MAX_FRAME_LEN: usize = 4096;

/// Incremental stream parser.
///
/// RFCOMM delivers a byte stream: a frame may arrive split across reads,
/// several frames may arrive in one read, and a payload may legitimately
/// contain the header bytes. Frames are therefore delimited by the declared
/// length (always `payload_len + 8` bytes), not by scanning for headers; the
/// header scan is only used to resync after garbage or a bad length.
#[derive(Debug, Default)]
pub struct FrameDecoder {
    buffer: Vec<u8>,
}

impl FrameDecoder {
    pub fn new() -> Self {
        Self::default()
    }

    /// Append a chunk read from the socket and return every frame completed by
    /// it. A trailing partial frame stays buffered for the next call.
    pub fn push(&mut self, chunk: &[u8]) -> Vec<Message> {
        self.buffer.extend_from_slice(chunk);
        let mut messages = Vec::new();

        loop {
            let Some(start) = self
                .buffer
                .windows(MESSAGE_HEADER.len())
                .position(|w| w == MESSAGE_HEADER.as_slice())
            else {
                // No header here; keep only a possible partial header tail.
                let keep = self.buffer.len().min(MESSAGE_HEADER.len() - 1);
                let drop_len = self.buffer.len() - keep;
                self.buffer.drain(..drop_len);
                break;
            };
            if start > 0 {
                self.buffer.drain(..start);
            }
            if self.buffer.len() < 7 {
                break; // type/opcode/length not here yet
            }

            let msg_type = MessageType::from_code(self.buffer[3]);
            let declared = u16::from_be_bytes([self.buffer[5], self.buffer[6]]) as usize;
            let min_declared = if msg_type.is_request() { 1 } else { 2 };

            if declared < min_declared || declared + 8 > MAX_FRAME_LEN {
                // Implausible length: this header is not the start of a frame.
                self.buffer.drain(..MESSAGE_HEADER.len());
                continue;
            }

            let total = declared + 8;
            if self.buffer.len() < total {
                break; // wait for the rest of the frame
            }
            if self.buffer[total - 1] != MESSAGE_TRAILER {
                // The declared length does not land on a trailer: resync from
                // the next header so a bad length cannot wedge the stream.
                self.buffer.drain(..MESSAGE_HEADER.len());
                continue;
            }
            if let Some(message) = Message::from_bytes(&self.buffer[..total]) {
                messages.push(message);
            }
            self.buffer.drain(..total);
        }

        messages
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_request() {
        let m = Message::new(MessageType::PhoneRequest, Opcode::Anc, 7, vec![0x02, 0x04, 0x01]);
        let bytes = m.encode();
        let parsed = Message::from_bytes(&bytes).unwrap();
        assert_eq!(parsed.msg_type, MessageType::PhoneRequest);
        assert_eq!(parsed.opcode_raw, 0x08);
        assert_eq!(parsed.sequence, 7);
        assert_eq!(parsed.payload, vec![0x02, 0x04, 0x01]);
    }

    #[test]
    fn roundtrip_response() {
        let m = Message::new(MessageType::Response, Opcode::AuthConfirm, 3, vec![0x01]);
        let bytes = m.encode();
        let parsed = Message::from_bytes(&bytes).unwrap();
        assert_eq!(parsed.msg_type, MessageType::Response);
        assert_eq!(parsed.payload, vec![0x01]);
    }

    #[test]
    fn rejects_truncated_frames() {
        let m = Message::new(MessageType::PhoneRequest, Opcode::Anc, 7, vec![0x02, 0x04, 0x01]);
        let bytes = m.encode();
        for cut in 0..bytes.len() {
            assert!(
                Message::from_bytes(&bytes[..cut]).is_none(),
                "a {cut}-byte prefix parsed as a frame"
            );
        }
        let mut bad_trailer = bytes.clone();
        *bad_trailer.last_mut().unwrap() = 0x00;
        assert!(Message::from_bytes(&bad_trailer).is_none());
        let mut bad_length = bytes.clone();
        bad_length[6] = bad_length[6].wrapping_add(1);
        assert!(Message::from_bytes(&bad_length).is_none());
    }

    #[test]
    fn decoder_reassembles_split_frames() {
        let m = Message::new(
            MessageType::Response,
            Opcode::GetDeviceInfo,
            9,
            vec![0xAA, 0xBB],
        );
        let bytes = m.encode();
        let (head, tail) = bytes.split_at(4);

        let mut decoder = FrameDecoder::new();
        assert!(decoder.push(head).is_empty());
        let parsed = decoder.push(tail);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].sequence, 9);
        assert_eq!(parsed[0].payload, vec![0xAA, 0xBB]);
    }

    #[test]
    fn decoder_handles_byte_at_a_time_delivery() {
        let m = Message::new(
            MessageType::PhoneRequest,
            Opcode::AuthChallenge,
            5,
            (0..17u8).collect(),
        );
        let bytes = m.encode();
        let mut decoder = FrameDecoder::new();
        let mut parsed = Vec::new();
        for byte in &bytes {
            parsed.extend(decoder.push(std::slice::from_ref(byte)));
        }
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].payload, m.payload);
    }

    #[test]
    fn decoder_keeps_payloads_that_contain_the_header() {
        let a = Message::new(
            MessageType::PhoneRequest,
            Opcode::SetConfig,
            2,
            vec![0xFE, 0xDC, 0xBA, 0x00, 0xEF],
        );
        let b = Message::new(
            MessageType::EarbudsNotify,
            Opcode::NotifyConfig,
            3,
            vec![0x42, 0xFE, 0xDC, 0xBA, 0x7F],
        );
        let mut stream = a.encode();
        stream.extend_from_slice(&b.encode());

        let parsed = FrameDecoder::new().push(&stream);
        assert_eq!(parsed.len(), 2, "frames: {parsed:?}");
        assert_eq!(parsed[0].payload, a.payload);
        assert_eq!(parsed[1].payload, b.payload);
    }

    #[test]
    fn decoder_emits_back_to_back_frames() {
        let a = Message::new(MessageType::PhoneRequest, Opcode::Anc, 1, vec![0x01]);
        let b = Message::new(MessageType::EarbudsNotify, Opcode::ReportStatus, 2, vec![]);
        let mut stream = a.encode();
        stream.extend_from_slice(&b.encode());

        let parsed = FrameDecoder::new().push(&stream);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].opcode, Opcode::Anc);
        assert_eq!(parsed[1].opcode, Opcode::ReportStatus);
    }

    #[test]
    fn decoder_resyncs_past_garbage() {
        let frame = Message::new(MessageType::Response, Opcode::NotifyConfig, 4, vec![]).encode();
        let mut stream = vec![0x00, 0xFF, 0x42];
        stream.extend_from_slice(&frame);

        let parsed = FrameDecoder::new().push(&stream);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].sequence, 4);
    }
}
