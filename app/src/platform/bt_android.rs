//! Android Bluetooth LE: the native half of `BtBridge.java` (adapted from Twang Thang, MIT).
//!
//! Java owns the radio and every blocking call; Rust posts to it, and Java calls back through four native
//! methods registered with `RegisterNatives`. The native callbacks never block. Each link has one Rust thread
//! that hands outgoing packets to `BtBridge.send`.

use super::android::with_env;
use super::bt::{
    advert, device_of, packet_queue, read_advert, Dial, PacketRx, PacketTx, Radio, RadioState,
    Rejoin,
};
use crate::net_glue::Connector;
use jni::objects::{GlobalRef, JByteArray, JClass, JObject, JString, JValue, JValueOwned};
use jni::sys::{jint, jlong};
use jni::{JNIEnv, JavaVM, NativeMethod};
use sev_net::link::{Link, Listener};
use sev_net::{Guest, Room};
use std::collections::HashMap;
use std::sync::mpsc::{sync_channel, Receiver, SyncSender, TryRecvError};
use std::sync::{LazyLock, Mutex, MutexGuard};
use std::time::{Duration, Instant};

const HOST_QUEUE: usize = 16;
const MAX_FRAME: usize = 2048;
const SEEN_TTL: Duration = Duration::from_secs(10);
const SEEN_MAX: usize = 32;
/// `state` is two JNI calls: re-read at most this often.
const STATE_TTL: Duration = Duration::from_millis(500);

struct Seen {
    psm: u16,
    /// The host's room number, the same after its address changes.
    number: u16,
    room: Room,
    rssi: i32,
    at: Instant,
}

const BRIDGE: &str = "org.decented.severending.BtBridge";
/// Native-chosen link ids (our connects) start here; Java numbers accepted
/// links from 1, so the two never collide.
const NATIVE_LINK_BASE: i64 = 1 << 40;
/// `state()` is two JNI calls: re-read at most this often.
/// After a failed BtBridge lookup, don't retry (and log) every frame.
const BRIDGE_RETRY: Duration = Duration::from_secs(5);

// BtBridge constants.
const PERM_UNKNOWN: i32 = 0;
const PERM_GRANTED: i32 = 1;
const ADAPTER_UNSUPPORTED: i32 = 0;
const ADAPTER_ON: i32 = 2;
// BtBridge.advertiseStatus() / scanStatus() codes of its own.
const ADVERT_NO_ADVERTISER: i32 = -100;
const ADVERT_LISTEN_FAILED: i32 = -101;
/// Was advertising and stopped, as when Bluetooth is switched off. Java starts again by itself.
const ADVERT_LOST: i32 = -102;
const SCAN_LOCATION_OFF: i32 = -200;
const SCAN_NO_SCANNER: i32 = -201;

struct Registry {
    bridge: Option<GlobalRef>,
    /// The JVM, kept from the first bridge lookup: send pumps attach with it
    /// even after android-activity has released `ndk_context` (teardown).
    vm: Option<JavaVM>,
    bridge_failed: Option<Instant>,
    /// Packets from Java, by link id.
    links: HashMap<i64, PacketTx>,
    /// Where accepted links go while hosting.
    host: Option<SyncSender<Box<dyn Link>>>,
    seen: HashMap<String, Seen>,
    next_link: i64,
}

static REG: LazyLock<Mutex<Registry>> = LazyLock::new(|| {
    Mutex::new(Registry {
        bridge: None,
        vm: None,
        bridge_failed: None,
        links: HashMap::new(),
        host: None,
        seen: HashMap::new(),
        next_link: NATIVE_LINK_BASE,
    })
});

fn reg() -> MutexGuard<'static, Registry> {
    REG.lock().unwrap_or_else(|e| e.into_inner())
}

/// The JVM saved by [`bridge`].
fn stored_vm() -> Option<JavaVM> {
    let ptr = reg().vm.as_ref()?.get_java_vm_pointer();
    // SAFETY: the process JavaVM, which lives as long as the process.
    unsafe { JavaVM::from_raw(ptr) }.ok()
}

