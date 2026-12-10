// A connected buds session: owns the RFCOMM socket, performs the auth handshake,
// runs the read loop, handles commands, and emits state events.
//
// Threading: a dedicated reader thread blocks on DataReader.LoadAsync (never
// canceled — canceling a WinRT DataReader operation poisons it with
// RO_E_CLOSED) and forwards raw chunks over a channel. The session loop
// multiplexes between incoming chunks and control commands with recv_timeout.

use std::sync::mpsc::{Receiver, Sender};
use std::time::Duration;

use windows::core::{Error, HRESULT, Result};
use windows::Storage::Streams::{ByteOrder, DataReader, DataWriter, InputStreamOptions};

use super::discovery::connect_rfcomm;
use super::framing::{FrameDecoder, Message, MessageType, Opcode};
use super::protocol::{AncMode, DeviceState, Protocol};
use super::wait::{wait_op, wait_op_forever, DEFAULT_TIMEOUT};

#[derive(Debug, Clone, serde::Serialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum SessionEvent {
    Connected,
    Authenticated,
    StateUpdated { state: DeviceState },
    Disconnected { reason: String },
}

pub enum SessionCommand {
    SetAnc(AncMode),
    SetEqPreset(u8),
    SetEqCurve([i8; 10]),
    SetGesture { interaction: u8, left: bool, value: u8 },
    SetBoolConfig { config_id: u8, value: bool },
    SetStrength { target: u8, mode: u8 },
    Disconnect,
}

const LOOP_TICK: Duration = Duration::from_millis(250);

pub fn run_session(
    address: u64,
    cmd_rx: Receiver<SessionCommand>,
    event_tx: Sender<SessionEvent>,
) {
    let result = run_session_inner(address, &cmd_rx, &event_tx);
    let reason = match result {
        Ok(()) => "closed".to_string(),
        Err(e) => format!("{e}"),
    };
    let _ = event_tx.send(SessionEvent::Disconnected { reason });
}

fn run_session_inner(
    address: u64,
    cmd_rx: &Receiver<SessionCommand>,
    event_tx: &Sender<SessionEvent>,
) -> Result<()> {
    let socket = connect_rfcomm(address)?;

    let output = socket.OutputStream()?;
    let writer = DataWriter::CreateDataWriter(&output)?;
    writer.SetByteOrder(ByteOrder::BigEndian)?;

    let _ = event_tx.send(SessionEvent::Connected);

    // Reader thread: blocking reads -> raw byte chunks.
    let (chunk_tx, chunk_rx) = std::sync::mpsc::channel::<Result<Vec<u8>>>();
    let input_ref = windows::core::AgileReference::new(&socket.InputStream()?)?;
    std::thread::spawn(move || {
        let input = match input_ref.resolve() {
            Ok(i) => i,
            Err(e) => {
                let _ = chunk_tx.send(Err(e));
                return;
            }
        };
        let reader = match DataReader::CreateDataReader(&input) {
            Ok(r) => r,
            Err(e) => {
                let _ = chunk_tx.send(Err(e));
                return;
            }
        };
        let _ = reader.SetByteOrder(ByteOrder::BigEndian);
        // Partial: complete as soon as ANY bytes are available, not 1024.
        let _ = reader.SetInputStreamOptions(InputStreamOptions::Partial);
        loop {
            let chunk = (|| -> Result<Vec<u8>> {
                // Block indefinitely — idling is normal on this socket. The
                // op completes when data arrives or fails when the socket
                // closes. Never cancel: canceling poisons the DataReader.
                let n = wait_op_forever(reader.LoadAsync(1024)?)? as usize;
                if n == 0 {
                    return Err(Error::new(HRESULT(-4), "socket closed by device"));
                }
                let mut bytes = vec![0u8; n];
                reader.ReadBytes(&mut bytes)?;
                Ok(bytes)
            })();
            let closed = chunk.is_err();
            if chunk_tx.send(chunk).is_err() || closed {
                break;
            }
        }
    });

    // ---- Auth handshake -------------------------------------------------
    let mut proto = Protocol::new();
    let mut state = DeviceState::default();
    // One decoder for the whole session: frames can straddle read boundaries.
    let mut frames = FrameDecoder::new();

    send(&writer, &proto.encode_start_authentication().encode())?;

    let mut authenticated = false;
    let mut answered_peer_challenge = false;
    let mut auth_deadline = 0u32; // ticks of LOOP_TICK; 8s ≈ 32 ticks
    while !authenticated {
        auth_deadline += 1;
        if auth_deadline > 32 {
            return Err(Error::new(HRESULT(-2), "authentication timed out"));
        }
        if !handle_commands(cmd_rx, &mut proto, &writer, event_tx) {
            return Ok(());
        }
        match chunk_rx.recv_timeout(LOOP_TICK) {
            Ok(Ok(bytes)) => {
                for msg in frames.push(&bytes) {
                    if process_message(
                        msg,
                        &mut proto,
                        &mut state,
                        &mut answered_peer_challenge,
                        &writer,
                        event_tx,
                    )? {
                        authenticated = true;
                    }
                }
            }
            Ok(Err(e)) => return Err(e),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                return Err(Error::new(HRESULT(-3), "reader thread died"));
            }
        }
    }

    let _ = event_tx.send(SessionEvent::Authenticated);

    // Mutual auth is complete: read identity/run info, then ask for the
    // configs this model answers.
    let _ = send(&writer, &proto.encode_get_device_info().encode());
    let _ = send(&writer, &proto.encode_get_device_run_info().encode());
    for id in [0x07u8, 0x02, 0x04, 0x29, 0x03, 0x25, 0x3b, 0x0b] {
        let _ = send(&writer, &proto.encode_get_config(id).encode());
    }

    // ---- Main loop -------------------------------------------------------
    loop {
        if !handle_commands(cmd_rx, &mut proto, &writer, event_tx) {
            break;
        }
        match chunk_rx.recv_timeout(LOOP_TICK) {
            Ok(Ok(bytes)) => {
                for msg in frames.push(&bytes) {
                    process_message(
                        msg,
                        &mut proto,
                        &mut state,
                        &mut answered_peer_challenge,
                        &writer,
                        event_tx,
                    )?;
                }
            }
            Ok(Err(e)) => return Err(e),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }

    socket.Close()?;
    Ok(())
}

