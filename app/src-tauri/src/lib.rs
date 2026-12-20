//! Tauri shell wiring: owns the phone owner thread and exposes commands.
//!
//! This crate is deliberately thin — state machines and engine logic live
//! in `softphone-core`; the webview renders snapshots streamed over events.

mod commands;
mod host;
mod hotkeys;
mod journal;
mod model;
mod tone;
pub mod url;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Emitter, Manager};
use tauri_plugin_deep_link::DeepLinkExt;

/// Deep-link destination captured before the webview JS is ready. The
/// frontend drains it via `take_url_prefill` after registering its listener,
/// so a cold start via a sip:/tel: URL is not lost.
#[derive(Default)]
struct PendingPrefill(std::sync::Mutex<Option<String>>);

/// Global shortcuts whose registration failed, held until the window can
/// read them (same drain pattern as [`PendingPrefill`]).
#[derive(Default)]
struct PendingHotkeys(std::sync::Mutex<Vec<String>>);

/// Whether a tray icon actually made it onto the desktop.
///
/// This exists so closing the window can refuse to hide it when there is no
/// tray to get it back from. Without that, a desktop with no status area —
/// a bare window manager, a panel that does not implement StatusNotifier —
/// would leave the app running with no window and no icon: alive, registered,
/// and reachable only through the process list.
#[derive(Default)]
struct TrayAvailable(AtomicBool);

/// The window's "hide instead of minimise" toggle, mirrored from the
/// window's stored setting. On by default — the setting's own default — and
/// the window pushes the real value on boot, before a user can have clicked
/// anything.
struct MinimizeToTray(AtomicBool);

impl Default for MinimizeToTray {
    fn default() -> Self {
        Self(AtomicBool::new(true))
    }
}

/// Whether the main window currently has the focus. The minimise watcher
/// only polls while the window is unfocused: a focused window is not
/// minimised, and the poll is a round-trip worth skipping.
///
/// Default is unfocused, not focused: an app started at login may never see a
/// focus event before its first minimise, and a watcher that assumes focused
/// would skip exactly the poll it exists for. Setup seeds the real state.
struct WindowFocused(AtomicBool);

/// Whether the main window is on screen. The minimise watcher asks the
/// window whether it is minimised — a round-trip to the main thread — so it
/// has to know when there is nothing to ask: hidden is the resting state
/// after a close to the tray, and polling then is pure noise.
struct WindowVisible(AtomicBool);

impl Default for WindowVisible {
    fn default() -> Self {
        // The window starts shown (or starts hidden for a launch at login,
        // which the first show corrects).
        Self(AtomicBool::new(true))
    }
}

impl Default for WindowFocused {
    fn default() -> Self {
        Self(AtomicBool::new(false))
    }
}

/// Whether a minimise should put the window in the tray.
///
/// The two guards are the ones hide-on-close already answers to: with no
/// tray there is no route back, so the window keeps the normal taskbar
/// minimise, and the setting is the user's veto over the whole idea.
fn hide_on_minimize(tray_available: bool, setting_on: bool) -> bool {
    tray_available && setting_on
}

/// Everything the shell needs to draw its own surface: the tray icon, its
/// menu and the words in it.
///
/// The words come from the window (app-i18n spec: one table, one copy), and
/// they arrive after the menu has been built — so the menu items are kept here
/// to be rewritten rather than rebuilt, and the last tray state is kept so a
/// language change can redraw the tooltip without waiting for the phone to
/// change state.
#[derive(Default)]
pub(crate) struct ShellState {
    strings: Mutex<Option<model::ShellStrings>>,
    registered: AtomicBool,
    ringing: AtomicBool,
    items: Mutex<Option<TrayItems>>,
}

struct TrayItems {
    show: MenuItem<tauri::Wry>,
    quit: MenuItem<tauri::Wry>,
}

const TRAY_ID: &str = "cyphone-tray";

/// The product's name, the same in every language: it is a name, not a word.
const APP_NAME: &str = "Cyphone";

impl ShellState {
    fn strings(&self) -> Option<model::ShellStrings> {
        self.strings.lock().ok().and_then(|s| s.clone())
    }

    fn set_strings(&self, strings: model::ShellStrings) {
        if let Ok(mut slot) = self.strings.lock() {
            *slot = Some(strings);
        }
    }

    /// Record what the tray should say, and say it if we can.
    fn set_tray(&self, registered: bool, ringing: bool) {
        self.registered.store(registered, Ordering::Relaxed);
        self.ringing.store(ringing, Ordering::Relaxed);
    }
}