fn vm() -> Option<JavaVM> {
    let ctx = std::panic::catch_unwind(ndk_context::android_context).ok()?;
    if ctx.vm().is_null() {
        return None;
    }
    // SAFETY: the pointer is the process JavaVM, set up by android-activity.
    unsafe { JavaVM::from_raw(ctx.vm().cast()) }.ok()
}

/// The natives BtBridge declares; names and signatures must match the Java
/// (`tools/build-apk.sh` checks them against the dex and the .so). The
/// descriptors must also match the `extern "system"` fns' arguments below
/// (not checked by the build): (J, JString), (J, JByteArray), (J),
/// (JString, JByteArray, jint).
fn natives() -> Vec<NativeMethod> {
    let m = |name: &str, sig: &str, f: *mut std::ffi::c_void| NativeMethod {
        name: name.into(),
        sig: sig.into(),
        fn_ptr: f,
    };
    vec![
        m(
            "onLinkOpened",
            "(JLjava/lang/String;)V",
            Java_org_decented_severending_BtBridge_onLinkOpened as *mut _,
        ),
        m(
            "onLinkPacket",
            "(J[B)V",
            Java_org_decented_severending_BtBridge_onLinkPacket as *mut _,
        ),
        m(
            "onLinkClosed",
            "(J)V",
            Java_org_decented_severending_BtBridge_onLinkClosed as *mut _,
        ),
        m(
            "onScanResult",
            "(Ljava/lang/String;[BI)V",
            Java_org_decented_severending_BtBridge_onScanResult as *mut _,
        ),
    ]
}

/// BtBridge's class, loaded through the app's class loader with its natives
/// registered (once per process).
fn bridge() -> Option<GlobalRef> {
    {
        let r = reg();
        if let Some(b) = &r.bridge {
            return Some(b.clone());
        }
        if r.bridge_failed.is_some_and(|t| t.elapsed() < BRIDGE_RETRY) {
            return None;
        }
    }
    let found = with_env("bt: load BtBridge", |env| {
        let ctx = std::panic::catch_unwind(ndk_context::android_context)
            .map_err(|_| jni::errors::Error::NullPtr("android context"))?;
        if ctx.context().is_null() {
            return Err(jni::errors::Error::NullPtr("android context"));
        }
        // SAFETY: the context android-activity registered with ndk_context
        // (with NativeActivity, the Activity's global reference). Only its
        // class loader is used, and the class is cached once found. Not
        // owned: never deleted.
        let ctx_obj = unsafe { JObject::from_raw(ctx.context().cast()) };
        let loader = env
            .call_method(&ctx_obj, "getClassLoader", "()Ljava/lang/ClassLoader;", &[])?
            .l()?;
        let name = env.new_string(BRIDGE)?;
        let cls = env
            .call_method(
                &loader,
                "loadClass",
                "(Ljava/lang/String;)Ljava/lang/Class;",
                &[JValue::Object(&name)],
            )?
            .l()?;
        let cls = JClass::from(cls);
        env.register_native_methods(&cls, &natives())?;
        Ok((env.new_global_ref(&cls)?, env.get_java_vm()?))
    });
    let mut r = reg();
    match found {
        Some((b, vm)) => {
            log::info!("bt: BtBridge ready, natives registered");
            r.bridge = Some(b.clone());
            r.vm = Some(vm);
            Some(b)
        }
        None => {
            log::warn!("bt: BtBridge unavailable");
            r.bridge_failed = Some(Instant::now());
            None
        }
    }
}

/// A primitive result of a BtBridge call.
#[derive(Clone, Copy)]
enum Prim {
    Int(i32),
    Void,
}

/// `BtBridge.<name><sig>(args)` on this thread; `None` on any failure (logged).
fn call(name: &str, sig: &str, args: &[JValue]) -> Option<Prim> {
    let b = bridge()?;
    with_env(name, |env| {
        let cls: &JClass = b.as_obj().into();
        Ok(match env.call_static_method(cls, name, sig, args)? {
            JValueOwned::Int(i) => Prim::Int(i),
            _ => Prim::Void,
        })
    })
}

