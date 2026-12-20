//! Paired classic Bluetooth devices, their identity and their connection.

use std::sync::Arc;

use apd_core::model::Model;
use windows::core::{IInspectable, Interface};
use windows::core::{Ref, HSTRING};
use windows::Devices::Bluetooth::{BluetoothAdapter, BluetoothConnectionStatus, BluetoothDevice};
use windows::Devices::Enumeration::DeviceInformation;
use windows::Devices::Radios::RadioState;
use windows::Foundation::{IReference, TypedEventHandler};
use windows_collections::IIterable;

use crate::Result;

const PROPERTY_VENDOR_ID: &str = "System.DeviceInterface.Bluetooth.VendorId";
const PROPERTY_PRODUCT_ID: &str = "System.DeviceInterface.Bluetooth.ProductId";
/// Apple's Bluetooth SIG vendor id.
const APPLE_VENDOR_ID: u16 = 76;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairedDevice {
    pub address: u64,
    pub name: String,
    pub vendor_id: u16,
    pub product_id: u16,
    pub connected: bool,
}

impl PairedDevice {
    /// Whether this is an AirPods or Beats model the app knows.
    #[must_use]
    pub fn is_supported(&self) -> bool {
        self.vendor_id == APPLE_VENDOR_ID && Model::from_id(self.product_id) != Model::Unknown
    }
}

fn read_u16_property(info: &DeviceInformation, name: &str) -> Option<u16> {
    let value: IInspectable = info.Properties().ok()?.Lookup(&HSTRING::from(name)).ok()?;
    value.cast::<IReference<u16>>().ok()?.Value().ok()
}

fn ids(device: &BluetoothDevice) -> Result<(u16, u16)> {
    let properties: IIterable<HSTRING> =
        vec![HSTRING::from(PROPERTY_VENDOR_ID), HSTRING::from(PROPERTY_PRODUCT_ID)].into();
    let info =
        DeviceInformation::CreateFromIdAsyncAdditionalProperties(&device.DeviceInformation()?.Id()?, &properties)?
            .get()?;
    Ok((
        read_u16_property(&info, PROPERTY_VENDOR_ID).unwrap_or(0),
        read_u16_property(&info, PROPERTY_PRODUCT_ID).unwrap_or(0),
    ))
}

fn describe(device: &BluetoothDevice) -> Result<PairedDevice> {
    let (vendor_id, product_id) = ids(device)?;
    Ok(PairedDevice {
        address: device.BluetoothAddress()?,
        name: device.Name()?.to_string(),
        vendor_id,
        product_id,
        connected: device.ConnectionStatus()? == BluetoothConnectionStatus::Connected,
    })
}

/// Every paired device. `complete` is false when at least one device could not be read.
fn enumerate() -> Result<(Vec<(BluetoothDevice, PairedDevice)>, bool)> {
    let selector = BluetoothDevice::GetDeviceSelectorFromPairingState(true)?;
    let collection = DeviceInformation::FindAllAsyncAqsFilter(&selector)?.get()?;
    let mut devices = Vec::new();
    let mut complete = true;
    for info in collection {
        let device = BluetoothDevice::FromIdAsync(&info.Id()?).and_then(|operation| operation.get());
        match device
            .map_err(crate::Error::from)
            .and_then(|device| describe(&device).map(|description| (device, description)))
        {
            Ok(entry) => devices.push(entry),
            Err(error) => {
                log::warn!("Reading a paired Bluetooth device failed: {error}");
                complete = false;
            }
        }
    }
    Ok((devices, complete))
}

/// The paired AirPods and Beats devices.
pub fn supported_paired_devices() -> Result<Vec<PairedDevice>> {
    let (devices, _) = enumerate()?;
    Ok(devices.into_iter().map(|(_, description)| description).filter(PairedDevice::is_supported).collect())
}

/// Whether the Bluetooth radio is on. Errors and a missing adapter count as off.
#[must_use]
pub fn is_radio_on() -> bool {
    let state = || -> Result<bool> {
        let adapter = BluetoothAdapter::GetDefaultAsync()?.get()?;
        let radio = adapter.GetRadioAsync()?.get()?;
        Ok(radio.State()? == RadioState::On)
    };
    state().unwrap_or_else(|error| {
        log::warn!("Reading the Bluetooth radio state failed: {error}");
        false
    })
}

/// The bound device, which reports connection changes until it is dropped.
pub struct BoundDevice {
    device: BluetoothDevice,
    description: PairedDevice,
    token: Option<i64>,
}

/// Result of looking up the bound device.
pub enum Lookup {
    Found(BoundDevice),
    /// Surely not paired any more: the radio is on and every paired device was read.
    Unpaired,
    /// Maybe only unavailable for a moment, e.g. while the adapter is off. Look again later.
    Unavailable,
}

impl BoundDevice {
    /// Looks up a paired device by its address.
    #[must_use]
    pub fn look_up(address: u64) -> Lookup {
        let (devices, complete) = match enumerate() {
            Ok(result) => result,
            Err(error) => {
                log::warn!("Bluetooth device enumeration failed: {error}");
                return Lookup::Unavailable;
            }
        };
        if let Some((device, description)) = devices.into_iter().find(|(_, description)| description.address == address)
        {
            return Lookup::Found(Self { device, description, token: None });
        }
        if complete && is_radio_on() {
            Lookup::Unpaired
        } else {
            Lookup::Unavailable
        }
    }

    #[must_use]
    pub fn description(&self) -> &PairedDevice {
        &self.description
    }

    pub fn is_connected(&self) -> bool {
        self.device.ConnectionStatus().is_ok_and(|status| status == BluetoothConnectionStatus::Connected)
    }

    /// Calls `callback` with the new state on every connection change.
    pub fn on_connection_changed(&mut self, callback: impl Fn(bool) + Send + Sync + 'static) -> Result<()> {
        let callback = Arc::new(callback);
        let token = self.device.ConnectionStatusChanged(&TypedEventHandler::new(
            move |sender: Ref<BluetoothDevice>, _: Ref<IInspectable>| {
                let connected = sender.ok()?.ConnectionStatus()? == BluetoothConnectionStatus::Connected;
                callback(connected);
                Ok(())
            },
        ))?;
        self.token = Some(token);
        Ok(())
    }
}

impl Drop for BoundDevice {
    fn drop(&mut self) {
        if let Some(token) = self.token.take() {
            let _ = self.device.RemoveConnectionStatusChanged(token);
        }
    }
}
