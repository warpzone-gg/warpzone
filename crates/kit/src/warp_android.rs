//! Switching games on Android (2026-11-29).
//!
//! An Android game can neither start another app's process nor leave a file
//! another app could read, so [`super::switch_to_handoff`] hands the switch to
//! the Warpzone launcher: an intent with [`WARP_ACTION`] to
//! [`LAUNCHER_PACKAGE`] that carries the [`Handoff`] as JSON in
//! [`HANDOFF_EXTRA`]. The launcher starts the target (installing it first
//! when needed) with `--warpzone-warp` and
//! [`super::HANDOFF_JSON_ARG`]`<json>`, which [`super::WarpLaunch::from_args`]
//! reads. A game that sends the intent itself (from its Java code) uses the
//! same three names.
//!
//! The intent goes out through JNI. The kit needs the Java VM and a
//! `Context`: [`set_context`] (`wz_android_set_context` in C) with the
//! activity, once at start — android-activity / winit:
//! `set_context(app.vm_as_ptr(), app.activity_as_ptr())`; SDL:
//! `SDL_AndroidGetJNIEnv()`'s `GetJavaVM` and `SDL_AndroidGetActivity()`.
//! Without it the kit finds the VM by itself (`JNI_GetCreatedJavaVMs`) and
//! uses the application context.

use super::Handoff;

/// The Warpzone launcher's package.
pub const LAUNCHER_PACKAGE: &str = "gg.warpzone.launcher";
/// The intent action of a switch: the launcher starts the hand-off's target.
pub const WARP_ACTION: &str = "gg.warpzone.launcher.WARP";
/// The intent's string extra with the [`Handoff`] as JSON.
pub const HANDOFF_EXTRA: &str = "warpzone.handoff";

/// The hand-off as it travels in [`HANDOFF_EXTRA`] and in
/// [`super::HANDOFF_JSON_ARG`]: compact JSON, one line, ASCII only (anything
/// else as `\uXXXX`, so JNI's modified UTF-8 cannot garble a name).
pub fn handoff_json(h: &Handoff) -> String {
    let mut out = String::new();
    for c in serde_json::to_string(h).expect("serialisable").chars() {
        if c.is_ascii() {
            out.push(c);
        } else {
            for u in c.encode_utf16(&mut [0; 2]) {
                out.push_str(&format!("\\u{u:04x}"));
            }
        }
    }
    out
}

#[cfg(target_os = "android")]
pub use imp::{send_warp, set_context};

#[cfg(target_os = "android")]
mod imp {
    use super::*;
    use jni_sys::*;
    use std::ffi::{CString, c_char, c_void};
    use std::ptr::null_mut;
    use std::sync::Mutex;

    /// (JavaVM*, global ref of a Context) as addresses.
    static CONTEXT: Mutex<Option<(usize, usize)>> = Mutex::new(None);

    fn err(m: impl Into<String>) -> crate::Error {
        crate::Error::Other(m.into())
    }

    /// The Java VM and a `Context` (the game's activity) for [`send_warp`].
    ///
    /// # Safety
    /// `vm` is the process's `JavaVM*`, `context` a valid `jobject` (local
    /// or global reference) of an `android.content.Context` on the calling
    /// thread; the kit keeps its own global reference.
    pub unsafe fn set_context(vm: *mut c_void, context: *mut c_void) -> crate::Result<()> {
        if vm.is_null() || context.is_null() {
            return Err(err("java_vm and activity are required"));
        }
        let vm = vm as *mut JavaVM;
        let (env, attached) = unsafe { env_of(vm)? };
        let global = unsafe { (**env).NewGlobalRef.unwrap()(env, context as jobject) };
        if attached {
            unsafe { (**vm).DetachCurrentThread.unwrap()(vm) };
        }
        if global.is_null() {
            return Err(err("NewGlobalRef failed"));
        }
        let old = CONTEXT.lock().map_err(|_| err("poisoned"))?.replace((vm as usize, global as usize));
        if let Some((ovm, oref)) = old
            && let Ok((e, a)) = unsafe { env_of(ovm as *mut JavaVM) }
        {
            unsafe { (**e).DeleteGlobalRef.unwrap()(e, oref as jobject) };
            if a {
                unsafe { (**(ovm as *mut JavaVM)).DetachCurrentThread.unwrap()(ovm as *mut JavaVM) };
            }
        }
        Ok(())
    }

