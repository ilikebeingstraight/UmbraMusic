//! Calls between Rust and Java: `Bridge.java`'s static methods one way, its `native*` methods
//! the other. Both by name, so a rename has to happen on both sides; a wrong name on the way
//! in stops the app as it starts, not at the first press.

use std::ffi::c_void;
use std::sync::OnceLock;

use jni::objects::{GlobalRef, JByteArray, JClass, JObject, JString, JValue};
use jni::sys::{JNI_ERR, JNI_VERSION_1_6, jboolean, jfloat, jint, jlong};
use jni::{JNIEnv, JavaVM, NativeMethod};

static VM: OnceLock<JavaVM> = OnceLock::new();
static BRIDGE: OnceLock<GlobalRef> = OnceLock::new();

/// Called as Java loads the library. The app's classes are only found by name here: a thread
/// started from Rust sees the system's.
#[unsafe(no_mangle)]
pub extern "system" fn JNI_OnLoad(vm: JavaVM, _: *mut c_void) -> jint {
    let ready = vm.get_env().and_then(|mut env| {
        let class = env.find_class("music/umbra/app/Bridge")?;
        env.register_native_methods(&class, &natives())?;
        env.new_global_ref(&class)
    });
    let Ok(class) = ready else { return JNI_ERR };
    let _ = BRIDGE.set(class);
    let _ = VM.set(vm);
    JNI_VERSION_1_6
}

