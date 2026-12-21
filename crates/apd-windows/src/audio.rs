//! Audio endpoints of paired Bluetooth devices: listing them, asking the Bluetooth audio driver to
//! reconnect one (Quick Connect), noticing when an endpoint comes up, telling whether other apps
//! play audio, and keeping a silent stream open (low audio latency).
//!
//! Every function blocks and may run on any thread; COM is available through `crate::init`.

use std::collections::{BTreeMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

use apd_core::quick_connect::{normalize_id, AudioDevice};
use windows::core::{implement, Interface, GUID, HSTRING, PCWSTR};
use windows::Devices::Bluetooth::BluetoothDevice;
use windows::Devices::Enumeration::DeviceInformation;
use windows::Foundation::IReference;
use windows::Win32::Devices::FunctionDiscovery::{PKEY_Device_ContainerId, PKEY_Device_FriendlyName};
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{
    eAll, eCapture, eConsole, eRender, AudioSessionStateActive, EDataFlow, ERole, IAudioClient, IAudioRenderClient,
    IAudioSessionControl2, IAudioSessionManager2, IConnector, IDeviceTopology, IMMDevice, IMMDeviceEnumerator,
    IMMNotificationClient, IMMNotificationClient_Impl, IPart, MMDeviceEnumerator, AUDCLNT_BUFFERFLAGS_SILENT,
    AUDCLNT_SHAREMODE_SHARED, DEVICE_STATE, DEVICE_STATEMASK_ALL, DEVICE_STATE_ACTIVE,
};
use windows::Win32::Media::KernelStreaming::{
    IKsControl, KSPROPSETID_BtAudio, KSIDENTIFIER, KSIDENTIFIER_0, KSIDENTIFIER_0_0, KSPROPERTY_ONESHOT_RECONNECT,
    KSPROPERTY_TYPE_GET,
};
use windows::Win32::System::Com::StructuredStorage::{PropVariantToGUID, PropVariantToStringAlloc, PROPVARIANT};
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_ALL, STGM_READ};
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows_collections::IIterable;

use crate::{Error, Result};

const PROPERTY_CONTAINER_ID: &str = "System.Devices.Aep.ContainerId";

/// Ids of the user's hardware are personal; logs keep just enough to correlate lines.
fn mask(id: &str) -> String {
    let tail: String = id.chars().rev().take(4).collect::<Vec<_>>().into_iter().rev().collect();
    format!("***{tail}")
}

fn guid_text(guid: &GUID) -> String {
    format!("{{{guid:?}}}").to_ascii_uppercase()
}

/// `{GUID}` in upper case, the form every id is kept in.
fn canonical(id: &str) -> Option<String> {
    let normalized = normalize_id(id);
    (!normalized.is_empty()).then(|| format!("{{{}}}", normalized.to_ascii_uppercase()))
}

fn enumerator() -> Result<IMMDeviceEnumerator> {
    // SAFETY: plain COM activation of a system class.
    Ok(unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }?)
}

fn read_property(device: &IMMDevice, key: &PROPERTYKEY) -> Result<PROPVARIANT> {
    // SAFETY: the store and the key outlive the call; the value owns its memory.
    unsafe {
        let store = device.OpenPropertyStore(STGM_READ)?;
        Ok(store.GetValue(key)?)
    }
}

fn property_text(value: &PROPVARIANT) -> Option<String> {
    // SAFETY: the conversion allocates a new string, which is freed right after copying.
    unsafe {
        let text = PropVariantToStringAlloc(value).ok()?;
        let result = text.to_string().ok();
        CoTaskMemFree(Some(text.0 as *const _));
        result
    }
}

fn container_id(device: &IMMDevice) -> Option<String> {
    let value = read_property(device, &PKEY_Device_ContainerId).ok()?;
    // SAFETY: reads the variant it was given.
    if let Ok(guid) = unsafe { PropVariantToGUID(&value) } {
        return Some(guid_text(&guid));
    }
    canonical(&property_text(&value)?)
}

