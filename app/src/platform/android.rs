//! Android through JNI. The only Java is `SeverendingActivity` and the Bluetooth bridge; everything else is a
//! call from here (after Stampede's, MIT).
//!
//! * Every call goes through [`with_env`]: a local-reference frame, Java exceptions cleared, panics caught.
//! * Never call `AndroidApp` methods that take its inner lock for writing from the game thread: winit runs us
//!   inside `poll_events`, which holds it for reading.
//! * Window and view calls run on the Java UI thread; binder-only calls on the calling thread.

use super::bt::Radio;
use super::Platform;
use crate::game::Insets;
use android_activity::AndroidApp;
use jni::objects::{GlobalRef, JObject, JObjectArray, JString, JValue};
use jni::{JNIEnv, JavaVM};
use std::os::fd::AsRawFd;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

const FLAG_KEEP_SCREEN_ON: i32 = 0x80;
const BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE: i32 = 2;
/// Before API 30: layout stable, hide navigation and status, sticky immersive.
const LEGACY_IMMERSIVE: i32 = 0x0100 | 0x0200 | 0x0400 | 0x0002 | 0x0004 | 0x1000;
/// Cutouts move when a landscape phone is flipped, with no new activity: re-read now and then.
const INSETS_POLL: Duration = Duration::from_millis(1000);
const TRANSPORT_WIFI: i32 = 1;
const TRANSPORT_VPN: i32 = 4;
const FLAG_DEBUGGABLE: i32 = 2;

struct Shared {
    app: Option<AndroidApp>,
    insets_px: Option<[i32; 4]>,
    insets_asked: Option<Instant>,
    mm_per_px: Option<f32>,
}

static SHARED: Mutex<Shared> = Mutex::new(Shared {
    app: None,
    insets_px: None,
    insets_asked: None,
    mm_per_px: None,
});

fn shared() -> MutexGuard<'static, Shared> {
    SHARED.lock().unwrap_or_else(|e| e.into_inner())
}

fn app() -> Option<AndroidApp> {
    shared().app.clone()
}

/// Called once from `android_main`.
pub fn init(app: &AndroidApp) {
    shared().app = Some(app.clone());
    let mm = with_env("display metrics", |env| {
        let res = env
            .call_method(
                activity_of(app),
                "getResources",
                "()Landroid/content/res/Resources;",
                &[],
            )?
            .l()?;
        let dm = env
            .call_method(
                &res,
                "getDisplayMetrics",
                "()Landroid/util/DisplayMetrics;",
                &[],
            )?
            .l()?;
        let x = env.get_field(&dm, "xdpi", "F")?.f()?;
        let dpi = env.get_field(&dm, "densityDpi", "I")?.i()? as f32;
        // Some phones report nonsense for xdpi; the density bucket is then the better guess.
        Ok(if x > dpi * 0.7 && x < dpi * 1.4 {
            x
        } else {
            dpi
        })
    });
    shared().mm_per_px = mm.filter(|d| *d > 50.0).map(|d| 25.4 / d);
    crate::net_glue::set_socket_binder(bind_to_wifi);
    on_resume();
}

pub fn mm_per_px() -> Option<f32> {
    shared().mm_per_px
}

/// The window came back: immersive again and fresh insets.
pub fn on_resume() {
    on_resize();
    apply_immersive();
}

pub fn on_resize() {
    shared().insets_asked = None;
    request_insets();
}

/// The cutout, in points at `ppp`.
pub fn insets(ppp: f32) -> Insets {
    let (px, due) = {
        let s = shared();
        (
            s.insets_px,
            s.insets_asked.is_none_or(|t| t.elapsed() >= INSETS_POLL),
        )
    };
    if due {
        request_insets();
    }
    let Some([t, b, l, r]) = px else {
        return Insets::default();
    };
    let k = if ppp > 0.0 { 1.0 / ppp } else { 1.0 };
    Insets {
        left: l as f32 * k,
        top: t as f32 * k,
        right: r as f32 * k,
        bottom: b as f32 * k,
    }
}

pub fn activity_destroyed() -> bool {
    let Some(app) = app() else { return false };
    with_env("isDestroyed", |env| {
        env.call_method(activity_of(&app), "isDestroyed", "()Z", &[])?
            .z()
    })
    .unwrap_or(false)
}

