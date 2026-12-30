//! Slint GUI (Linux + Windows). Android stays Material UI 3 Compose.
//! The brain lives in qq; this window talks to the qq host and never
//! invents Qumi's replies.
slint::include_modules!();

pub fn run(host: String) -> Result<(), slint::PlatformError> {
    let app = AppWindow::new()?;
    app.set_status(format!("qq host: {host}").into());
    let weak = app.as_weak();
    app.on_send(move |text| {
        if text.trim().is_empty() { return; }
        if let Some(app) = weak.upgrade() {
            let log = app.get_chat_log();
            app.set_chat_log(format!("{log}\n\nYou: {text}\nQumi: (waiting on qq host…)").into());
        }
    });
    app.run()
}