/// Handle pending commands; returns false if a disconnect was requested.
fn handle_commands(
    cmd_rx: &Receiver<SessionCommand>,
    proto: &mut Protocol,
    writer: &DataWriter,
    event_tx: &Sender<SessionEvent>,
) -> bool {
    while let Ok(cmd) = cmd_rx.try_recv() {
        match cmd {
            SessionCommand::SetGesture {
                interaction,
                left,
                value,
            } => {
                let _ = send(
                    writer,
                    &proto.encode_set_gesture(interaction, left, value).encode(),
                );
                let _ = send(writer, &proto.encode_get_config(0x02).encode());
            }
            SessionCommand::SetBoolConfig { config_id, value } => {
                let _ = send(
                    writer,
                    &proto
                        .encode_set_integer_config(config_id, if value { 1 } else { 0 })
                        .encode(),
                );
                let _ = send(writer, &proto.encode_get_config(config_id).encode());
            }
            SessionCommand::SetStrength { target, mode } => {
                let _ = send(writer, &proto.encode_set_strength(target, mode).encode());
                let _ = send(writer, &proto.encode_get_config(0x0b).encode());
            }
            SessionCommand::Disconnect => {
                let _ = event_tx.send(SessionEvent::Disconnected {
                    reason: "requested".into(),
                });
                return false;
            }
            SessionCommand::SetAnc(mode) => {
                let _ = send(writer, &proto.encode_set_anc(mode).encode());
            }
            SessionCommand::SetEqPreset(preset) => {
                let _ = send(writer, &proto.encode_eq_preset(preset).encode());
                // Verify: ask the buds back for the preset so the UI reflects
                // what they actually accepted.
                let _ = send(writer, &proto.encode_get_config(0x07).encode());
            }
            SessionCommand::SetEqCurve(bands) => {
                let _ = send(writer, &proto.encode_eq_curve(&bands).encode());
                let _ = send(writer, &proto.encode_get_config(0x07).encode());
            }
        }
    }
    true
}

/// Result byte the buds put in their final AUTH_CONFIRM request payload.
/// Missing/short payloads are treated as 0 so firmware that omits it still
/// completes the handshake.
fn auth_confirm_status(payload: &[u8]) -> u8 {
    payload.get(1).copied().unwrap_or(0)
}

