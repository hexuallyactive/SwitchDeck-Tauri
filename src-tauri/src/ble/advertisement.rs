//! Plug Mini advertisement parsing (port of PlugAdvertisementParser.swift).

use super::constants::{
    COMPANY_ID_LEGACY, COMPANY_ID_NEW, PLUG_MINI_DEVICE_TYPES, PLUG_MINI_MFG_LEN,
};

fn company_ids(data: &[u8]) -> Option<(u16, u16)> {
    if data.len() < 2 {
        return None;
    }
    let b0 = data[0] as u16;
    let b1 = data[1] as u16;
    let le = b0 | (b1 << 8);
    let be = (b0 << 8) | b1;
    Some((le, be))
}

pub fn is_recognized_company_id(data: &[u8]) -> bool {
    let Some((le, be)) = company_ids(data) else {
        return false;
    };
    le == COMPANY_ID_NEW
        || le == COMPANY_ID_LEGACY
        || be == COMPANY_ID_NEW
        || be == COMPANY_ID_LEGACY
}

pub fn normalized_mac(mfg: &[u8]) -> Option<String> {
    if mfg.len() < 8 || !is_recognized_company_id(mfg) {
        return None;
    }
    Some(
        mfg[2..8]
            .iter()
            .map(|b| format!("{b:02X}"))
            .collect::<Vec<_>>()
            .join(":"),
    )
}

pub fn is_plug_mini_service_device_type(service_data: &[u8]) -> bool {
    if service_data.is_empty() {
        return false;
    }
    let device_type = service_data[0] & 0x7F;
    PLUG_MINI_DEVICE_TYPES.contains(&device_type)
}

pub fn looks_like_plug_mini_manufacturer(mfg: &[u8]) -> bool {
    if !is_recognized_company_id(mfg) || mfg.len() < PLUG_MINI_MFG_LEN {
        return false;
    }
    let power = mfg[9];
    power == 0x00 || power == 0x80
}

/// Decide if manufacturer + optional service data look like a Plug Mini.
pub fn is_plug_mini(mfg: Option<&[u8]>, service_data: Option<&[u8]>) -> bool {
    let Some(mfg) = mfg else {
        return false;
    };
    if !is_recognized_company_id(mfg) {
        return false;
    }
    if let Some(sd) = service_data {
        return is_plug_mini_service_device_type(sd);
    }
    looks_like_plug_mini_manufacturer(mfg)
}

pub fn automation_flags(mfg: &[u8]) -> Option<(bool, bool)> {
    if mfg.len() <= 10 || !is_recognized_company_id(mfg) {
        return None;
    }
    let status = mfg[10];
    Some(((status & 0x01) != 0, (status & 0x02) != 0))
}

pub fn load_power(mfg: &[u8]) -> Option<(f64, bool)> {
    if mfg.len() < 14 || !is_recognized_company_id(mfg) {
        return None;
    }
    let b12 = mfg[12] as u16;
    let b13 = mfg[13] as u16;
    let overload = (b12 & 0x80) != 0;
    let raw = ((b12 & 0x7F) << 8) | b13;
    Some((raw as f64 / 10.0, overload))
}

pub fn on_state(mfg: &[u8]) -> Option<bool> {
    if mfg.len() <= 9 {
        return None;
    }
    Some(mfg[9] == 0x80)
}

pub fn normalize_mac_string(mac: &str) -> String {
    let normalized = mac.to_uppercase().replace('-', ":");
    let parts: Vec<&str> = normalized.split(':').collect();
    if parts.len() != 6 {
        return mac.to_uppercase();
    }
    parts
        .iter()
        .map(|p| format!("{:02X}", u8::from_str_radix(p, 16).unwrap_or(0)))
        .collect::<Vec<_>>()
        .join(":")
}

pub fn sanitize_topic_segment(raw: &str) -> String {
    raw.trim()
        .to_lowercase()
        .chars()
        .map(|c| if c == ' ' { '-' } else { c })
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .collect()
}

pub fn sanitize_topic_prefix(raw: &str) -> String {
    raw.trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_plug_mini_mfg() {
        let mut mfg = vec![0x69, 0x09]; // LE 0x0969
        mfg.extend_from_slice(&[0xAA, 0xBB, 0xCC, 0xDD, 0xEE, 0xFF]); // mac
        mfg.push(1); // seq
        mfg.push(0x80); // on
        mfg.push(0x00); // no delay/timer
        mfg.push(40); // wifi rssi
        mfg.push(0x00); // power msb
        mfg.push(0x64); // power lsb -> 10.0 W
        assert!(looks_like_plug_mini_manufacturer(&mfg));
        assert_eq!(normalized_mac(&mfg).as_deref(), Some("AA:BB:CC:DD:EE:FF"));
        assert_eq!(on_state(&mfg), Some(true));
        assert_eq!(automation_flags(&mfg), Some((false, false)));
        let load = load_power(&mfg).unwrap();
        assert!((load.0 - 10.0).abs() < 0.01);
    }

    #[test]
    fn service_type_codes() {
        assert!(is_plug_mini_service_device_type(&[0x67]));
        assert!(is_plug_mini_service_device_type(&[0x6A]));
        assert!(!is_plug_mini_service_device_type(&[0x48])); // Bot
    }

    #[test]
    fn blocks_timer() {
        let mut mfg = vec![0x69, 0x09];
        mfg.extend_from_slice(&[0; 6]);
        mfg.extend_from_slice(&[1, 0x00, 0x02, 0, 0, 0]); // timer bit
        assert_eq!(automation_flags(&mfg), Some((false, true)));
    }
}
