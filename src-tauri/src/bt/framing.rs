// Wire framing for the RedmiBuds control protocol.
// Header FE DC BA, type, opcode, payload_len (BE, u16), [00 if response], seq, payload, trailer EF.
// See research/PROTOCOL.md.

pub const MESSAGE_HEADER: [u8; 3] = [0xFE, 0xDC, 0xBA];
pub const MESSAGE_TRAILER: u8 = 0xEF;

pub const TYPE_PHONE_REQUEST: u8 = 0xC4;
pub const TYPE_RESPONSE: u8 = 0x04;
pub const TYPE_EARBUDS_REQUEST: u8 = 0xC0;
pub const TYPE_EARBUDS_NOTIFY: u8 = 0xC7;
pub const TYPE_EARBUDS_NOTIFY_NO_ACK: u8 = 0x87;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MessageType {
    PhoneRequest,
    Response,
    EarbudsRequest,
    EarbudsNotify,
    EarbudsNotifyNoAck,
    Unknown(u8),
}

impl MessageType {
    pub fn code(self) -> u8 {
        match self {
            MessageType::PhoneRequest => TYPE_PHONE_REQUEST,
            MessageType::Response => TYPE_RESPONSE,
            MessageType::EarbudsRequest => TYPE_EARBUDS_REQUEST,
            MessageType::EarbudsNotify => TYPE_EARBUDS_NOTIFY,
            MessageType::EarbudsNotifyNoAck => TYPE_EARBUDS_NOTIFY_NO_ACK,
            MessageType::Unknown(c) => c,
        }
    }

    pub fn from_code(code: u8) -> Self {
        match code {
            TYPE_PHONE_REQUEST => MessageType::PhoneRequest,
            TYPE_RESPONSE => MessageType::Response,
            TYPE_EARBUDS_REQUEST => MessageType::EarbudsRequest,
            TYPE_EARBUDS_NOTIFY => MessageType::EarbudsNotify,
            TYPE_EARBUDS_NOTIFY_NO_ACK => MessageType::EarbudsNotifyNoAck,
            c => MessageType::Unknown(c),
        }
    }

    /// Request and notification types carry bit 7 (0x80) and use the shorter 8-byte
    /// header (no 0x00 status byte). Responses (0x04) clear bit 7 and include the status byte.
    pub fn is_request(self) -> bool {
        self.code() & 0x80 != 0
    }

    /// Bit 6 (0x40) indicates the peer expects an ACK/response (e.g. 0xC7 vs 0x87).
    pub fn expects_ack(self) -> bool {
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

    /// Parse a single framed message from raw bytes (must include header + trailer).
    pub fn from_bytes(bytes: &[u8]) -> Option<Message> {
        if bytes.len() < 7 || bytes[..3] != MESSAGE_HEADER {
            return None;
        }
        let msg_type = MessageType::from_code(bytes[3]);
        let opcode_raw = bytes[4];
        let payload_offset = 3 + if msg_type.is_request() { 5 } else { 6 };
        if bytes.len() < payload_offset + 1 {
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

    /// Stream-safe frame extractor for RFCOMM byte streams (handles partial/split
    /// chunks during active A2DP music playback as well as coalesced frames).
    /// Consumes complete `FE DC BA ... EF` frames from `rx_buf` and leaves any
    /// trailing incomplete frame bytes in `rx_buf` for the next read.
    pub fn extract_frames(rx_buf: &mut Vec<u8>) -> Vec<Message> {
        let mut messages = Vec::new();
        loop {
            // Find header FE DC BA.
            let Some(pos) = rx_buf.windows(3).position(|w| w == MESSAGE_HEADER) else {
                // Keep at most the last 2 bytes in case a header straddles chunk boundaries.
                if rx_buf.len() > 2 {
                    let drop_len = rx_buf.len() - 2;
                    rx_buf.drain(..drop_len);
                }
                break;
            };
            if pos > 0 {
                rx_buf.drain(..pos);
            }
            // Need at least header(3) + type(1) + op(1) + len(2) + trailer(1) = 8 bytes.
            if rx_buf.len() < 8 {
                break;
            }
            let payload_len = u16::from_be_bytes([rx_buf[5], rx_buf[6]]) as usize;
            if payload_len > 1024 {
                // Corrupt header; skip past FE DC BA and resync.
                rx_buf.drain(..3);
                continue;
            }
            let total_len = 8 + payload_len;
            if rx_buf.len() < total_len {
                // Incomplete frame — wait for the next RFCOMM chunk.
                break;
            }
            if rx_buf[total_len - 1] == MESSAGE_TRAILER {
                if let Some(m) = Message::from_bytes(&rx_buf[..total_len]) {
                    messages.push(m);
                }
                rx_buf.drain(..total_len);
            } else {
                // Bad trailer; advance past this FE DC BA and resync.
                rx_buf.drain(..3);
            }
        }
        messages
    }

    /// One notification can piggyback several framed messages; split on headers.
    pub fn split_piggybacked(input: &[u8]) -> Vec<Message> {
        let mut buf = input.to_vec();
        Self::extract_frames(&mut buf)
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
    fn parse_notify_0x87_without_status_byte() {
        // Real REDMI Buds 6 Pro Gaming frame: type=0x87, op=0x0E, payload_len=6, seq=1, payload=[04,00,5F,E4,4B]
        let raw = [0xFE, 0xDC, 0xBA, 0x87, 0x0E, 0x00, 0x06, 0x01, 0x04, 0x00, 0x5F, 0xE4, 0x4B, 0xEF];
        let parsed = Message::from_bytes(&raw).unwrap();
        assert_eq!(parsed.msg_type, MessageType::EarbudsNotifyNoAck);
        assert!(!parsed.msg_type.expects_ack());
        assert_eq!(parsed.sequence, 1);
        assert_eq!(parsed.payload, vec![0x04, 0x00, 0x5F, 0xE4, 0x4B]);
    }
}