fn call_int(name: &str) -> Option<i32> {
    match call(name, "()I", &[])? {
        Prim::Int(i) => Some(i),
        _ => None,
    }
}

fn call_void(name: &str) {
    let _ = call(name, "()V", &[]);
}

fn advert_error_text(code: i32) -> String {
    match code {
        -1 => "The Bluetooth advert is too large for this phone.".into(),
        -2 => "Too many Bluetooth adverts are running on this phone.".into(),
        -3 => "Already advertising.".into(),
        -5 | ADVERT_NO_ADVERTISER => {
            "This phone can't host Bluetooth games (no BLE advertising).".into()
        }
        ADVERT_LISTEN_FAILED => {
            "Couldn't start a Bluetooth game. Try switching Bluetooth off and on.".into()
        }
        ADVERT_LOST => "Bluetooth stopped. Switch it on to carry on hosting.".into(),
        c => format!("Bluetooth advertising failed (code {}).", -c),
    }
}

fn scan_error_text(code: i32) -> String {
    match code {
        SCAN_LOCATION_OFF => {
            "Switch Location on to find Bluetooth games (Android 10 and 11 need it).".into()
        }
        SCAN_NO_SCANNER => {
            "Couldn't look for Bluetooth games. Try switching Bluetooth off and on.".into()
        }
        -6 => "Searching too often. Try again in 30 seconds.".into(),
        -2 | -3 => "Bluetooth search failed. Try switching Bluetooth off and on.".into(),
        -4 | -5 => "This phone can't search for Bluetooth games.".into(),
        c => format!("Bluetooth search failed (code {}).", -c),
    }
}

// ─── Send pump (one thread per link) ────────────────────────────────────────

/// Waits on the link's outgoing channel and enqueues each packet in Java.
/// Ends (closing the Java link) when every `tx` is dropped or Java has
/// closed the link.
fn spawn_pump(id: i64, bridge: GlobalRef, out: PacketRx) {
    let spawned = std::thread::Builder::new()
        .name(format!("bt-send-{id}"))
        .spawn(move || {
            let vm = stored_vm().or_else(vm);
            let env = vm.as_ref().map(|vm| vm.attach_current_thread_permanently());
            let mut env = match env {
                Some(Ok(e)) => e,
                other => {
                    log::warn!(
                        "bt: send pump {id}: no JNI env ({:?})",
                        other.map(|r| r.err())
                    );
                    // Can't reach Java to hang up: at least stop routing to this link,
                    // so the next packet from Java closes it (onLinkPacket).
                    reg().links.remove(&id);
                    return;
                }
            };
            let cls: &JClass = bridge.as_obj().into();
            while let Some(pkt) = out.recv() {
                let sent = env.with_local_frame(8, |env| -> jni::errors::Result<bool> {
                    let arr = env.byte_array_from_slice(&pkt)?;
                    env.call_static_method(
                        cls,
                        "send",
                        "(J[B)Z",
                        &[JValue::Long(id), JValue::Object(&arr)],
                    )?
                    .z()
                });
                match sent {
                    Ok(true) => {}
                    Ok(false) => break, // Java closed the link
                    Err(e) => {
                        clear_exception(&mut env);
                        log::warn!("bt: send on link {id} failed: {e}");
                        break;
                    }
                }
            }
            close_link(&mut env, cls, id);
            reg().links.remove(&id);
            // The thread detaches from the JVM as it exits (attach_current_thread_permanently).
        });
    if let Err(e) = spawned {
        log::warn!("bt: couldn't start the send pump for link {id}: {e}");
    }
}

fn clear_exception(env: &mut JNIEnv) {
    if env.exception_check().unwrap_or(false) {
        let _ = env.exception_describe();
        let _ = env.exception_clear();
    }
}

/// `BtBridge.close(id)` with an env we already hold (idempotent in Java).
fn close_link(env: &mut JNIEnv, cls: &JClass, id: jlong) {
    if env
        .call_static_method(cls, "close", "(J)V", &[JValue::Long(id)])
        .is_err()
    {
        clear_exception(env);
    }
}