/// Whether this build's manifest says it may be debugged.
fn is_debuggable(env: &mut JNIEnv, activity: &JObject) -> jni::errors::Result<bool> {
    let info = env
        .call_method(
            activity,
            "getApplicationInfo",
            "()Landroid/content/pm/ApplicationInfo;",
            &[],
        )?
        .l()?;
    Ok(env.get_field(&info, "flags", "I")?.i()? & FLAG_DEBUGGABLE != 0)
}

/// The intent's "args" string extra: the command line for tests started through adb. Any app can send an intent, so only a debuggable
/// build listens.
pub fn launch_args() -> String {
    let Some(app) = app() else {
        return String::new();
    };
    with_env("launch args", |env| {
        if !is_debuggable(env, &activity_of(&app))? {
            return Ok(String::new());
        }
        let intent = env
            .call_method(
                activity_of(&app),
                "getIntent",
                "()Landroid/content/Intent;",
                &[],
            )?
            .l()?;
        if intent.is_null() {
            return Ok(String::new());
        }
        let key = env.new_string("args")?;
        let s = env
            .call_method(
                &intent,
                "getStringExtra",
                "(Ljava/lang/String;)Ljava/lang/String;",
                &[JValue::Object(&key)],
            )?
            .l()?;
        if s.is_null() {
            return Ok(String::new());
        }
        let s: String = env.get_string(&JString::from(s))?.into();
        Ok(s)
    })
    .unwrap_or_default()
}

fn vm() -> Option<JavaVM> {
    let ctx = std::panic::catch_unwind(ndk_context::android_context).ok()?;
    if ctx.vm().is_null() {
        return None;
    }
    // SAFETY: the process JavaVM, set up by android-activity.
    unsafe { JavaVM::from_raw(ctx.vm().cast()) }.ok()
}

/// Run `f` with an attached `JNIEnv`. Any failure is logged and gives `None`.
pub(crate) fn with_env<T>(
    what: &str,
    f: impl FnOnce(&mut JNIEnv) -> jni::errors::Result<T>,
) -> Option<T> {
    let run = std::panic::AssertUnwindSafe(|| -> Option<T> {
        let vm = vm()?;
        let mut env = vm
            .attach_current_thread()
            .map_err(|e| log::warn!("android: {what}: {e}"))
            .ok()?;
        match env.with_local_frame(32, |env| f(env)) {
            Ok(v) => Some(v),
            Err(e) => {
                if env.exception_check().unwrap_or(false) {
                    let _ = env.exception_describe();
                    let _ = env.exception_clear();
                }
                log::warn!("android: {what} failed: {e}");
                None
            }
        }
    });
    std::panic::catch_unwind(run).unwrap_or_else(|_| {
        log::error!("android: {what} panicked");
        None
    })
}

/// The application context (system services). Not owned, never deleted.
fn app_context<'a>() -> jni::errors::Result<JObject<'a>> {
    let ctx = std::panic::catch_unwind(ndk_context::android_context)
        .map_err(|_| jni::errors::Error::NullPtr("android context"))?;
    if ctx.context().is_null() {
        return Err(jni::errors::Error::NullPtr("android context"));
    }
    // SAFETY: a global reference held for the life of the process.
    Ok(unsafe { JObject::from_raw(ctx.context().cast()) })
}

fn activity_of<'a>(app: &AndroidApp) -> JObject<'a> {
    // SAFETY: kept alive by android-activity while the AndroidApp exists.
    unsafe { JObject::from_raw(app.activity_as_ptr().cast()) }
}

fn system_service<'a>(env: &mut JNIEnv<'a>, name: &str) -> jni::errors::Result<JObject<'a>> {
    let ctx = app_context()?;
    let n = env.new_string(name)?;
    let svc = env
        .call_method(
            &ctx,
            "getSystemService",
            "(Ljava/lang/String;)Ljava/lang/Object;",
            &[JValue::Object(&n)],
        )?
        .l()?;
    if svc.is_null() {
        return Err(jni::errors::Error::NullPtr("system service"));
    }
    Ok(svc)
}

