// A connected buds session: owns the RFCOMM socket, performs the auth handshake,
// runs the read loop, handles commands, and emits state events.
//
// Threading: a dedicated reader thread blocks on DataReader.LoadAsync (never
// canceled — canceling a WinRT DataReader operation poisons it with
// RO_E_CLOSED) and forwards raw chunks over a channel. The session loop
// multiplexes between incoming chunks and control commands with recv_timeout.

use std::collections::VecDeque;
use std::sync::mpsc::{Receiver, Sender};
use std::time::Duration;

use windows::core::{Error, HRESULT, Result};
use windows::Storage::Streams::{ByteOrder, DataReader, DataWriter, InputStreamOptions};

use super::discovery::connect_rfcomm;
use super::framing::{Message, MessageType, Opcode};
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
    SetEarDetection(bool),
    FindEarbuds { start: bool, target: u8 },
    SetStrength { target: u8, mode: u8 },
    Disconnect,
}

const LOOP_TICK: Duration = Duration::from_millis(15);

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
    let mut rx_buf: Vec<u8> = Vec::with_capacity(1024);

    // Give the earbud's RFCOMM channel a brief moment to settle when A2DP music is streaming.
    std::thread::sleep(Duration::from_millis(120));
    send(&writer, &proto.encode_start_authentication().encode())?;

    let mut phone_authed = false;
    let mut buds_authed = false;
    let mut auth_retried = false;
    let mut auth_deadline = 0u32; // ticks of LOOP_TICK (15ms); 10s = ~667 ticks
    while !(phone_authed && buds_authed) {
        auth_deadline += 1;
        if auth_deadline == 150 && !phone_authed && !buds_authed && !auth_retried {
            auth_retried = true;
            crate::logger::log("proto", "No auth reply after 2.25s; resending StartAuthentication");
            let _ = send(&writer, &proto.encode_start_authentication().encode());
        }
        if auth_deadline > 667 {
            // Fallback: if one side completed and the other never sent a challenge, proceed.
            if phone_authed || buds_authed {
                break;
            }
            return Err(Error::new(HRESULT(-2), "authentication timed out"));
        }
        if !handle_commands(cmd_rx, &mut proto, &mut state, &writer, event_tx) {
            return Ok(());
        }
        match chunk_rx.recv_timeout(LOOP_TICK) {
            Ok(Ok(bytes)) => {
                rx_buf.extend_from_slice(&bytes);
                for msg in Message::extract_frames(&mut rx_buf) {
                    process_message(
                        msg,
                        &mut proto,
                        &mut state,
                        &writer,
                        event_tx,
                        &mut phone_authed,
                        &mut buds_authed,
                    )?;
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

    // Mutual authentication is now complete. Enqueue initial device info, run info,
    // and config queries into a paced TX queue so we drain incoming RX frames & send
    // ACKs between every outgoing query (prevents RFCOMM RX overflow during active A2DP music).
    let mut tx_queue: VecDeque<Vec<u8>> = VecDeque::new();
    let enqueue_initial_queries = |q: &mut VecDeque<Vec<u8>>, proto: &mut Protocol| {
        q.push_back(proto.encode_get_device_info().encode());
        q.push_back(proto.encode_get_device_run_info().encode());
        for id in [0x07u8, 0x02, 0x04, 0x06, 0x29, 0x03, 0x25, 0x3b, 0x0b] {
            q.push_back(proto.encode_get_config(id).encode());
        }
    };
    enqueue_initial_queries(&mut tx_queue, &mut proto);

    // ---- Main loop -------------------------------------------------------
    let mut main_ticks: u32 = 0;
    let mut last_tx_tick: u32 = 0;
    let mut retries_done: u8 = 0;
    loop {
        if !handle_commands(cmd_rx, &mut proto, &mut state, &writer, event_tx) {
            break;
        }
        main_ticks = main_ticks.saturating_add(1);

        // Send at most 1 queued query every 3 ticks (~45ms) while keeping RX drained.
        if !tx_queue.is_empty() && (main_ticks == 1 || main_ticks.saturating_sub(last_tx_tick) >= 3) {
            if let Some(pkt) = tx_queue.pop_front() {
                let _ = send(&writer, &pkt);
                last_tx_tick = main_ticks;
            }
        }

        // If A2DP streaming still caused the initial info packet to be dropped,
        // retry cleanly once at 2.5s and 5.5s until firmware or battery arrives.
        let synced = state.firmware.is_some()
            || state.battery.left.is_some()
            || state.battery.right.is_some();
        if !synced
            && tx_queue.is_empty()
            && ((retries_done == 0 && main_ticks >= 165) || (retries_done == 1 && main_ticks >= 365))
        {
            retries_done += 1;
            crate::logger::log(
                "proto",
                format!(
                    "No device info yet after {}ms; re-queuing initial sync (#{retries_done})",
                    main_ticks * 15
                ),
            );
            tx_queue.push_back(proto.encode_get_device_info().encode());
            tx_queue.push_back(proto.encode_get_device_run_info().encode());
        }

        match chunk_rx.recv_timeout(LOOP_TICK) {
            Ok(Ok(bytes)) => {
                rx_buf.extend_from_slice(&bytes);
                for msg in Message::extract_frames(&mut rx_buf) {
                    process_message(
                        msg,
                        &mut proto,
                        &mut state,
                        &writer,
                        event_tx,
                        &mut phone_authed,
                        &mut buds_authed,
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
    state: &mut DeviceState,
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
                match config_id {
                    0x04 => state.double_connection = Some(value),
                    0x29 => state.adaptive_sound = Some(value),
                    0x03 => state.auto_answer = Some(value),
                    0x25 => state.adaptive_anc = Some(value),
                    0x3b => state.customized_anc = Some(value),
                    _ => {}
                }
                let _ = event_tx.send(SessionEvent::StateUpdated {
                    state: state.clone(),
                });
                let _ = send(writer, &proto.encode_get_config(config_id).encode());
            }
            SessionCommand::SetEarDetection(enabled) => {
                let _ = send(writer, &proto.encode_set_ear_detection(enabled).encode());
                state.wearing_detection = Some(enabled);
                let _ = event_tx.send(SessionEvent::StateUpdated {
                    state: state.clone(),
                });
            }
            SessionCommand::FindEarbuds { start, target } => {
                // Always send stop before starting a new ring (matches Gadgetbridge).
                let _ = send(writer, &proto.encode_find_earbuds(false, 3).encode());
                if start {
                    let _ = send(writer, &proto.encode_find_earbuds(true, target).encode());
                }
            }
            SessionCommand::SetStrength { target, mode } => {
                let _ = send(writer, &proto.encode_set_strength(target, mode).encode());
                match target {
                    1 => state.effect_strength_anc = Some(mode),
                    2 => state.effect_strength_transparency = Some(mode),
                    _ => {}
                }
                let _ = event_tx.send(SessionEvent::StateUpdated {
                    state: state.clone(),
                });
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
                // Optimistically update and broadcast so main window + flyout stay in sync instantly.
                state.anc_mode = Some(mode as u8);
                let _ = event_tx.send(SessionEvent::StateUpdated {
                    state: state.clone(),
                });
            }
            SessionCommand::SetEqPreset(preset) => {
                let _ = send(writer, &proto.encode_eq_preset(preset).encode());
                state.eq_preset = Some(preset);
                let _ = event_tx.send(SessionEvent::StateUpdated {
                    state: state.clone(),
                });
                std::thread::sleep(Duration::from_millis(50));
                let _ = send(writer, &proto.encode_get_config(0x07).encode());
            }
            SessionCommand::SetEqCurve(bands) => {
                let _ = send(writer, &proto.encode_eq_curve(&bands).encode());
                state.eq_preset = Some(10);
                let _ = event_tx.send(SessionEvent::StateUpdated {
                    state: state.clone(),
                });
                std::thread::sleep(Duration::from_millis(50));
                let _ = send(writer, &proto.encode_get_config(0x07).encode());
            }
        }
    }
    true
}

fn hex_short(bytes: &[u8]) -> String {
    bytes
        .iter()
        .take(32)
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

fn process_message(
    msg: Message,
    proto: &mut Protocol,
    state: &mut DeviceState,
    writer: &DataWriter,
    event_tx: &Sender<SessionEvent>,
    phone_authed: &mut bool,
    buds_authed: &mut bool,
) -> Result<()> {
    crate::logger::log(
        "proto",
        format!(
            "rx type=0x{:02X} op=0x{:02X} seq={} len={} data=[{}]",
            msg.msg_type.code(),
            msg.opcode_raw,
            msg.sequence,
            msg.payload.len(),
            hex_short(&msg.payload)
        ),
    );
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
                }
            }
        }
        Opcode::AuthConfirm => {
            if msg.msg_type == MessageType::Response {
                // Buds accepted our AUTH_CONFIRM.
                *phone_authed = true;
            } else {
                // Buds sent EARBUDS_REQUEST AUTH_CONFIRM -> check result byte (0x00 = pass).
                let status = msg.payload.get(1).copied().unwrap_or(0);
                send(
                    writer,
                    &proto.encode_auth_confirm_response(msg.sequence).encode(),
                )?;
                if status != 0 {
                    crate::logger::log(
                        "proto",
                        format!("Earbuds rejected auth confirm with status=0x{status:02X}"),
                    );
                    return Err(Error::new(
                        HRESULT(-5),
                        format!("earbuds rejected authentication (status=0x{status:02X})"),
                    ));
                }
                *buds_authed = true;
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
            if msg.msg_type.expects_ack() {
                let seq = msg.sequence;
                let _ = send(writer, &proto.encode_status_ack(seq).encode());
            }
            let _ = event_tx.send(SessionEvent::StateUpdated { state: state.clone() });
        }
        Opcode::GetConfig => {
            Protocol::decode_config(&msg.payload, state);
            let _ = event_tx.send(SessionEvent::StateUpdated { state: state.clone() });
        }
        Opcode::NotifyConfig => {
            Protocol::decode_notify_config(&msg.payload, state);
            if msg.msg_type.expects_ack() {
                let seq = msg.sequence;
                let _ = send(writer, &proto.encode_notify_config_ack(seq).encode());
            }
            let _ = event_tx.send(SessionEvent::StateUpdated { state: state.clone() });
        }
        _ => {}
    }
    Ok(())
}

fn send(writer: &DataWriter, bytes: &[u8]) -> Result<()> {
    writer.WriteBytes(bytes)?;
    wait_op(writer.StoreAsync()?, DEFAULT_TIMEOUT)?;
    Ok(())
}