/// One Bluetooth packet link. Dropping it ends its send pump, which closes the Java link.
struct BtLink {
    out: PacketTx,
    inbox: PacketRx,
    open: bool,
    /// Which phone is at the other end, as far as it is known.
    device: String,
}

impl Link for BtLink {
    fn send(&mut self, packet: &[u8]) {
        if packet.len() <= MAX_FRAME {
            // Gone, or pushed out by newer ones: the session resends what matters.
            self.out.send(packet.to_vec());
        }
    }
    fn recv(&mut self) -> Option<Vec<u8>> {
        match self.inbox.try_recv() {
            Ok(p) => Some(p),
            Err(e) => {
                if e == TryRecvError::Disconnected {
                    self.open = false;
                }
                None
            }
        }
    }
    fn is_open(&self) -> bool {
        self.open
    }
    fn device(&self) -> String {
        self.device.clone()
    }
    fn confirmed(&mut self) {
        // Back over this link: a scan started to find the host is not wanted any more.
        call_void("stopScan");
    }
}

/// A fresh link: (what the session gets, Java to Rust sender, Rust to Java receiver).
fn new_link(device: String) -> (Box<dyn Link>, PacketTx, PacketRx) {
    let (to_rust, inbox) = packet_queue();
    let (out, to_java) = packet_queue();
    (
        Box::new(BtLink {
            out,
            inbox,
            open: true,
            device,
        }),
        to_rust,
        to_java,
    )
}

struct Accept(Receiver<Box<dyn Link>>);

impl Listener for Accept {
    fn accept(&mut self) -> Option<Box<dyn Link>> {
        self.0.try_recv().ok()
    }
}

#[derive(Default)]
pub struct AndroidRadio {
    state: Option<(Instant, RadioState)>,
}

impl AndroidRadio {
    fn read_state() -> RadioState {
        let Some(adapter) = call_int("adapterState") else {
            return RadioState::Unsupported;
        };
        if adapter == ADAPTER_UNSUPPORTED {
            return RadioState::Unsupported;
        }
        match call_int("permissionState").unwrap_or(PERM_UNKNOWN) {
            PERM_GRANTED => {}
            PERM_UNKNOWN => return RadioState::NeedsPermission,
            _ => return RadioState::Denied,
        }
        if adapter == ADAPTER_ON {
            RadioState::Ready
        } else {
            RadioState::Off
        }
    }

    fn connect(device_id: &str, psm: u16) -> Option<Box<dyn Link>> {
        let bridge = bridge()?;
        let (link, to_rust, to_java) = new_link(device_id.to_string());
        // Registered before Java can call back about this id.
        let id = {
            let mut r = reg();
            let id = r.next_link;
            r.next_link += 1;
            r.links.insert(id, to_rust);
            id
        };
        let started = with_env("bt: connect", |env| {
            let cls: &JClass = bridge.as_obj().into();
            let dev = env.new_string(device_id)?;
            env.call_static_method(
                cls,
                "connect",
                "(JLjava/lang/String;IZ)Z",
                &[
                    JValue::Long(id),
                    JValue::Object(&dev),
                    JValue::Int(psm as jint),
                    JValue::Bool(0),
                ],
            )?
            .z()
        })
        .unwrap_or(false);
        if !started {
            reg().links.remove(&id);
            return None;
        }
        spawn_pump(id, bridge, to_java);
        Some(link)
    }
}