fn device_id(device: &IMMDevice) -> Result<String> {
    // SAFETY: the id is a CoTaskMem string owned by us after the call.
    unsafe {
        let raw = device.GetId()?;
        let id = raw.to_string().map_err(|error| Error::Windows(error.into()));
        CoTaskMemFree(Some(raw.0 as *const _));
        id
    }
}

struct Endpoint {
    id: String,
    container_id: String,
    state: DEVICE_STATE,
}

fn endpoints() -> Result<Vec<Endpoint>> {
    let enumerator = enumerator()?;
    // SAFETY: COM calls on interfaces we hold.
    let collection = unsafe { enumerator.EnumAudioEndpoints(eAll, DEVICE_STATE(DEVICE_STATEMASK_ALL)) }?;
    let count = unsafe { collection.GetCount() }?;
    let mut endpoints = Vec::new();
    for index in 0..count {
        let Ok(device) = (unsafe { collection.Item(index) }) else { continue };
        let (Ok(id), Some(container_id), Ok(state)) =
            (device_id(&device), container_id(&device), unsafe { device.GetState() })
        else {
            continue;
        };
        endpoints.push(Endpoint { id, container_id, state });
    }
    Ok(endpoints)
}

fn paired_bluetooth_devices() -> Result<BTreeMap<String, String>> {
    let properties: IIterable<HSTRING> = vec![HSTRING::from(PROPERTY_CONTAINER_ID)].into();
    let selector = BluetoothDevice::GetDeviceSelectorFromPairingState(true)?;
    let collection = DeviceInformation::FindAllAsyncAqsFilterAndAdditionalProperties(&selector, &properties)?.get()?;
    let mut devices = BTreeMap::new();
    for info in collection {
        let value = info.Properties().and_then(|properties| properties.Lookup(&HSTRING::from(PROPERTY_CONTAINER_ID)));
        let Ok(value) = value else { continue };
        let id = value
            .cast::<IReference<GUID>>()
            .and_then(|reference| reference.Value())
            .map(|guid| guid_text(&guid))
            .ok()
            .or_else(|| {
                value
                    .cast::<IReference<HSTRING>>()
                    .and_then(|reference| reference.Value())
                    .ok()
                    .and_then(|text| canonical(&text.to_string()))
            });
        let Some(id) = id else { continue };
        let name = info.Name().map(|name| name.to_string()).unwrap_or_default();
        devices.entry(normalize_id(&id)).or_insert(if name.is_empty() { id } else { name });
    }
    Ok(devices)
}

/// Paired Bluetooth devices that have an audio endpoint, connected when one endpoint is active.
pub fn audio_devices() -> Result<Vec<AudioDevice>> {
    let paired = paired_bluetooth_devices()?;
    let endpoints = endpoints()?;
    let mut devices = Vec::new();
    for (key, name) in paired {
        let mut own = endpoints.iter().filter(|endpoint| normalize_id(&endpoint.container_id) == key).peekable();
        if own.peek().is_none() {
            continue;
        }
        let connected = own.any(|endpoint| endpoint.state == DEVICE_STATE_ACTIVE);
        let Some(id) = canonical(&key) else { continue };
        devices.push(AudioDevice { id, name, connected });
    }
    Ok(devices)
}

/// Sends the one-shot reconnect request of the Bluetooth audio driver to the device behind an
/// endpoint. The driver may take its time to answer.
fn request_endpoint_reconnect(enumerator: &IMMDeviceEnumerator, endpoint_id: &str) -> Result<()> {
    let id = HSTRING::from(endpoint_id);
    // SAFETY: COM calls on interfaces we hold; the property block lives for the whole call.
    unsafe {
        let endpoint = enumerator.GetDevice(PCWSTR(id.as_ptr()))?;
        let topology: IDeviceTopology = endpoint.Activate(CLSCTX_ALL, None)?;
        let connector: IConnector = topology.GetConnector(0)?;
        let connected_to: IConnector = connector.GetConnectedTo()?;
        let part: IPart = connected_to.cast()?;
        let connected_topology = part.GetTopologyObject()?;
        let raw = connected_topology.GetDeviceId()?;
        let filter = enumerator.GetDevice(PCWSTR(raw.0));
        CoTaskMemFree(Some(raw.0 as *const _));
        let control: IKsControl = filter?.Activate(CLSCTX_ALL, None)?;
        let property = KSIDENTIFIER {
            Anonymous: KSIDENTIFIER_0 {
                Anonymous: KSIDENTIFIER_0_0 {
                    Set: KSPROPSETID_BtAudio,
                    Id: KSPROPERTY_ONESHOT_RECONNECT.0 as u32,
                    Flags: KSPROPERTY_TYPE_GET,
                },
            },
        };
        let mut returned = 0u32;
        control.KsProperty(&property, size_of::<KSIDENTIFIER>() as u32, std::ptr::null_mut(), 0, &mut returned)?;
    }
    Ok(())
}

