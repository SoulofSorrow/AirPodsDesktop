//! Reads the settings of the Qt version, so that updating keeps the bound device.

use std::collections::HashMap;

use winreg::enums::{RegType, HKEY_CURRENT_USER};
use winreg::RegKey;

/// `QSettings(Registry64Format, UserScope, "AirPodsDesktop", "AirPodsDesktop")`.
const KEY: &str = r"Software\AirPodsDesktop\AirPodsDesktop";

/// The values as text, or `None` when the Qt version never ran.
#[must_use]
pub fn read() -> Option<HashMap<String, String>> {
    let key = RegKey::predef(HKEY_CURRENT_USER).open_subkey(KEY).ok()?;
    let mut values = HashMap::new();
    for entry in key.enum_values() {
        let Ok((name, value)) = entry else { continue };
        let text = match value.vtype {
            RegType::REG_DWORD => key.get_value::<u32, _>(&name).ok().map(|number| number.to_string()),
            RegType::REG_QWORD => key.get_value::<u64, _>(&name).ok().map(|number| number.to_string()),
            RegType::REG_SZ | RegType::REG_EXPAND_SZ => key.get_value::<String, _>(&name).ok(),
            _ => None,
        };
        if let Some(text) = text {
            values.insert(name, text);
        }
    }
    values.contains_key("abi_version").then_some(values)
}
