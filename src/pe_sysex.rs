//! PE (Property Exchange) SysEx message handling.
//!
//! Extracted from the USB IRQ handler to keep interrupt context thin.
//! The firmware calls these functions and dispatches the results.

use crate::persist::PersistCommand;
use defmt::debug;
use heapless::Vec;
use midi_controller::config;
use midi_controller::property_exchange;

/// Result of handling a PE Set Property message.
pub struct SetResult {
    /// Persist command to execute (save preset, system command, etc.)
    pub command: Option<PersistCommand>,
    /// ACK reply SysEx to send back via USB.
    pub reply: Vec<u8, 256>,
}

/// Check that a Set Property request addresses a writable resource and that its
/// decoded body fits into `MAX_PRESET_SIZE`.
fn validate(resource: u8, body: &[u8]) -> property_exchange::PeStatus {
    let is_preset = usize::from(resource) < config::MAX_PRESETS;
    let is_system = matches!(
        resource,
        config::GLOBAL_CONFIG_RESOURCE | config::SYSTEM_COMMAND_RESOURCE
    );
    if !is_preset && !is_system {
        return property_exchange::PeStatus::NotFound;
    }
    // Mcoded7: every group of up to 7 data bytes is preceded by one high-bits byte
    let decoded_len = body.len() - body.len().div_ceil(8);
    if decoded_len > crate::MAX_PRESET_SIZE {
        return property_exchange::PeStatus::FormatError;
    }
    property_exchange::PeStatus::Ok
}

/// Handle a PE Set Property SysEx message.
/// Returns None if the message is not a valid Set Property.
/// Rejected requests get an error reply and no command.
pub fn handle_set(sysex: &[u8]) -> Option<SetResult> {
    if !property_exchange::is_set_property(sysex) {
        return None;
    }

    let data = property_exchange::extract_set_property(sysex)?;

    let status = validate(data.resource, data.body);
    if status != property_exchange::PeStatus::Ok {
        return Some(SetResult {
            command: None,
            reply: set_reply(sysex, status),
        });
    }

    let mut decoded = [0u8; crate::MAX_PRESET_SIZE];
    let dec_len = property_exchange::decode_mcoded7(data.body, &mut decoded);

    let command = if data.resource == config::SYSTEM_COMMAND_RESOURCE {
        // System command (reboot, bootloader, factory reset)
        if dec_len > 0 {
            config::SystemCommand::from_byte(decoded[0]).map(|cmd| {
                debug!("PE System command: {}", cmd as u8);
                match cmd {
                    config::SystemCommand::Reboot => PersistCommand::Reboot,
                    config::SystemCommand::Bootloader => PersistCommand::Bootloader,
                    config::SystemCommand::FactoryReset => PersistCommand::EraseAll,
                }
            })
        } else {
            None
        }
    } else if data.resource == config::GLOBAL_CONFIG_RESOURCE {
        debug!("PE Set GlobalConfig body len={}", dec_len);
        Vec::from_slice(&decoded[..dec_len])
            .ok()
            .map(|blob| PersistCommand::SavePreset(config::GLOBAL_CONFIG_RESOURCE, blob))
    } else {
        debug!(
            "PE Set Property preset={} body len={}",
            data.resource,
            data.body.len()
        );
        Vec::from_slice(&decoded[..dec_len])
            .ok()
            .map(|blob| PersistCommand::SavePreset(data.resource, blob))
    };

    Some(SetResult {
        command,
        reply: set_reply(sysex, property_exchange::PeStatus::Ok),
    })
}

/// Build the reply SysEx for a Set Property request.
fn set_reply(sysex: &[u8], status: property_exchange::PeStatus) -> Vec<u8, 256> {
    let reply_data = property_exchange::build_set_reply(
        [0x01, 0x02, 0x03, 0x04],
        property_exchange::source_muid(sysex),
        property_exchange::request_id(sysex),
        status,
    );
    let mut reply = Vec::new();
    reply.extend_from_slice(&reply_data).ok();
    reply
}