/// What the notification callback compares against: resolved before the request, because the
/// callback must not block or call back into the MMDevice API.
#[derive(Default)]
struct Observation {
    container_id: String,
    endpoint_ids: HashSet<String>,
}

type StateHandler = Box<dyn Fn(String, bool) + Send + Sync>;

#[implement(IMMNotificationClient)]
struct EndpointClient {
    observation: Arc<Mutex<Option<Observation>>>,
    handler: StateHandler,
}

impl IMMNotificationClient_Impl for EndpointClient_Impl {
    fn OnDeviceStateChanged(&self, device_id: &PCWSTR, state: DEVICE_STATE) -> windows::core::Result<()> {
        // SAFETY: Windows passes a valid string for the duration of the call.
        let Ok(id) = (unsafe { device_id.to_string() }) else { return Ok(()) };
        let container = {
            let observation = self.observation.lock().unwrap_or_else(PoisonError::into_inner);
            observation
                .as_ref()
                .filter(|observation| observation.endpoint_ids.contains(&id))
                .map(|observation| observation.container_id.clone())
        };
        if let Some(container) = container {
            (self.handler)(container, state == DEVICE_STATE_ACTIVE);
        }
        Ok(())
    }

    fn OnDeviceAdded(&self, _device_id: &PCWSTR) -> windows::core::Result<()> {
        Ok(())
    }

    fn OnDeviceRemoved(&self, _device_id: &PCWSTR) -> windows::core::Result<()> {
        Ok(())
    }

    fn OnDefaultDeviceChanged(&self, _flow: EDataFlow, _role: ERole, _device_id: &PCWSTR) -> windows::core::Result<()> {
        Ok(())
    }

    fn OnPropertyValueChanged(&self, _device_id: &PCWSTR, _key: &PROPERTYKEY) -> windows::core::Result<()> {
        Ok(())
    }
}

/// Requests reconnects and reports when the requested device's endpoint changes state.
pub struct Reconnector {
    enumerator: IMMDeviceEnumerator,
    client: IMMNotificationClient,
    observation: Arc<Mutex<Option<Observation>>>,
}

// SAFETY: both interfaces are agile (free-threaded MMDevice objects in the MTA).
unsafe impl Send for Reconnector {}
// SAFETY: see above; the observation is behind a mutex.
unsafe impl Sync for Reconnector {}

impl Reconnector {
    /// `on_state` receives the container id and whether an endpoint of it became active. It runs
    /// on a Windows notification thread and must return quickly.
    pub fn new(on_state: impl Fn(String, bool) + Send + Sync + 'static) -> Result<Self> {
        let observation = Arc::new(Mutex::new(None));
        let client: IMMNotificationClient =
            EndpointClient { observation: Arc::clone(&observation), handler: Box::new(on_state) }.into();
        let enumerator = enumerator()?;
        // SAFETY: the client stays registered until `Drop` unregisters it.
        unsafe { enumerator.RegisterEndpointNotificationCallback(&client) }?;
        Ok(Self { enumerator, client, observation })
    }

    fn set_observation(&self, observation: Option<Observation>) {
        *self.observation.lock().unwrap_or_else(PoisonError::into_inner) = observation;
    }

    pub fn stop_observing(&self) {
        self.set_observation(None);
    }