pub(crate) fn show_main_window(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        if let Some(visible) = app.try_state::<WindowVisible>() {
            visible.0.store(true, Ordering::Relaxed);
        }
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

/// Whether the main window has the user's attention, read from the mirror the
/// window events maintain. The owner thread emits on every snapshot and must
/// never ask the window itself: that question is a blocking round-trip to the
/// main thread, which is the very thread that joins the owner on quit.
pub(crate) fn window_focused(app: &tauri::AppHandle) -> bool {
    app.try_state::<WindowFocused>()
        .is_some_and(|f| f.0.load(Ordering::Relaxed))
}

/// Tray menu and icon. Returns whether the tray was created; the caller stores
/// that, because the close handler's behaviour depends on it.
fn install_tray(app: &tauri::AppHandle) -> tauri::Result<()> {
    // Placeholders: the tray has to exist before the window can hand over the
    // words for it, and a menu item with no text is a menu item the user
    // cannot read — but an empty one is only visible for as long as the
    // webview takes to load.
    let show = MenuItem::with_id(app, "show", "", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show, &quit])?;

    TrayIconBuilder::with_id(TRAY_ID)
        .icon(app.default_window_icon().cloned().ok_or_else(|| {
            tauri::Error::AssetNotFound("no window icon to use for the tray".into())
        })?)
        .tooltip(APP_NAME)
        .menu(&menu)
        // Left click shows the window; the menu belongs to the right button,
        // which is what every other tray icon on the desktop does.
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => show_main_window(app),
            "quit" => {
                // Shut the phone down here rather than relying on
                // `ExitRequested`: this is now the only way out, and the
                // account must be unregistered on the way. `shutdown` takes
                // the join handle, so the handler in `run` calling it again
                // is a no-op rather than a double unregister.
                if let Some(host) = app.try_state::<host::PhoneHost>() {
                    host.shutdown();
                }
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main_window(tray.app_handle());
            }
        })
        .build(app)?;

    if let Ok(mut items) = app.state::<ShellState>().items.lock() {
        *items = Some(TrayItems { show, quit });
    }
    Ok(())
}

/// What the tray says without the window being opened. Registered and ringing
/// are the two facts worth knowing from outside the app; everything else can
/// wait until the window is up.
///
/// The words are the window's, so a shell that has not been handed any says
/// only the app's name.
pub(crate) fn update_tray(app: &tauri::AppHandle, registered: bool, ringing: bool) {
    let state = app.state::<ShellState>();
    state.set_tray(registered, ringing);
    let Some(strings) = state.strings() else {
        return;
    };
    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        return;
    };
    let word = if ringing {
        strings.tray_ringing
    } else if registered {
        strings.tray_registered
    } else {
        strings.tray_unregistered
    };
    let _ = tray.set_tooltip(Some(format!("{APP_NAME} — {word}")));
}

/// Rewrite the tray's menu in the language the window has just handed over.
pub(crate) fn update_tray_menu(app: &tauri::AppHandle) {
    let state = app.state::<ShellState>();
    let Some(strings) = state.strings() else {
        return;
    };
    let Ok(items) = state.items.lock() else {
        return;
    };
    let Some(items) = items.as_ref() else {
        return;
    };
    let _ = items.show.set_text(strings.menu_show);
    let _ = items.quit.set_text(strings.menu_quit);
}

/// The window has handed over the phrases the shell says for itself. Apply
/// them to everything the shell already drew.
#[tauri::command]
fn set_shell_strings(
    app: tauri::AppHandle,
    state: tauri::State<'_, ShellState>,
    strings: model::ShellStrings,
) {
    state.set_strings(strings);
    update_tray_menu(&app);
    // Redraw the tooltip from the state we already have, rather than waiting
    // for the phone to change state — which on a quiet account is never.
    let registered = state.registered.load(Ordering::Relaxed);
    let ringing = state.ringing.load(Ordering::Relaxed);
    update_tray(&app, registered, ringing);
}

/// The window asks once, after its listeners exist, for the shortcuts the
/// shell could not take.
#[tauri::command]
fn take_hotkey_failures(state: tauri::State<'_, PendingHotkeys>) -> Vec<String> {
    state
        .0
        .lock()
        .ok()
        .map(|mut v| std::mem::take(&mut *v))
        .unwrap_or_default()
}

/// Start or stop the ringtone. The flag-write side of
/// [`tone::LocalAudio::set_ringing`]: called on every snapshot, idempotent.
pub(crate) fn set_ring(app: &tauri::AppHandle, ringing: bool) {
    if let Some(audio) = app.try_state::<tone::LocalAudio>() {
        audio.set_ringing(ringing);
    }
}