    /// The JNIEnv of this thread, attaching it when needed (`true`: detach after).
    unsafe fn env_of(vm: *mut JavaVM) -> crate::Result<(*mut JNIEnv, bool)> {
        let mut env: *mut c_void = null_mut();
        match unsafe { (**vm).GetEnv.unwrap()(vm, &mut env, JNI_VERSION_1_6) } {
            JNI_OK => Ok((env as *mut JNIEnv, false)),
            JNI_EDETACHED => {
                if unsafe { (**vm).AttachCurrentThread.unwrap()(vm, &mut env, null_mut()) } != JNI_OK {
                    return Err(err("AttachCurrentThread failed"));
                }
                Ok((env as *mut JNIEnv, true))
            }
            r => Err(err(format!("GetEnv: {r}"))),
        }
    }

    unsafe extern "C" {
        fn dlopen(file: *const c_char, mode: i32) -> *mut c_void;
        fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
    }

    type GetCreatedVms = unsafe extern "system" fn(*mut *mut JavaVM, jsize, *mut jsize) -> jint;

    /// The process's VM without being told: `JNI_GetCreatedJavaVMs` (public
    /// in libnativehelper since Android 12, in libart before).
    fn find_vm() -> Option<*mut JavaVM> {
        for lib in [c"libnativehelper.so", c"libart.so"] {
            let h = unsafe { dlopen(lib.as_ptr(), 2 /* RTLD_NOW */) };
            if h.is_null() {
                continue;
            }
            let f = unsafe { dlsym(h, c"JNI_GetCreatedJavaVMs".as_ptr()) };
            if f.is_null() {
                continue;
            }
            let f: GetCreatedVms = unsafe { std::mem::transmute(f) };
            let mut vm: *mut JavaVM = null_mut();
            let mut n: jsize = 0;
            if unsafe { f(&mut vm, 1, &mut n) } == JNI_OK && n > 0 && !vm.is_null() {
                return Some(vm);
            }
        }
        None
    }

    struct Jni {
        env: *mut JNIEnv,
    }

    impl Jni {
        fn check(&self, what: &str) -> crate::Result<()> {
            let env = self.env;
            if unsafe { (**env).ExceptionCheck.unwrap()(env) } != 0 {
                unsafe { (**env).ExceptionDescribe.unwrap()(env) };
                unsafe { (**env).ExceptionClear.unwrap()(env) };
                return Err(err(format!("{what} failed (is the Warpzone launcher installed?)")));
            }
            Ok(())
        }

        fn class(&self, name: &str) -> crate::Result<jclass> {
            let n = CString::new(name).unwrap();
            let c = unsafe { (**self.env).FindClass.unwrap()(self.env, n.as_ptr()) };
            self.check(name)?;
            if c.is_null() { Err(err(format!("no class {name}"))) } else { Ok(c) }
        }

        fn method(&self, class: jclass, name: &str, sig: &str, is_static: bool) -> crate::Result<jmethodID> {
            let (n, s) = (CString::new(name).unwrap(), CString::new(sig).unwrap());
            let m = unsafe {
                if is_static {
                    (**self.env).GetStaticMethodID.unwrap()(self.env, class, n.as_ptr(), s.as_ptr())
                } else {
                    (**self.env).GetMethodID.unwrap()(self.env, class, n.as_ptr(), s.as_ptr())
                }
            };
            self.check(name)?;
            if m.is_null() { Err(err(format!("no method {name}"))) } else { Ok(m) }
        }

        fn string(&self, s: &str) -> crate::Result<jstring> {
            // Modified UTF-8 is UTF-8 for ASCII: everything passed is ASCII
            // (handoff_json escapes the rest), a game id included.
            let safe: String = s.chars().map(|c| if c.is_ascii() && c != '\0' { c } else { '?' }).collect();
            let c = CString::new(safe).map_err(|_| err("NUL in string"))?;
            let j = unsafe { (**self.env).NewStringUTF.unwrap()(self.env, c.as_ptr()) };
            self.check("NewStringUTF")?;
            Ok(j)
        }

        fn delete(&self, o: jobject) {
            if !o.is_null() {
                unsafe { (**self.env).DeleteLocalRef.unwrap()(self.env, o) };
            }
        }
    }