    /// Asks every endpoint of the device to reconnect. True when one accepted.
    pub fn request(&self, container_id: &str) -> Result<bool> {
        let key = normalize_id(container_id);
        let endpoint_ids: HashSet<String> = endpoints()?
            .into_iter()
            .filter(|endpoint| normalize_id(&endpoint.container_id) == key)
            .map(|endpoint| endpoint.id)
            .collect();
        self.set_observation(Some(Observation {
            container_id: canonical(container_id).unwrap_or_default(),
            endpoint_ids: endpoint_ids.clone(),
        }));

        let mut accepted = false;
        for endpoint_id in &endpoint_ids {
            match request_endpoint_reconnect(&self.enumerator, endpoint_id) {
                Ok(()) => accepted = true,
                Err(error) => log::warn!("Reconnect request for endpoint {} failed: {error}", mask(endpoint_id)),
            }
        }
        if !accepted {
            self.stop_observing();
            log::warn!("No endpoint of {} accepted the reconnect request.", mask(container_id));
        }
        Ok(accepted)
    }
}

impl Drop for Reconnector {
    fn drop(&mut self) {
        // SAFETY: unregisters the client registered in `new`.
        if let Err(error) = unsafe { self.enumerator.UnregisterEndpointNotificationCallback(&self.client) } {
            log::warn!("Unregistering the endpoint notifications failed: {error}");
        }
        self.stop_observing();
    }
}

/// Whether an app other than this one has an active audio session on any output. `None` when no
/// output could be read.
pub fn other_apps_playing() -> Option<bool> {
    let enumerator = enumerator().ok()?;
    // SAFETY: COM calls on interfaces we hold.
    unsafe {
        let outputs = enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE).ok()?;
        let count = outputs.GetCount().ok()?;
        let own_process = GetCurrentProcessId();
        let mut readable = count == 0;
        for index in 0..count {
            let Ok(output) = outputs.Item(index) else { continue };
            let Ok(manager) = output.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else { continue };
            let Ok(sessions) = manager.GetSessionEnumerator() else { continue };
            let Ok(session_count) = sessions.GetCount() else { continue };
            readable = true;
            for session_index in 0..session_count {
                let Ok(session) = sessions.GetSession(session_index) else { continue };
                let Ok(details) = session.cast::<IAudioSessionControl2>() else { continue };
                // Our own silent stream is not playback.
                if details.GetProcessId().map_or(true, |process| process == own_process) {
                    continue;
                }
                if session.GetState().is_ok_and(|state| state == AudioSessionStateActive) {
                    return Some(true);
                }
            }
        }
        readable.then_some(false)
    }
}

fn friendly_name(device: &IMMDevice) -> Option<String> {
    property_text(&read_property(device, &PKEY_Device_FriendlyName).ok()?)
}

/// The active output whose name contains `device_name`, e.g. "Headphones (Julian's AirPods
/// Pro)". The default output for an empty name. Never another device's output: keeping the
/// speakers awake instead of the AirPods helps nobody.
fn output_for(enumerator: &IMMDeviceEnumerator, device_name: &str) -> Result<IMMDevice> {
    let wanted = device_name.to_lowercase();
    if wanted.is_empty() {
        // SAFETY: COM call on an interface we hold.
        return Ok(unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eConsole) }?);
    }
    // SAFETY: COM calls on interfaces we hold.
    let outputs = unsafe { enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) }?;
    for index in 0..unsafe { outputs.GetCount() }? {
        let Ok(output) = (unsafe { outputs.Item(index) }) else { continue };
        if friendly_name(&output).is_some_and(|name| name.to_lowercase().contains(&wanted)) {
            return Ok(output);
        }
    }
    Err(Error::NoOutput(device_name.to_owned()))
}

