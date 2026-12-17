#[path = "../../src/app.rs"]
mod app;
#[path = "../../src/cbz.rs"]
mod cbz;
#[path = "../../src/compose.rs"]
mod compose;
#[path = "../../src/doc.rs"]
mod doc;
#[path = "../../src/epub.rs"]
mod epub;
#[path = "../../src/i18n.rs"]
mod i18n;
#[path = "../../src/job.rs"]
mod job;
#[path = "../../src/layout.rs"]
mod layout;
#[path = "../../src/manual.rs"]
mod manual;
#[path = "../../src/pages.rs"]
mod pages;
mod pdf;
mod pdf_output;
mod output;
#[path = "../../src/photo.rs"]
mod photo;
mod photos;
#[path = "../../src/prefs.rs"]
mod prefs;
mod printer;
#[path = "../../src/settings.rs"]
mod settings;
#[path = "../../src/template.rs"]
mod template;
#[path = "../../src/text.rs"]
mod text;
#[path = "../../src/theme.rs"]
mod theme;
#[path = "../../src/worker.rs"]
mod worker;
use photos::decode_image;
mod update {
    pub const VERSION: &str = env!("ANDROID_VERSION");
    pub const REPO: &str = "mberehulka/print-studio";
}
use android_activity::AndroidApp;
use jni::{
    objects::{JObject, JString, JValue},
    JavaVM,
};
use serde_json::{json, Value};
use std::sync::OnceLock;
static APP: OnceLock<AndroidApp> = OnceLock::new();

// The Java method consumes the buffer synchronously and never retains its address.
fn bridge(request: Value, pixels: Option<&mut [u8]>) -> Result<Value, String> {
    let app = APP.get().unwrap();
    let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) }.map_err(|e| e.to_string())?;
    let mut env = vm.attach_current_thread().map_err(|e| e.to_string())?;
    let result = env.with_local_frame(12, |e| -> jni::errors::Result<String> {
        let activity = unsafe { JObject::from_raw(app.activity_as_ptr().cast()) };
        let arg = e.new_string(request.to_string())?;
        let buf = match pixels {
            Some(p) => unsafe { e.new_direct_byte_buffer(p.as_mut_ptr(), p.len())? }.into(),
            None => JObject::null(),
        };
        let ret = JString::from(
            e.call_method(
                activity,
                "command",
                "(Ljava/lang/String;Ljava/nio/ByteBuffer;)Ljava/lang/String;",
                &[JValue::Object(&arg), JValue::Object(&buf)],
            )?
            .l()?,
        );
        let s: String = e.get_string(&ret)?.into();
        Ok(s)
    });
    let s = result.map_err(|e| {
        let _ = env.exception_describe();
        let _ = env.exception_clear();
        e.to_string()
    })?;
    let v: Value = serde_json::from_str(&s).map_err(|e| e.to_string())?;
    if let Some(err) = v["error"].as_str() {
        return Err(err.into());
    }
    Ok(v)
}
fn pick(mode: i32) {
    let _ = bridge(json!(["pick", mode]), None);
}
fn fallback_font() -> std::sync::Arc<ab_glyph::FontVec> {
    let fonts = eframe::egui::FontDefinitions::default();
    std::sync::Arc::new(
        ab_glyph::FontVec::try_from_vec(fonts.font_data["Ubuntu-Light"].font.to_vec()).unwrap(),
    )
}
#[no_mangle]
fn android_main(app: AndroidApp) {
    use winit::platform::android::EventLoopBuilderExtAndroid;
    let _ = APP.set(app.clone());
    let init = bridge(json!(["init"]), None).unwrap();
    std::env::set_var("APPDATA", init[0].as_str().unwrap());
    std::env::set_var("LANG", init[1].as_str().unwrap());
    let prefs = prefs::Prefs::load();
    prefs.apply_lang();
    let options = eframe::NativeOptions {
        event_loop_builder: Some(Box::new(move |builder| {
            builder.with_android_app(app);
        })),
        run_and_return: false,
        ..Default::default()
    };
    eframe::run_native(
        "Print Studio",
        options,
        Box::new(move |cc| Ok(Box::new(app::App::new(cc, vec![], false, prefs)))),
    )
    .unwrap();
}