    /// Ask the launcher to start `handoff.to` with the hand-off (see the
    /// module). Returns once the intent is sent; the game then exits.
    pub fn send_warp(handoff: &Handoff) -> crate::Result<()> {
        let json = handoff_json(handoff);
        let known = *CONTEXT.lock().map_err(|_| err("poisoned"))?;
        let vm = match known {
            Some((vm, _)) => vm as *mut JavaVM,
            None => find_vm().ok_or_else(|| err("no Java VM: call wz_android_set_context at start"))?,
        };
        let (env, attached) = unsafe { env_of(vm)? };
        let j = Jni { env };
        let r = (|| -> crate::Result<()> {
            // The Context: the one we were given, else the application.
            let context = match known {
                Some((_, ctx)) => ctx as jobject,
                None => {
                    let at = j.class("android/app/ActivityThread")?;
                    let m = j.method(at, "currentApplication", "()Landroid/app/Application;", true)?;
                    let app = unsafe { (**env).CallStaticObjectMethodA.unwrap()(env, at, m, std::ptr::null()) };
                    j.check("currentApplication")?;
                    j.delete(at);
                    if app.is_null() {
                        return Err(err("no application context"));
                    }
                    app
                }
            };
            let intent_c = j.class("android/content/Intent")?;
            let ctor = j.method(intent_c, "<init>", "(Ljava/lang/String;)V", false)?;
            let action = j.string(WARP_ACTION)?;
            let intent = unsafe { (**env).NewObjectA.unwrap()(env, intent_c, ctor, [jvalue { l: action }].as_ptr()) };
            j.check("new Intent")?;
            let set_package = j.method(intent_c, "setPackage", "(Ljava/lang/String;)Landroid/content/Intent;", false)?;
            let put = j.method(intent_c, "putExtra", "(Ljava/lang/String;Ljava/lang/String;)Landroid/content/Intent;", false)?;
            let flags = j.method(intent_c, "addFlags", "(I)Landroid/content/Intent;", false)?;
            let pkg = j.string(LAUNCHER_PACKAGE)?;
            let key = j.string(HANDOFF_EXTRA)?;
            let from_key = j.string("warpzone.from")?;
            let value = j.string(&json)?;
            let from = j.string(&handoff.from)?;
            let call = |m: jmethodID, args: &[jvalue], what: &str| -> crate::Result<()> {
                let o = unsafe { (**env).CallObjectMethodA.unwrap()(env, intent, m, args.as_ptr()) };
                j.check(what)?;
                j.delete(o);
                Ok(())
            };
            call(set_package, &[jvalue { l: pkg }], "setPackage")?;
            call(put, &[jvalue { l: key }, jvalue { l: value }], "putExtra")?;
            call(put, &[jvalue { l: from_key }, jvalue { l: from }], "putExtra")?;
            // FLAG_ACTIVITY_NEW_TASK: also from an application context.
            call(flags, &[jvalue { i: 0x1000_0000 }], "addFlags")?;
            let ctx_c = unsafe { (**env).GetObjectClass.unwrap()(env, context) };
            let start = j.method(ctx_c, "startActivity", "(Landroid/content/Intent;)V", false)?;
            unsafe { (**env).CallVoidMethodA.unwrap()(env, context, start, [jvalue { l: intent }].as_ptr()) };
            if j.check("startActivity").is_err() {
                // A launcher built under another application id takes the same
                // action (android/build.sh): let Android find it.
                call(set_package, &[jvalue { l: null_mut() }], "setPackage")?;
                unsafe { (**env).CallVoidMethodA.unwrap()(env, context, start, [jvalue { l: intent }].as_ptr()) };
                j.check("startActivity")?;
            }
            for o in [ctx_c, intent, intent_c, action, pkg, key, from_key, value, from] {
                j.delete(o);
            }
            if known.is_none() {
                j.delete(context);
            }
            Ok(())
        })();
        if attached {
            unsafe { (**vm).DetachCurrentThread.unwrap()(vm) };
        }
        r
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_handoff_travels_on_one_line() {
        let h = Handoff {
            from: "a".into(),
            players: vec![super::super::HandoffPlayer { account: "Jörg 🎮".into(), device: "pad:0".into(), seat: 0 }],
            to: "b".into(),
            room: None,
            created: 1,
            seamless: None,
            inputs: Vec::new(),
        };
        let j = handoff_json(&h);
        assert!(!j.contains('\n') && j.is_ascii());
        let w = super::super::WarpLaunch::from_args(&["game".to_string(), "--warpzone-warp".into(), format!("{}{j}", super::super::HANDOFF_JSON_ARG)]);
        assert!(w.warp);
        assert_eq!(w.handoff, Some(h));
    }
}