/// Whether the buds' AUTH_CONFIRM ACK completes authentication. Some firmware
/// ends the handshake with that ACK, so it counts only once we answered the
/// buds' challenge; an early ACK must not complete auth.
fn auth_ack_completes(answered_peer_challenge: bool) -> bool {
    answered_peer_challenge
}

/// Returns true when the message completes authentication.
fn process_message(
    msg: Message,
    proto: &mut Protocol,
    state: &mut DeviceState,
    answered_peer_challenge: &mut bool,
    writer: &DataWriter,
    event_tx: &Sender<SessionEvent>,
) -> Result<bool> {
    let mut authenticated = false;
    match msg.opcode {
        Opcode::AuthChallenge => {
            if msg.msg_type == MessageType::Response {
                // Buds confirmed our challenge -> send AUTH_CONFIRM.
                send(writer, &proto.encode_auth_confirm().encode())?;
            } else {
                // Buds challenge us -> compute response (payload: 0x01 + challenge).
                if msg.payload.len() >= 17 {
                    let mut challenge = [0u8; 16];
                    challenge.copy_from_slice(&msg.payload[1..17]);
                    let seq = msg.sequence;
                    send(
                        writer,
                        &proto.encode_challenge_response(&challenge, seq).encode(),
                    )?;
                    *answered_peer_challenge = true;
                }
            }
        }
        Opcode::AuthConfirm => {
            if msg.msg_type == MessageType::Response {
                authenticated = auth_ack_completes(*answered_peer_challenge);
            } else {
                // Final mutual confirmation requested by the buds. Payload[1]
                // is their result byte (0x00 = pass); ACK either way, then abort
                // on a rejection instead of proceeding as if auth succeeded.
                let status = auth_confirm_status(&msg.payload);
                send(writer, &proto.encode_auth_confirm_response(msg.sequence).encode())?;
                if status != 0 {
                    return Err(Error::new(
                        HRESULT(-5),
                        format!("earbuds rejected authentication (status=0x{status:02X})"),
                    ));
                }
                authenticated = true;
            }
        }
        Opcode::GetDeviceInfo => {
            Protocol::decode_device_info(&msg.payload, state);
            let _ = event_tx.send(SessionEvent::StateUpdated { state: state.clone() });
        }
        Opcode::GetDeviceRunInfo => {
            Protocol::decode_run_info(&msg.payload, state);
            let _ = event_tx.send(SessionEvent::StateUpdated { state: state.clone() });
        }
        Opcode::ReportStatus => {
            Protocol::decode_device_update(&msg.payload, state);
            let seq = msg.sequence;
            send(writer, &proto.encode_status_ack(seq).encode())?;
            let _ = event_tx.send(SessionEvent::StateUpdated { state: state.clone() });
        }
        Opcode::GetConfig => {
            Protocol::decode_config(&msg.payload, state);
            let _ = event_tx.send(SessionEvent::StateUpdated { state: state.clone() });
        }
        Opcode::NotifyConfig => {
            Protocol::decode_notify_config(&msg.payload, state);
            let seq = msg.sequence;
            send(writer, &proto.encode_notify_config_ack(seq).encode())?;
            let _ = event_tx.send(SessionEvent::StateUpdated { state: state.clone() });
        }
        _ => {}
    }
    Ok(authenticated)
}

fn send(writer: &DataWriter, bytes: &[u8]) -> Result<()> {
    writer.WriteBytes(bytes)?;
    wait_op(writer.StoreAsync()?, DEFAULT_TIMEOUT)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn early_auth_ack_does_not_complete() {
        // Buds ACK our AUTH_CONFIRM before sending their own challenge.
        assert!(!auth_ack_completes(false));
        // Same ACK after we answered the buds' challenge is a valid finish.
        assert!(auth_ack_completes(true));
    }

    #[test]
    fn auth_confirm_status_reads_payload_byte_one() {
        assert_eq!(auth_confirm_status(&[0x01, 0x00]), 0);
        assert_eq!(auth_confirm_status(&[0x01, 0x02]), 0x02);
        // Firmware that sends no result byte must not be failed.
        assert_eq!(auth_confirm_status(&[0x01]), 0);
        assert_eq!(auth_confirm_status(&[]), 0);
    }
}