/// A silent shared-mode stream that keeps an output awake. Stops when dropped.
pub struct SilentStream {
    stop: Arc<AtomicBool>,
    alive: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

const BUFFER: i64 = 2_000_000; // 200 ms in 100 ns units
const REFILL: Duration = Duration::from_millis(50);

fn run_silence(device_name: &str, started: &mpsc::Sender<Result<String>>, stop: &AtomicBool) -> Result<()> {
    let enumerator = enumerator()?;
    let output = output_for(&enumerator, device_name)?;
    let name = friendly_name(&output).unwrap_or_default();
    // SAFETY: COM calls on interfaces we hold; the mix format is freed after use; buffers are
    // only touched between GetBuffer and ReleaseBuffer.
    unsafe {
        let client: IAudioClient = output.Activate(CLSCTX_ALL, None)?;
        let format = client.GetMixFormat()?;
        let initialized = client.Initialize(AUDCLNT_SHAREMODE_SHARED, 0, BUFFER, 0, format, None);
        CoTaskMemFree(Some(format as *const _));
        initialized?;
        let render: IAudioRenderClient = client.GetService()?;
        let size = client.GetBufferSize()?;
        client.Start()?;
        let _ = started.send(Ok(name));
        while !stop.load(Ordering::Relaxed) {
            let padding = client.GetCurrentPadding()?;
            let free = size.saturating_sub(padding);
            if free > 0 {
                render.GetBuffer(free)?;
                render.ReleaseBuffer(free, AUDCLNT_BUFFERFLAGS_SILENT.0 as u32)?;
            }
            std::thread::sleep(REFILL);
        }
        client.Stop()?;
    }
    Ok(())
}

impl SilentStream {
    /// Opens the stream on the output named after `device_name`. Returns the output's name.
    pub fn start(device_name: &str) -> Result<(Self, String)> {
        let stop = Arc::new(AtomicBool::new(false));
        let alive = Arc::new(AtomicBool::new(true));
        let (started_sender, started) = mpsc::channel();
        let device_name = device_name.to_owned();
        let thread = {
            let stop = Arc::clone(&stop);
            let alive = Arc::clone(&alive);
            std::thread::Builder::new().name("silent-stream".into()).spawn(move || {
                if let Err(error) = run_silence(&device_name, &started_sender, &stop) {
                    log::warn!("The silent stream stopped: {error}");
                    let _ = started_sender.send(Err(error));
                }
                alive.store(false, Ordering::Relaxed);
            })?
        };
        let stream = Self { stop, alive, thread: Some(thread) };
        match started.recv() {
            Ok(Ok(name)) => Ok((stream, name)),
            Ok(Err(error)) => Err(error),
            Err(_) => Err(Error::Windows(windows::core::Error::from_hresult(windows::Win32::Foundation::E_FAIL))),
        }
    }

    /// False once the output went away, e.g. when the device disconnected.
    #[must_use]
    pub fn is_alive(&self) -> bool {
        self.alive.load(Ordering::Relaxed)
    }
}

impl Drop for SilentStream {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            if thread.join().is_err() {
                log::error!("The silent stream thread panicked.");
            }
        }
    }
}

// --- Default output and microphone ---------------------------------------------------------------

mod policy {
    //! Names as in the Windows headers, like the rest of windows-rs.
    #![allow(non_snake_case)]