/// Start or stop the ringback tone. The flag-write side of
/// [`tone::LocalAudio::set_ringback`]: called on every snapshot, idempotent.
pub(crate) fn set_ringback(app: &tauri::AppHandle, ringback: bool) {
    if let Some(audio) = app.try_state::<tone::LocalAudio>() {
        audio.set_ringback(ringback);
    }
}

/// Sound a failed outgoing call once. One-shot: the ended-call sweep calls
/// this once per ended row, with the row's failure class selecting the
/// pattern. A machine with no usable output stays silent.
pub(crate) fn play_failure(app: &tauri::AppHandle, class: &str) {
    if let Some(audio) = app.try_state::<tone::LocalAudio>() {
        audio.play_failure(class);
    }
}

/// Put the window away, or quit if there is nowhere to put it.
fn on_close_requested(app: &tauri::AppHandle, api: &tauri::CloseRequestApi) {
    let tray = app
        .try_state::<TrayAvailable>()
        .is_some_and(|t| t.0.load(Ordering::Relaxed));
    if !tray {
        return; // No tray: let the close through, and the app exits normally.
    }
    api.prevent_close();
    if let Some(window) = app.get_webview_window("main") {
        if let Some(visible) = app.try_state::<WindowVisible>() {
            visible.0.store(false, Ordering::Relaxed);
        }
        let _ = window.hide();
    }
}

/// Mirror the window's minimise toggle into the shell. The value lives in
/// the window's stored settings; the watcher below is its only reader.
#[tauri::command]
fn set_minimize_to_tray(state: tauri::State<'_, MinimizeToTray>, on: bool) {
    state.0.store(on, Ordering::Relaxed);
}

#[tauri::command]
fn take_url_prefill(state: tauri::State<'_, PendingPrefill>) -> Option<String> {
    state.0.lock().ok().and_then(|mut p| p.take())
}