fn on_ui_thread(
    what: &'static str,
    f: impl FnOnce(&mut JNIEnv, JObject) -> jni::errors::Result<()> + Send + 'static,
) {
    let Some(app) = app() else { return };
    let a = app.clone();
    app.run_on_java_main_thread(Box::new(move || {
        with_env(what, |env| f(env, activity_of(&a)));
    }));
}

fn window<'a>(env: &mut JNIEnv<'a>, activity: &JObject) -> jni::errors::Result<JObject<'a>> {
    env.call_method(activity, "getWindow", "()Landroid/view/Window;", &[])?
        .l()
}

fn apply_immersive() {
    on_ui_thread("immersive mode", |env, act| {
        let window = window(env, &act)?;
        if window.is_null() {
            return Ok(());
        }
        if AndroidApp::sdk_version() >= 30 {
            env.call_method(
                &window,
                "setDecorFitsSystemWindows",
                "(Z)V",
                &[JValue::Bool(0)],
            )?;
            let ctl = env
                .call_method(
                    &window,
                    "getInsetsController",
                    "()Landroid/view/WindowInsetsController;",
                    &[],
                )?
                .l()?;
            if !ctl.is_null() {
                let bars = env
                    .call_static_method("android/view/WindowInsets$Type", "systemBars", "()I", &[])?
                    .i()?;
                env.call_method(
                    &ctl,
                    "setSystemBarsBehavior",
                    "(I)V",
                    &[JValue::Int(BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE)],
                )?;
                env.call_method(&ctl, "hide", "(I)V", &[JValue::Int(bars)])?;
            }
        } else {
            let decor = env
                .call_method(&window, "getDecorView", "()Landroid/view/View;", &[])?
                .l()?;
            if !decor.is_null() {
                env.call_method(
                    &decor,
                    "setSystemUiVisibility",
                    "(I)V",
                    &[JValue::Int(LEGACY_IMMERSIVE)],
                )?;
            }
        }
        Ok(())
    });
}

fn request_insets() {
    shared().insets_asked = Some(Instant::now());
    if AndroidApp::sdk_version() < 28 {
        return;
    }
    on_ui_thread("read insets", |env, act| {
        let window = window(env, &act)?;
        if window.is_null() {
            return Ok(());
        }
        let decor = env
            .call_method(&window, "getDecorView", "()Landroid/view/View;", &[])?
            .l()?;
        if decor.is_null() {
            return Ok(());
        }
        let wi = env
            .call_method(
                &decor,
                "getRootWindowInsets",
                "()Landroid/view/WindowInsets;",
                &[],
            )?
            .l()?;
        if wi.is_null() {
            return Ok(());
        }
        let cut = env
            .call_method(
                &wi,
                "getDisplayCutout",
                "()Landroid/view/DisplayCutout;",
                &[],
            )?
            .l()?;
        let mut v = [0; 4];
        if !cut.is_null() {
            for (i, m) in [
                "getSafeInsetTop",
                "getSafeInsetBottom",
                "getSafeInsetLeft",
                "getSafeInsetRight",
            ]
            .iter()
            .enumerate()
            {
                v[i] = env.call_method(&cut, *m, "()I", &[])?.i()?;
            }
        }
        shared().insets_px = Some(v);
        Ok(())
    });
}

// `android_setsocknetwork` (API 23+): send one socket's traffic over one network.
#[link(name = "android")]
extern "C" {
    fn android_setsocknetwork(network: u64, fd: i32) -> i32;
}

/// The handle of the Wi-Fi network, if the phone is on one.
fn wifi_network() -> Option<i64> {
    with_env("find Wi-Fi network", |env| {
        let cm = system_service(env, "connectivity")?;
        let nets = JObjectArray::from(
            env.call_method(&cm, "getAllNetworks", "()[Landroid/net/Network;", &[])?
                .l()?,
        );
        for i in 0..env.get_array_length(&nets)? {
            let net = env.get_object_array_element(&nets, i)?;
            let caps = env
                .call_method(
                    &cm,
                    "getNetworkCapabilities",
                    "(Landroid/net/Network;)Landroid/net/NetworkCapabilities;",
                    &[JValue::Object(&net)],
                )?
                .l()?;
            if caps.is_null() {
                continue;
            }
            let mut has = |transport| {
                env.call_method(&caps, "hasTransport", "(I)Z", &[JValue::Int(transport)])?
                    .z()
            };
            // A VPN over Wi-Fi reports both, and leads away from the phones in the room.
            if has(TRANSPORT_WIFI)? && !has(TRANSPORT_VPN)? {
                return Ok(Some(
                    env.call_method(&net, "getNetworkHandle", "()J", &[])?.j()?,
                ));
            }
        }
        Ok(None)
    })
    .flatten()
}

