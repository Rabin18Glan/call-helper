use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use jni::objects::{JObject, JString, JValue};
use jni::{JNIEnv, JavaVM};
use slint::android::AndroidApp;

use crate::platform::{ImagePickCallback, PlatformBridge};

static PENDING_IMAGE_CALLBACK: OnceLock<Mutex<Option<ImagePickCallback>>> = OnceLock::new();

fn pending_callback_slot() -> &'static Mutex<Option<ImagePickCallback>> {
    PENDING_IMAGE_CALLBACK.get_or_init(|| Mutex::new(None))
}

/// Android JNI bridge backed by `com.callhelper.app.MainActivity` (a `NativeActivity` subclass).
pub struct AndroidPlatform {
    app: AndroidApp,
    data_dir: PathBuf,
}

impl AndroidPlatform {
    pub fn new(app: AndroidApp) -> Self {
        let data_dir = query_data_dir(&app)
            .or_else(|| app.internal_data_path())
            .unwrap_or_else(|| PathBuf::from("/data/local/tmp/call-helper"));

        Self { app, data_dir }
    }

    fn with_activity<T>(
        &self,
        f: impl FnOnce(&mut JNIEnv<'_>, &JObject<'_>) -> Result<T, String>,
    ) -> Result<T, String> {
        with_activity_env(&self.app, f)
    }
}

impl PlatformBridge for AndroidPlatform {
    fn data_dir(&self) -> PathBuf {
        self.data_dir.clone()
    }

    fn place_call(&self, dialable_number: &str, display_name: &str) -> Result<String, String> {
        let number = dialable_number.to_string();
        self.with_activity(|env, activity| {
            let j_number = env
                .new_string(&number)
                .map_err(|e| format!("JNI string error: {e}"))?;
            env.call_method(
                activity,
                "placeCall",
                "(Ljava/lang/String;)V",
                &[JValue::Object(&j_number)],
            )
            .map_err(|e| format!("Could not start call: {e}"))?;
            Ok(())
        })?;

        Ok(format!("Calling {display_name}..."))
    }

    fn pick_image(&self, on_result: ImagePickCallback) {
        if let Ok(mut guard) = pending_callback_slot().lock() {
            *guard = Some(on_result);
        }

        if let Err(err) = self.with_activity(|env, activity| {
            env.call_method(activity, "pickImage", "()V", &[])
                .map_err(|e| format!("Could not open photo picker: {e}"))?;
            Ok(())
        }) {
            log::error!("{err}");
            if let Ok(mut guard) = pending_callback_slot().lock()
                && let Some(cb) = guard.take()
            {
                cb(None);
            }
        }
    }

    fn safe_insets_dp(&self) -> (f32, f32) {
        let top = self
            .with_activity(|env, activity| {
                let val = env
                    .call_method(activity, "getTopInsetDp", "()F", &[])
                    .map_err(|e| e.to_string())?;
                val.f().map_err(|e| e.to_string())
            })
            .unwrap_or(28.0)
            .max(16.0);

        let bottom = self
            .with_activity(|env, activity| {
                let val = env
                    .call_method(activity, "getBottomInsetDp", "()F", &[])
                    .map_err(|e| e.to_string())?;
                val.f().map_err(|e| e.to_string())
            })
            .unwrap_or(20.0)
            .max(16.0);

        (top, bottom)
    }
}

fn with_activity_env<T>(
    app: &AndroidApp,
    f: impl FnOnce(&mut JNIEnv<'_>, &JObject<'_>) -> Result<T, String>,
) -> Result<T, String> {
    let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr() as *mut jni::sys::JavaVM) }
        .map_err(|e| format!("Failed to obtain JavaVM: {e}"))?;
    let mut env = vm
        .attach_current_thread()
        .map_err(|e| format!("Failed to attach JVM thread: {e}"))?;
    let activity = unsafe { JObject::from_raw(app.activity_as_ptr() as jni::sys::jobject) };

    let result = f(&mut env, &activity);
    if env.exception_check().unwrap_or(false) {
        let _ = env.exception_describe();
        let _ = env.exception_clear();
    }
    result
}

fn query_data_dir(app: &AndroidApp) -> Option<PathBuf> {
    with_activity_env(app, |env, activity| {
        let value = env
            .call_method(activity, "getDataDirPath", "()Ljava/lang/String;", &[])
            .map_err(|e| e.to_string())?;
        let obj = value.l().map_err(|e| e.to_string())?;
        if obj.is_null() {
            return Err("getDataDirPath returned null".into());
        }
        let jstr = JString::from(obj);
        let path: String = env
            .get_string(&jstr)
            .map_err(|e| e.to_string())?
            .into();
        Ok(PathBuf::from(path))
    })
    .ok()
}

/// Invoked from `MainActivity.kt` once the system photo picker resolves or cancels.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_callhelper_app_MainActivity_nativeOnImagePicked<'local>(
    mut env: JNIEnv<'local>,
    _activity: JObject<'local>,
    path: JString<'local>,
) {
    let picked = if path.is_null() {
        None
    } else {
        env.get_string(&path)
            .ok()
            .map(|s| String::from(s))
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from)
    };

    let callback = pending_callback_slot()
        .lock()
        .ok()
        .and_then(|mut guard| guard.take());

    if let Some(cb) = callback {
        cb(picked);
    }
}