/// Sound one keypad press locally. Unknown keys are ignored, and a machine
/// with no usable output is silent rather than erroring — the keypad still
/// has to dial.
#[tauri::command]
fn play_keypad_tone(audio: tauri::State<'_, tone::LocalAudio>, key: String) {
    audio.play(&key);
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .manage(PendingPrefill::default())
        .manage(PendingHotkeys::default())
        // Opened once at startup and kept: opening an output device per key
        // press costs tens of milliseconds and stutters under PulseAudio. A
        // machine with no usable output gets a silent, working keypad — and a
        // silent ring.
        .manage(tone::LocalAudio::new())
        .manage(TrayAvailable::default())
        .manage(MinimizeToTray::default())
        .manage(WindowFocused::default())
        .manage(WindowVisible::default())
        .manage(ShellState::default())
        .setup(|app| {
            // Best-effort. A desktop without a status area is not a reason to
            // refuse to run — it is a reason to keep the normal close-button
            // behaviour, which is what the flag records.
            match install_tray(app.handle()) {
                Ok(()) => app
                    .state::<TrayAvailable>()
                    .0
                    .store(true, Ordering::Relaxed),
                Err(e) => eprintln!("[cyphone] no tray icon ({e}); closing will quit"),
            }

            // Seed the focus flag from the window itself: an app launched at
            // login may start unfocused, and the watcher's default (unfocused)
            // is only right until the first Focused event arrives.
            if let Some(window) = app.get_webview_window("main") {
                app.state::<WindowFocused>()
                    .0
                    .store(window.is_focused().unwrap_or(false), Ordering::Relaxed);
            }

            // Tauri delivers no minimise event, so the shell watches for
            // its outcome instead: while the window is unfocused, ask
            // whether it is minimised and put it in the tray when it is.
            // On a desktop that reports no iconification state — Wayland
            // compositors among them — the answer is never yes and minimise
            // keeps the normal taskbar behaviour, which is the spec's
            // allowed fallback, not a silent failure.
            let watcher = app.handle().clone();
            let _ = std::thread::Builder::new()
                .name("minimize-watcher".into())
                .spawn(move || loop {
                    std::thread::sleep(std::time::Duration::from_millis(150));
                    if watcher.state::<WindowFocused>().0.load(Ordering::Relaxed) {
                        continue; // focused, or restored: not our business
                    }
                    if !watcher.state::<WindowVisible>().0.load(Ordering::Relaxed) {
                        continue; // already in the tray: nothing to ask
                    }
                    let tray = watcher.state::<TrayAvailable>().0.load(Ordering::Relaxed);
                    let on = watcher.state::<MinimizeToTray>().0.load(Ordering::Relaxed);
                    if !hide_on_minimize(tray, on) {
                        continue;
                    }
                    // Only once the checks pass: the question itself is a
                    // round-trip to the main thread.
                    let Some(window) = watcher.get_webview_window("main") else {
                        continue;
                    };
                    if window.is_minimized().unwrap_or(false) {
                        let handle = watcher.clone();
                        let _ = handle.run_on_main_thread({
                            let handle = handle.clone();
                            let window = window.clone();
                            move || {
                                // The user may have restored and focused the
                                // window between the probe and this task: only
                                // a window still unfocused is put away.
                                if handle.state::<WindowFocused>().0.load(Ordering::Relaxed) {
                                    return;
                                }
                                let _ = window.unminimize();
                                if window.hide().is_ok() {
                                    handle
                                        .state::<WindowVisible>()
                                        .0
                                        .store(false, Ordering::Relaxed);
                                }
                            }
                        });
                    }
                });

            // Register deep link schemes on Windows/Linux at runtime
            #[cfg(any(windows, target_os = "linux"))]
            {
                let _ = app.deep_link().register_all();
            }

            // If app was started via a sip: or tel: deep link URL, stash the
            // destination — emitting now would race the webview's listener.
            if let Ok(Some(urls)) = app.deep_link().get_current() {
                for u in urls {
                    if let Some(dest) = url::parse_url_prefill(u.as_str()) {
                        if let Ok(mut p) = app.state::<PendingPrefill>().0.lock() {
                            *p = Some(dest);
                        }
                        break;
                    }
                }
            }

            // Handle runtime deep link opening
            let app_handle = app.handle().clone();
            app.deep_link().on_open_url(move |event| {
                for u in event.urls() {
                    if let Some(dest) = url::parse_url_prefill(u.as_str()) {
                        if let Some(window) = app_handle.get_webview_window("main") {
                            if let Some(visible) = app_handle.try_state::<WindowVisible>() {
                                visible.0.store(true, Ordering::Relaxed);
                            }
                            let _ = window.show();
                            let _ = window.set_focus();
                        }
                        let _ = app_handle.emit("url-prefill", dest);
                        break;
                    }
                }
            });

            let handle = app.handle().clone();
            // Opened before the phone so a failure during startup is recorded
            // too, and managed so the Journal section can read it.
            let journal = std::sync::Arc::new(journal::Journal::open(
                &softphone_core::persistence::default_config_dir(),
            ));
            app.manage(journal.clone());
            let host = host::PhoneHost::spawn(handle, journal).map_err(std::io::Error::other)?;
            app.manage(host);
            hotkeys::install(app.handle());
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "main" {
                    on_close_requested(window.app_handle(), api);
                }
            }
            if let tauri::WindowEvent::Focused(focused) = event {
                if window.label() == "main" {
                    window
                        .app_handle()
                        .state::<WindowFocused>()
                        .0
                        .store(*focused, Ordering::Relaxed);
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_snapshot,
            commands::list_accounts,
            commands::save_account,
            commands::delete_account_cmd,
            commands::set_account_enabled,
            commands::place_call,
            commands::list_calls,
            commands::answer,
            commands::reject,
            commands::hangup,
            commands::toggle_mute,
            commands::toggle_hold,
            commands::transfer,
            commands::transfer_consult,
            commands::transfer_complete,
            commands::transfer_cancel,
            commands::send_dtmf,
            commands::audio_devices,
            commands::audio_codecs,
            commands::set_call_audio,
            commands::get_recents,
            commands::clear_history,
            commands::get_contacts,
            commands::add_contact,
            commands::update_contact,
            commands::delete_contact,
            play_keypad_tone,
            take_url_prefill,
            take_hotkey_failures,
            set_shell_strings,
            set_minimize_to_tray,
            commands::get_journal,
            commands::clear_journal,
        ])
        .build(tauri::generate_context!())
        .expect("error while building the Cyphone application")
        .run(|app, event| {
            // Unregister + release the engine before the process exits.
            if let tauri::RunEvent::ExitRequested { .. } = event {
                if let Some(host) = app.try_state::<host::PhoneHost>() {
                    host.shutdown();
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::hide_on_minimize;

    #[test]
    fn minimize_hides_only_with_a_tray_and_the_setting_on() {
        assert!(hide_on_minimize(true, true));
        assert!(!hide_on_minimize(true, false));
        assert!(!hide_on_minimize(false, true));
        assert!(!hide_on_minimize(false, false));
    }
}