    use windows::core::{GUID, HSTRING, PCWSTR};
    use windows::Win32::Foundation::PROPERTYKEY;
    use windows::Win32::Media::Audio::{eCommunications, eConsole, eMultimedia, ERole};
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};

    /// The undocumented interface the Windows sound settings use to change the default device. Stable
    /// since Windows 7; only `SetDefaultEndpoint` is called, the other entries keep the vtable order.
    #[windows_core::interface("f8679f50-850a-41cf-9c72-430f290290c8")]
    pub unsafe trait IPolicyConfig: windows_core::IUnknown {
        fn GetMixFormat(&self, device: PCWSTR, format: *mut *mut std::ffi::c_void) -> windows_core::HRESULT;
        fn GetDeviceFormat(
            &self,
            device: PCWSTR,
            default: i32,
            format: *mut *mut std::ffi::c_void,
        ) -> windows_core::HRESULT;
        fn ResetDeviceFormat(&self, device: PCWSTR) -> windows_core::HRESULT;
        fn SetDeviceFormat(
            &self,
            device: PCWSTR,
            endpoint_format: *mut std::ffi::c_void,
            mix_format: *mut std::ffi::c_void,
        ) -> windows_core::HRESULT;
        fn GetProcessingPeriod(
            &self,
            device: PCWSTR,
            default: i32,
            period: *mut i64,
            minimum: *mut i64,
        ) -> windows_core::HRESULT;
        fn SetProcessingPeriod(&self, device: PCWSTR, period: *mut i64) -> windows_core::HRESULT;
        fn GetShareMode(&self, device: PCWSTR, mode: *mut std::ffi::c_void) -> windows_core::HRESULT;
        fn SetShareMode(&self, device: PCWSTR, mode: *mut std::ffi::c_void) -> windows_core::HRESULT;
        fn GetPropertyValue(
            &self,
            device: PCWSTR,
            key: *const PROPERTYKEY,
            value: *mut std::ffi::c_void,
        ) -> windows_core::HRESULT;
        fn SetPropertyValue(
            &self,
            device: PCWSTR,
            key: *const PROPERTYKEY,
            value: *mut std::ffi::c_void,
        ) -> windows_core::HRESULT;
        fn SetDefaultEndpoint(&self, device: PCWSTR, role: ERole) -> windows_core::HRESULT;
        fn SetEndpointVisibility(&self, device: PCWSTR, visible: i32) -> windows_core::HRESULT;
    }

    const CLSID_POLICY_CONFIG_CLIENT: GUID = GUID::from_u128(0x870a_f99c_171d_4f9e_af0d_e63d_f40c_2bc9);

    pub fn set_default(id: &str) -> windows::core::Result<()> {
        // SAFETY: activation of a system class; the id outlives the calls.
        unsafe {
            let policy: IPolicyConfig = CoCreateInstance(&CLSID_POLICY_CONFIG_CLIENT, None, CLSCTX_ALL)?;
            let id = HSTRING::from(id);
            for role in [eConsole, eMultimedia, eCommunications] {
                policy.SetDefaultEndpoint(PCWSTR(id.as_ptr()), role).ok()?;
            }
        }
        Ok(())
    }
}

/// Id of the current default output.
pub fn default_output() -> Result<String> {
    let enumerator = enumerator()?;
    // SAFETY: COM call on an interface we hold.
    let device = unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eConsole) }?;
    device_id(&device)
}

/// Id of the active output whose name contains `device_name`.
pub fn output_named(device_name: &str) -> Result<String> {
    if device_name.is_empty() {
        return Err(Error::NoOutput(String::new()));
    }
    device_id(&output_for(&enumerator()?, device_name)?)
}

/// Whether the output still exists and is active, e.g. before switching back to it.
#[must_use]
pub fn output_active(id: &str) -> bool {
    let Ok(enumerator) = enumerator() else { return false };
    let id = HSTRING::from(id);
    // SAFETY: COM calls on interfaces we hold; the id outlives the call.
    unsafe { enumerator.GetDevice(PCWSTR(id.as_ptr())).and_then(|device| device.GetState()) }
        .is_ok_and(|state| state == DEVICE_STATE_ACTIVE)
}

/// Makes the output the default for media, games and calls, as the sound settings do.
pub fn set_default_output(id: &str) -> Result<()> {
    Ok(policy::set_default(id)?)
}

/// Mutes or unmutes the active microphone whose name contains `device_name`. Returns whether it
/// was muted before, so the caller only undoes what it did.
pub fn set_microphone_mute(device_name: &str, mute: bool) -> Result<bool> {
    let wanted = device_name.to_lowercase();
    if wanted.is_empty() {
        return Err(Error::NoOutput(String::new()));
    }
    let enumerator = enumerator()?;
    // SAFETY: COM calls on interfaces we hold.
    unsafe {
        let inputs = enumerator.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)?;
        for index in 0..inputs.GetCount()? {
            let Ok(input) = inputs.Item(index) else { continue };
            if !friendly_name(&input).is_some_and(|name| name.to_lowercase().contains(&wanted)) {
                continue;
            }
            let volume: IAudioEndpointVolume = input.Activate(CLSCTX_ALL, None)?;
            let was_muted = volume.GetMute()?.as_bool();
            volume.SetMute(mute, std::ptr::null())?;
            return Ok(was_muted);
        }
    }
    Err(Error::NoOutput(device_name.to_owned()))
}
