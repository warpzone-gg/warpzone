//! __GAME_NAME__: the smallest thing that is a Warpzone game on Linux and Android.
//! A title screen in six languages that the launcher installs, updates and
//! starts. Replace it from here.

pub mod title;
mod window;

use warpzone_kit::{i18n, settings};

/// Our own text, built in so every platform has it. `warpzone_kit::i18n` adds
/// the kit's and picks the language.
const CATALOGS: [(&str, &str); 6] = [
    ("en", include_str!("../i18n/en.ftl")),
    ("de", include_str!("../i18n/de.ftl")),
    ("fr", include_str!("../i18n/fr.ftl")),
    ("es", include_str!("../i18n/es.ftl")),
    ("zh-Hans", include_str!("../i18n/zh-Hans.ftl")),
    ("ru", include_str!("../i18n/ru.ftl")),
];

/// The language the launcher's common setting says, else the system's.
pub fn setup_languages() {
    for (lang, ftl) in CATALOGS {
        if let Err(e) = i18n::add_catalog(lang, ftl) {
            eprintln!("catalog {lang}: {e}");
        }
    }
    i18n::set_language(&settings::common().language);
}

/// Everything after the platform's own start. `args`: the command line.
#[cfg_attr(target_os = "android", allow(dead_code))]
pub fn start(args: &[String]) {
    setup_languages();
    let intent = warpzone_core::launch::from_args(args);
    if intent != Default::default() {
        // A title screen has nothing to join yet: this is where a game would.
        eprintln!("started by the launcher: {intent:?}");
    }
    window::run(winit::event_loop::EventLoop::builder());
}

/// Android's entry point. `android/.../MainActivity.java` puts what the launcher
/// passed into the environment before this library loads, because there is no
/// command line.
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: winit::platform::android::activity::AndroidApp) {
    use winit::platform::android::EventLoopBuilderExtAndroid;
    if let Ok(seed) = std::env::var("WARPZONE_IDENTITY")
        && let Err(e) = warpzone_core::launch::adopt_identity(&seed)
    {
        eprintln!("the launcher's identity: {e}");
    }
    // Switching games goes through the launcher with an intent (warp::android).
    // SAFETY: the process's VM and the activity, both valid while it runs.
    if let Err(e) = unsafe { warpzone_kit::warp::android::set_context(app.vm_as_ptr(), app.activity_as_ptr()) } {
        eprintln!("warp context: {e}");
    }
    setup_languages();
    let args: Vec<String> = std::env::var("WARPZONE_ARGS").unwrap_or_default().lines().map(String::from).collect();
    let _intent = warpzone_core::launch::from_args(&args);
    let mut builder = winit::event_loop::EventLoop::builder();
    builder.with_android_app(app);
    window::run(builder);
}
