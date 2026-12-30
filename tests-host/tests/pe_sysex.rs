// Host-side tests for src/pe_sysex.rs

/// Match the firmware's MAX_PRESET_SIZE constant.
pub const MAX_PRESET_SIZE: usize = 256;

#[path = "../../src/persist.rs"]
mod persist;

#[path = "../../src/pe_sysex.rs"]
mod pe_sysex;

use midi_controller::config::{
    DEVICE_INFO_RESOURCE, GLOBAL_CONFIG_RESOURCE, MAX_PRESETS, SYSTEM_COMMAND_RESOURCE,
};
use midi_controller::property_exchange::{self, PeStatus};
use pe_sysex::handle_set;
use persist::PersistCommand;

const SRC_MUID: [u8; 4] = [0x10, 0x20, 0x30, 0x40];
const DST_MUID: [u8; 4] = [0x01, 0x02, 0x03, 0x04];

#[test]
fn handle_set_reboot_command() {
    let body = [0x01u8]; // SystemCommand::Reboot
    let msg = property_exchange::build_set_inquiry(
        SRC_MUID,
        DST_MUID,
        0x01,
        SYSTEM_COMMAND_RESOURCE,
        &body,
    );
    let result = handle_set(&msg).expect("should parse valid set property");
    assert!(
        matches!(result.command, Some(PersistCommand::Reboot)),
        "expected Reboot, got {:?}",
        result.command
    );
}

#[test]
fn handle_set_bootloader_command() {
    let body = [0x02u8]; // SystemCommand::Bootloader
    let msg = property_exchange::build_set_inquiry(
        SRC_MUID,
        DST_MUID,
        0x01,
        SYSTEM_COMMAND_RESOURCE,
        &body,
    );
    let result = handle_set(&msg).expect("should parse valid set property");
    assert!(
        matches!(result.command, Some(PersistCommand::Bootloader)),
        "expected Bootloader, got {:?}",
        result.command
    );
}

#[test]
fn handle_set_factory_reset_command() {
    let body = [0x03u8]; // SystemCommand::FactoryReset
    let msg = property_exchange::build_set_inquiry(
        SRC_MUID,
        DST_MUID,
        0x01,
        SYSTEM_COMMAND_RESOURCE,
        &body,
    );
    let result = handle_set(&msg).expect("should parse valid set property");
    assert!(
        matches!(result.command, Some(PersistCommand::EraseAll)),
        "expected EraseAll, got {:?}",
        result.command
    );
}

#[test]
fn handle_set_preset_upload() {
    let preset_data: [u8; 8] = [0x10, 0x20, 0x30, 0x40, 0x50, 0x60, 0x70, 0x80];
    let resource = 0u8;
    let msg =
        property_exchange::build_set_inquiry(SRC_MUID, DST_MUID, 0x01, resource, &preset_data);
    let result = handle_set(&msg).expect("should parse valid set property");
    match result.command {
        Some(PersistCommand::SavePreset(idx, ref blob)) => {
            assert_eq!(idx, 0);
            assert_eq!(blob.as_slice(), &preset_data);
        }
        other => panic!("expected SavePreset(0, ...), got {:?}", other),
    }
}

#[test]
fn handle_set_global_config() {
    let config_data: [u8; 5] = [0xAA, 0xBB, 0xCC, 0xDD, 0xEE];
    let msg = property_exchange::build_set_inquiry(
        SRC_MUID,
        DST_MUID,
        0x01,
        GLOBAL_CONFIG_RESOURCE,
        &config_data,
    );
    let result = handle_set(&msg).expect("should parse valid set property");
    match result.command {
        Some(PersistCommand::SavePreset(idx, ref blob)) => {
            assert_eq!(idx, GLOBAL_CONFIG_RESOURCE);
            assert_eq!(blob.as_slice(), &config_data);
        }
        other => panic!(
            "expected SavePreset(GLOBAL_CONFIG_RESOURCE, ...), got {:?}",
            other
        ),
    }
}

#[test]
fn handle_set_invalid_sysex() {
    let garbage: [u8; 5] = [0x01, 0x02, 0x03, 0x04, 0x05];
    let result = handle_set(&garbage);
    assert!(result.is_none(), "garbage bytes should return None");
}

#[test]
fn handle_set_reply_contains_correct_request_id() {
    let req_id = 0x42u8;
    let body = [0x01u8]; // Reboot command
    let msg = property_exchange::build_set_inquiry(
        SRC_MUID,
        DST_MUID,
        req_id,
        SYSTEM_COMMAND_RESOURCE,
        &body,
    );
    let result = handle_set(&msg).expect("should parse valid set property");
    // request_id is at offset 14 in the reply SysEx
    let reply_req_id = property_exchange::request_id(&result.reply);
    assert_eq!(reply_req_id, req_id, "reply should echo the request_id");
}

/// Send a Set Property with `len` body bytes, return the command and reply status.
fn set(resource: u8, len: usize) -> (Option<PersistCommand>, Option<PeStatus>) {
    let body = vec![0xA5u8; len];
    let msg = property_exchange::build_set_inquiry(SRC_MUID, DST_MUID, 0x01, resource, &body);
    let result = handle_set(&msg).expect("should parse valid set property");
    let status = property_exchange::extract_reply_status(&result.reply);
    (result.command, status)
}

#[test]
fn handle_set_accepts_body_of_max_size() {
    let (command, status) = set(0, MAX_PRESET_SIZE);
    match command {
        Some(PersistCommand::SavePreset(0, blob)) => {
            assert_eq!(blob.as_slice(), [0xA5u8; MAX_PRESET_SIZE]);
        }
        other => panic!("expected SavePreset(0, ...), got {:?}", other),
    }
    assert_eq!(status, Some(PeStatus::Ok));
}

#[test]
fn handle_set_rejects_oversized_body() {
    for resource in [0, GLOBAL_CONFIG_RESOURCE, SYSTEM_COMMAND_RESOURCE] {
        for len in [MAX_PRESET_SIZE + 1, MAX_PRESET_SIZE + 6] {
            let (command, status) = set(resource, len);
            assert!(command.is_none(), "resource {resource}, {len} bytes");
            assert_eq!(status, Some(PeStatus::FormatError));
        }
    }
}

#[test]
fn handle_set_accepts_last_preset() {
    let last = MAX_PRESETS as u8 - 1;
    let (command, status) = set(last, 8);
    assert!(matches!(command, Some(PersistCommand::SavePreset(idx, _)) if idx == last));
    assert_eq!(status, Some(PeStatus::Ok));
}

#[test]
fn handle_set_rejects_unknown_resource() {
    for resource in [MAX_PRESETS as u8, 0x7C, DEVICE_INFO_RESOURCE] {
        let (command, status) = set(resource, 8);
        assert!(command.is_none(), "resource {resource}");
        assert_eq!(status, Some(PeStatus::NotFound));
    }
}