/// What a call takes.
pub enum Arg<'a> {
    Text(&'a str),
    Flag(bool),
    Int(i32),
    Long(i64),
    Bytes(&'a [u8]),
}

/// Calls `Bridge.<name>` with `args`. A Java exception is logged and cleared: `None` then.
fn call<T>(name: &str, returns: &str, args: &[Arg], take: impl FnOnce(&mut JNIEnv, jni::objects::JValueOwned) -> jni::errors::Result<T>) -> Option<T> {
    let (vm, class) = (VM.get()?, BRIDGE.get()?);
    let mut env = vm.attach_current_thread().ok()?;
    // In a frame of its own: `android_main` never returns to Java, which would otherwise keep
    // every string made here for as long as the app runs.
    let result = env.with_local_frame(args.len() as i32 + 4, |env| {
        let class: &JClass = class.as_obj().into();
        let mut signature = String::from("(");
        let mut objects: Vec<JObject> = Vec::new();
        for arg in args {
            signature.push_str(match arg {
                Arg::Text(text) => {
                    objects.push(env.new_string(text)?.into());
                    "Ljava/lang/String;"
                }
                Arg::Bytes(bytes) => {
                    objects.push(env.byte_array_from_slice(bytes)?.into());
                    "[B"
                }
                Arg::Flag(_) => "Z",
                Arg::Int(_) => "I",
                Arg::Long(_) => "J",
            });
        }
        signature.push(')');
        signature.push_str(returns);
        let mut objects = objects.iter();
        let values: Vec<JValue> = args
            .iter()
            .filter_map(|arg| match arg {
                Arg::Text(_) | Arg::Bytes(_) => objects.next().map(JValue::Object),
                Arg::Flag(on) => Some(JValue::Bool((*on).into())),
                Arg::Int(n) => Some(JValue::Int(*n)),
                Arg::Long(n) => Some(JValue::Long(*n)),
            })
            .collect();
        let value = env.call_static_method(class, name, &signature, &values)?;
        take(env, value)
    });
    result
        .inspect_err(|e: &jni::errors::Error| {
            if env.exception_check().unwrap_or(false) {
                let _ = env.exception_describe();
                let _ = env.exception_clear();
            }
            log::warn!("android: {name} failed: {e}");
        })
        .ok()
}

pub fn run(name: &str, args: &[Arg]) -> bool {
    call(name, "V", args, |_, _| Ok(())).is_some()
}

pub fn text(name: &str) -> Option<String> {
    call(name, "Ljava/lang/String;", &[], |env, value| {
        let value = value.l()?;
        if value.is_null() { Ok(None) } else { Ok(Some(env.get_string(&JString::from(value))?.into())) }
    })
    .flatten()
}

/// `None` when Java threw, too.
pub fn bytes(name: &str, given: &[u8]) -> Option<Vec<u8>> {
    call(name, "[B", &[Arg::Bytes(given)], |env, value| env.convert_byte_array(JByteArray::from(value.l()?)))
}

fn natives() -> Vec<NativeMethod> {
    let native = |name: &str, sig: &str, fn_ptr: *mut c_void| NativeMethod { name: name.into(), sig: sig.into(), fn_ptr };
    vec![
        native("nativeInsets", "(IIIIIIF)V", insets as *mut c_void),
        native("nativeConfig", "(FZ)V", config as *mut c_void),
        native("nativePower", "(ZZ)V", power as *mut c_void),
        native("nativeNetwork", "(ZZ)V", network as *mut c_void),
        native("nativeCaptured", "(J[BI)Z", captured as *mut c_void),
        native("nativeVisible", "(Z)V", visible as *mut c_void),
        native("nativeBack", "(IF)V", back as *mut c_void),
        native("nativeType", "(ILjava/lang/String;II)V", typed as *mut c_void),
        native("nativeAccess", "(IIF)V", access as *mut c_void),
        native("nativeMedia", "(IJ)V", media as *mut c_void),
        native("nativePosition", "()J", position as *mut c_void),
        native("nativeWords", "(Z)V", words as *mut c_void),
        native("nativeSignedIn", "(ILjava/lang/String;)V", signed_in as *mut c_void),
        native("nativeProxyChanged", "()V", proxy_changed as *mut c_void),
        native("nativeRoutes", "()V", routes as *mut c_void),
        native("nativeSpeakerVolume", "(JI)V", speaker_volume as *mut c_void),
        native("nativeBrowserFailed", "(J)V", browser_failed as *mut c_void),
        native("nativeLink", "(Ljava/lang/String;)V", link as *mut c_void),
        native("nativeDocuments", "(JILjava/lang/String;)V", documents as *mut c_void),
        native("nativeQuit", "()V", quit as *mut c_void),
    ]
}

/// A panic must not run into Java.
fn safely(what: impl FnOnce()) {
    if eframe::ytm_android::QUIT.load(std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(what));
}

fn string(env: &mut JNIEnv, text: &JString) -> String {
    if text.is_null() { String::new() } else { env.get_string(text).map(Into::into).unwrap_or_default() }
}

#[expect(clippy::too_many_arguments)]
extern "system" fn insets(_: JNIEnv, _: JClass, left: jint, top: jint, right: jint, bottom: jint, keyboard: jint, back_edge: jint, density: jfloat) {
    safely(|| super::set_insets([left, top, right, bottom, keyboard, back_edge].map(|n| n.max(0) as f32), density));
}

extern "system" fn config(_: JNIEnv, _: JClass, font_scale: jfloat, no_animations: jboolean) {
    safely(|| super::set_config(font_scale, no_animations != 0));
}

extern "system" fn network(_: JNIEnv, _: JClass, online: jboolean, metered: jboolean) {
    safely(|| super::set_net(crate::platform::Net { online: online != 0, metered: metered != 0 }));
}

extern "system" fn power(_: JNIEnv, _: JClass, saver: jboolean, hot: jboolean) {
    safely(|| super::set_power(crate::platform::Power { saver: saver != 0, hot: hot != 0 }));
}

extern "system" fn captured(env: JNIEnv, _: JClass, run: jlong, pcm: JByteArray, rate: jint) -> jboolean {
    let mut keep = false;
    safely(|| {
        let data = if pcm.is_null() { None } else { env.convert_byte_array(pcm).ok() };
        keep = super::capture::received(run, data, rate);
    });
    u8::from(keep)
}

extern "system" fn visible(_: JNIEnv, _: JClass, on: jboolean) {
    safely(|| super::set_visible(on != 0));
}

extern "system" fn access(_: JNIEnv, _: JClass, what: jint, id: jint, value: jfloat) {
    safely(|| super::access::action(what, id, value));
}

extern "system" fn back(_: JNIEnv, _: JClass, phase: jint, progress: jfloat) {
    safely(|| super::set_back(phase, progress));
}

extern "system" fn typed(mut env: JNIEnv, _: JClass, what: jint, text: JString, before: jint, after: jint) {
    safely(|| {
        let text = string(&mut env, &text);
        super::typing::typed(what, text, before.max(0) as usize, after.max(0) as usize);
    });
}

extern "system" fn media(_: JNIEnv, _: JClass, what: jint, ms: jlong) {
    safely(|| super::media::pressed(what, ms.max(0) as u64));
}

extern "system" fn position(_: JNIEnv, _: JClass) -> jlong {
    std::panic::catch_unwind(super::media::position).unwrap_or(-1)
}

extern "system" fn words(_: JNIEnv, _: JClass, wanted: jboolean) {
    safely(|| {
        if !super::media::WORDS.swap(wanted != 0, std::sync::atomic::Ordering::Relaxed) && wanted != 0 {
            super::wake();
        }
    });
}

extern "system" fn signed_in(mut env: JNIEnv, _: JClass, how: jint, text: JString) {
    safely(|| {
        let text = string(&mut env, &text);
        super::signed_in(how, text);
    });
}

extern "system" fn proxy_changed(_: JNIEnv, _: JClass) {
    safely(crate::proxy::system_changed);
}

extern "system" fn routes(_: JNIEnv, _: JClass) {
    safely(super::wake);
}

extern "system" fn speaker_volume(_: JNIEnv, _: JClass, turn: jlong, percent: jint) {
    safely(|| super::speaker_changed(turn, percent));
}

extern "system" fn browser_failed(_: JNIEnv, _: JClass, turn: jlong) {
    safely(|| super::Browser::failed(turn as u64));
}

extern "system" fn link(mut env: JNIEnv, _: JClass, link: JString) {
    safely(|| {
        let link = string(&mut env, &link);
        super::tell(super::Event::Link(link));
    });
}

extern "system" fn documents(mut env: JNIEnv, _: JClass, turn: jlong, status: jint, text: JString) {
    safely(|| super::documents::answered(turn, status, string(&mut env, &text)));
}

extern "system" fn quit(_: JNIEnv, _: JClass) {
    safely(super::end);
}