impl Radio for AndroidRadio {
    fn state(&mut self) -> RadioState {
        match self.state {
            Some((at, s)) if at.elapsed() < STATE_TTL => s,
            _ => {
                let s = Self::read_state();
                self.state = Some((Instant::now(), s));
                s
            }
        }
    }
    fn request_permission(&mut self) {
        call_void("requestPermissions");
        self.state = None;
    }
    fn request_enable(&mut self) {
        call_void("requestEnable");
        self.state = None;
    }
    fn open_settings(&mut self) {
        call_void("openSettings");
        self.state = None;
    }
    fn start_host(&mut self, host: &Guest, room: u16) -> Result<Box<dyn Listener>, String> {
        let b = bridge().ok_or_else(|| advert_error_text(ADVERT_LISTEN_FAILED))?;
        let (tx, rx) = sync_channel(HOST_QUEUE);
        // Set before listening: an accept can only follow this.
        reg().host = Some(tx);
        let bytes = advert(host, room);
        let posted = with_env("bt: startHost", |env| {
            let cls: &JClass = b.as_obj().into();
            let arr = env.byte_array_from_slice(&bytes)?;
            env.call_static_method(
                cls,
                "startHost",
                "(Z[B)V",
                &[JValue::Bool(0), JValue::Object(&arr)],
            )?;
            Ok(())
        });
        if posted.is_none() {
            reg().host = None;
            return Err(advert_error_text(ADVERT_LISTEN_FAILED));
        }
        Ok(Box::new(Accept(rx)))
    }
    fn stop_host(&mut self) {
        if reg().host.take().is_some() {
            call_void("stopHost");
        }
    }
    fn host_error(&mut self) -> Option<String> {
        let c = call_int("advertiseStatus")?;
        (c < 0).then(|| advert_error_text(c))
    }
    fn start_scan(&mut self) -> Result<(), String> {
        reg().seen.clear();
        if call("startScan", "()V", &[]).is_none() {
            return Err(scan_error_text(SCAN_NO_SCANNER));
        }
        match call_int("scanStatus") {
            Some(SCAN_LOCATION_OFF) => Err(scan_error_text(SCAN_LOCATION_OFF)),
            _ => Ok(()),
        }
    }
    fn stop_scan(&mut self) {
        if bridge().is_some() {
            call_void("stopScan");
        }
    }
    fn scan_error(&mut self) -> Option<String> {
        let c = call_int("scanStatus")?;
        (c < 0).then(|| scan_error_text(c))
    }
    fn rooms(&mut self) -> Vec<Room> {
        let now = Instant::now();
        let mut r = reg();
        r.seen.retain(|_, s| now.duration_since(s.at) < SEEN_TTL);
        let mut seen: Vec<&Seen> = r.seen.values().collect();
        seen.sort_by(|a, b| b.rssi.cmp(&a.rssi).then_with(|| a.room.id.cmp(&b.room.id)));
        seen.into_iter().map(|s| s.room.clone()).collect()
    }
    fn connector(&mut self, room_id: &str) -> Connector {
        // Kept now: the table of adverts heard forgets them in seconds.
        let known = reg().seen.get(room_id).map(|s| (s.psm, s.number));
        let mut join = known.map(|(psm, number)| (Rejoin::new(room_id.to_string(), psm), number));
        Box::new(move || {
            let (rejoin, number) = join.as_mut()?;
            let found = rejoin.scanning_since().and_then(|since| {
                reg()
                    .seen
                    .iter()
                    .filter(|(_, s)| s.number == *number && s.at >= since)
                    .max_by_key(|(_, s)| s.at)
                    .map(|(address, s)| (address.clone(), s.psm))
            });
            match rejoin.next(Instant::now(), found) {
                Dial::Wait => None,
                Dial::Scan => {
                    call_void("startScan");
                    None
                }
                // Connecting stops the scan.
                Dial::Connect(address, psm) => AndroidRadio::connect(&address, psm),
            }
        })
    }
}

// ─── Native methods (called by BtBridge on Java threads) ────────────────────

/// Runs a native callback body, never letting a panic unwind into the JVM.
fn guard(what: &str, f: impl FnOnce()) {
    if std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).is_err() {
        log::error!("bt: {what} panicked");
    }
}

