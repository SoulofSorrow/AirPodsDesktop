//! Receives Bluetooth LE advertisements that carry Apple manufacturer data.

use std::sync::Arc;

use apd_core::protocol::APPLE_COMPANY_ID;
use apd_core::RawAdvertisement;
use windows::core::Ref;
use windows::Devices::Bluetooth::Advertisement::{
    BluetoothLEAdvertisementReceivedEventArgs, BluetoothLEAdvertisementWatcher, BluetoothLEAdvertisementWatcherStatus,
    BluetoothLEAdvertisementWatcherStoppedEventArgs,
};
use windows::Devices::Bluetooth::BluetoothError;
use windows::Foundation::TypedEventHandler;
use windows::Storage::Streams::{DataReader, IBuffer};

use crate::Result;

type ReceivedCallback = dyn Fn(RawAdvertisement) + Send + Sync;
type StoppedCallback = dyn Fn(Option<String>) + Send + Sync;

/// Wraps `BluetoothLEAdvertisementWatcher`. The handlers own their callbacks, so a late event
/// after drop never touches freed memory.
pub struct AdvertisementWatcher {
    watcher: BluetoothLEAdvertisementWatcher,
    received_token: i64,
    stopped_token: i64,
}

fn read_buffer(buffer: &IBuffer) -> Result<Vec<u8>> {
    let reader = DataReader::FromBuffer(buffer)?;
    let mut bytes = vec![0u8; buffer.Length()? as usize];
    reader.ReadBytes(&mut bytes)?;
    Ok(bytes)
}

fn to_raw(args: &BluetoothLEAdvertisementReceivedEventArgs) -> Result<Option<RawAdvertisement>> {
    for data in args.Advertisement()?.ManufacturerData()? {
        if data.CompanyId()? == APPLE_COMPANY_ID {
            return Ok(Some(RawAdvertisement {
                address: args.BluetoothAddress()?,
                rssi: args.RawSignalStrengthInDBm()?,
                apple_data: read_buffer(&data.Data()?)?,
            }));
        }
    }
    Ok(None)
}

fn error_name(error: BluetoothError) -> String {
    match error {
        BluetoothError::RadioNotAvailable => "RadioNotAvailable".into(),
        BluetoothError::ResourceInUse => "ResourceInUse".into(),
        BluetoothError::DeviceNotConnected => "DeviceNotConnected".into(),
        BluetoothError::OtherError => "OtherError".into(),
        BluetoothError::DisabledByPolicy => "DisabledByPolicy".into(),
        BluetoothError::NotSupported => "NotSupported".into(),
        BluetoothError::DisabledByUser => "DisabledByUser".into(),
        BluetoothError::ConsentRequired => "ConsentRequired".into(),
        BluetoothError::TransportNotSupported => "TransportNotSupported".into(),
        other => format!("Unknown error ({})", other.0),
    }
}

impl AdvertisementWatcher {
    /// `on_stopped` receives an error description, or `None` when the watcher was stopped on
    /// purpose.
    pub fn new(
        on_received: impl Fn(RawAdvertisement) + Send + Sync + 'static,
        on_stopped: impl Fn(Option<String>) + Send + Sync + 'static,
    ) -> Result<Self> {
        let watcher = BluetoothLEAdvertisementWatcher::new()?;
        let on_received: Arc<ReceivedCallback> = Arc::new(on_received);
        let on_stopped: Arc<StoppedCallback> = Arc::new(on_stopped);

        let received_token = watcher.Received(&TypedEventHandler::new(
            move |_: Ref<BluetoothLEAdvertisementWatcher>, args: Ref<BluetoothLEAdvertisementReceivedEventArgs>| {
                let args = args.ok()?;
                match to_raw(args) {
                    Ok(Some(raw)) => on_received(raw),
                    Ok(None) => {}
                    Err(error) => log::debug!("Unreadable advertisement: {error}"),
                }
                Ok(())
            },
        ))?;

        let stopped_token = watcher.Stopped(&TypedEventHandler::new(
            move |sender: Ref<BluetoothLEAdvertisementWatcher>,
                  args: Ref<BluetoothLEAdvertisementWatcherStoppedEventArgs>| {
                let aborted = sender
                    .ok()
                    .ok()
                    .and_then(|sender| sender.Status().ok())
                    .is_some_and(|status| status == BluetoothLEAdvertisementWatcherStatus::Aborted);
                let error = args.ok()?.Error()?;
                let reason = if aborted {
                    Some("Aborted".to_owned())
                } else if error == BluetoothError::Success {
                    None
                } else {
                    Some(error_name(error))
                };
                on_stopped(reason);
                Ok(())
            },
        ))?;

        Ok(Self { watcher, received_token, stopped_token })
    }

    pub fn start(&self) -> Result<()> {
        self.watcher.Start()?;
        Ok(())
    }

    pub fn stop(&self) -> Result<()> {
        self.watcher.Stop()?;
        Ok(())
    }
}

impl Drop for AdvertisementWatcher {
    fn drop(&mut self) {
        let _ = self.watcher.RemoveReceived(self.received_token);
        let _ = self.watcher.RemoveStopped(self.stopped_token);
        if let Err(error) = self.watcher.Stop() {
            log::debug!("Stopping the advertisement watcher failed: {error}");
        }
    }
}