/// Keep a game socket on Wi-Fi even when mobile data or a VPN owns the default route. A phone that is itself
/// the hotspot has no Wi-Fi network: the socket is then left alone. False while unbound, to be asked again.
fn bind_to_wifi(socket: &std::net::UdpSocket) -> bool {
    let Some(handle) = wifi_network() else {
        return false;
    };
    // SAFETY: a plain call on a descriptor the caller owns.
    let bound = unsafe { android_setsocknetwork(handle as u64, socket.as_raw_fd()) } == 0;
    if !bound {
        log::debug!(
            "could not bind to Wi-Fi: {}",
            std::io::Error::last_os_error()
        );
    }
    bound
}

#[derive(Default)]
pub struct Android {
    multicast: Option<GlobalRef>,
    vibrator: Option<GlobalRef>,
    no_vibrator: bool,
    radio: super::bt_android::AndroidRadio,
}

impl Android {
    pub fn new() -> Android {
        let mut a = Android::default();
        a.vibrator = with_env("get vibrator", |env| {
            let v = system_service(env, "vibrator")?;
            if !env.call_method(&v, "hasVibrator", "()Z", &[])?.z()? {
                return Ok(None);
            }
            env.new_global_ref(v).map(Some)
        })
        .flatten();
        a.no_vibrator = a.vibrator.is_none();
        a
    }
}

impl Platform for Android {
    fn keep_screen_on(&mut self, on: bool) {
        on_ui_thread("keep screen on", move |env, act| {
            let window = window(env, &act)?;
            if !window.is_null() {
                let method = if on { "addFlags" } else { "clearFlags" };
                env.call_method(&window, method, "(I)V", &[JValue::Int(FLAG_KEEP_SCREEN_ON)])?;
            }
            Ok(())
        });
    }

    fn nearby(&mut self, on: bool) {
        if self.multicast.is_none() && on {
            self.multicast = with_env("multicast lock", |env| {
                let wifi = system_service(env, "wifi")?;
                let tag = env.new_string("severending")?;
                let lock = env
                    .call_method(
                        &wifi,
                        "createMulticastLock",
                        "(Ljava/lang/String;)Landroid/net/wifi/WifiManager$MulticastLock;",
                        &[JValue::Object(&tag)],
                    )?
                    .l()?;
                env.call_method(&lock, "setReferenceCounted", "(Z)V", &[JValue::Bool(0)])?;
                env.new_global_ref(lock)
            });
        }
        if let Some(lock) = &self.multicast {
            with_env("hold multicast lock", |env| {
                env.call_method(
                    lock.as_obj(),
                    if on { "acquire" } else { "release" },
                    "()V",
                    &[],
                )?;
                Ok(())
            });
        }
    }

    fn bluetooth(&mut self) -> Option<&mut dyn Radio> {
        Some(&mut self.radio)
    }

    fn vibrate(&mut self, ms: u32, amplitude: u8) {
        let Some(v) = &self.vibrator else { return };
        with_env("vibrate", |env| {
            let effect = env
                .call_static_method(
                    "android/os/VibrationEffect",
                    "createOneShot",
                    "(JI)Landroid/os/VibrationEffect;",
                    &[
                        JValue::Long(ms as i64),
                        JValue::Int(amplitude.max(1) as i32),
                    ],
                )?
                .l()?;
            env.call_method(
                v.as_obj(),
                "vibrate",
                "(Landroid/os/VibrationEffect;)V",
                &[JValue::Object(&effect)],
            )?;
            Ok(())
        });
    }

    fn has_vibrator(&self) -> bool {
        !self.no_vibrator
    }
}