/// `static native void onLinkOpened(long linkId, String label)`.
#[no_mangle]
pub extern "system" fn Java_org_decented_severending_BtBridge_onLinkOpened(
    mut env: JNIEnv,
    cls: JClass,
    id: jlong,
    label: JString,
) {
    guard("onLinkOpened", || {
        let label: String = match env.get_string(&label) {
            Ok(s) => s.into(),
            Err(_) => {
                clear_exception(&mut env);
                "BLE".into()
            }
        };
        let host = {
            let r = reg();
            if r.links.contains_key(&id) {
                log::info!("bt: link {id} open ({label})");
                return; // our own connect
            }
            if id >= NATIVE_LINK_BASE {
                // Our own connect, already closed (Rust dropped it or Java
                // reported the close first): never mistake it for a joiner.
                None
            } else {
                r.host.clone()
            }
        };
        // An accepted joiner.
        let Some(host) = host else {
            log::info!("bt: link {id} opened while not hosting (or already closed): closing");
            close_link(&mut env, &cls, id);
            return;
        };
        let bridge = match env.new_global_ref(&cls) {
            Ok(b) => b,
            Err(_) => {
                clear_exception(&mut env);
                close_link(&mut env, &cls, id);
                return;
            }
        };
        let (link, to_rust, to_java) = new_link(device_of(&label));
        reg().links.insert(id, to_rust);
        match host.try_send(link) {
            Ok(()) => {
                log::info!("bt: joiner link {id} open ({label})");
                spawn_pump(id, bridge, to_java);
            }
            Err(e) => {
                log::warn!("bt: joiner link {id} refused: {e}");
                reg().links.remove(&id);
                close_link(&mut env, &cls, id);
            }
        }
    });
}

/// `static native void onLinkPacket(long linkId, byte[] data)`.
#[no_mangle]
pub extern "system" fn Java_org_decented_severending_BtBridge_onLinkPacket(
    mut env: JNIEnv,
    cls: JClass,
    id: jlong,
    data: JByteArray,
) {
    guard("onLinkPacket", || {
        let bytes = match env.convert_byte_array(&data) {
            Ok(b) => b,
            Err(_) => {
                clear_exception(&mut env);
                return;
            }
        };
        // Nobody routes this link any more (it was registered before Java could
        // read from it, so it was removed): hang up. A link that Rust has merely
        // dropped is left to its send pump, which closes it once the goodbye it
        // still holds has been handed to Java.
        let unrouted = reg().links.get(&id).map(|s| s.send(bytes)).is_none();
        if unrouted {
            close_link(&mut env, &cls, id);
        }
    });
}

/// `static native void onLinkClosed(long linkId)`.
#[no_mangle]
pub extern "system" fn Java_org_decented_severending_BtBridge_onLinkClosed(
    _env: JNIEnv,
    _cls: JClass,
    id: jlong,
) {
    guard("onLinkClosed", || {
        if reg().links.remove(&id).is_some() {
            log::info!("bt: link {id} closed");
        }
    });
}

/// `static native void onScanResult(String deviceId, byte[] serviceData, int rssi)`.
#[no_mangle]
pub extern "system" fn Java_org_decented_severending_BtBridge_onScanResult(
    mut env: JNIEnv,
    _cls: JClass,
    device: JString,
    data: JByteArray,
    rssi: jint,
) {
    guard("onScanResult", || {
        let device_id: String = match env.get_string(&device) {
            Ok(s) => s.into(),
            Err(_) => {
                clear_exception(&mut env);
                return;
            }
        };
        let bytes = match env.convert_byte_array(&data) {
            Ok(b) => b,
            Err(_) => {
                clear_exception(&mut env);
                return;
            }
        };
        let Some((psm, number, room)) = read_advert(&bytes, &device_id) else {
            return;
        };
        let mut r = reg();
        let now = Instant::now();
        r.seen.retain(|_, s| now.duration_since(s.at) < SEEN_TTL);
        // Any radio in range can advertise: the table is bounded.
        if r.seen.len() < SEEN_MAX || r.seen.contains_key(&device_id) {
            if r.seen
                .insert(
                    device_id,
                    Seen {
                        psm,
                        number,
                        room,
                        rssi,
                        at: now,
                    },
                )
                .is_none()
            {
                log::info!("bt: found a room (psm {psm}, rssi {rssi})");
            }
        }
    });
}
