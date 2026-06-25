//! forge desktop shell.
//!
//! A thin Tauri 2 wrapper that loads the shared `apps/web` build in a native
//! window. Per the project invariant the desktop app never forks the UI — the
//! native niceties below are additive and surfaced to the same web frontend,
//! which feature-detects Tauri at runtime (see `apps/web/src/lib/desktop.ts`):
//!
//! * **System tray** — show/hide the window, check for updates, quit.
//! * **Native notifications** — assignment/mention toasts, raised by the
//!   frontend through the notification plugin's global JS API.
//! * **Deep links** — `forge://issue/<wid>/<pid>/<iid>` focuses the app and
//!   navigates to the issue. A second launch is funneled into the running
//!   instance (single-instance) and its URL forwarded to the frontend.
//! * **Auto-update** — checks a GitHub-Releases-backed updater endpoint on
//!   startup and on demand from the tray (see `tauri.conf.json` › updater).

use tauri::{Emitter, Manager};

/// Event name the frontend listens on to navigate in response to a deep link.
const DEEP_LINK_EVENT: &str = "forge://deep-link";
/// Event name the frontend listens on when a newer version is available.
const UPDATE_AVAILABLE_EVENT: &str = "forge://update-available";

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let mut builder = tauri::Builder::default();

    // single-instance MUST be the first plugin. On a second launch it forwards
    // argv (which carries the deep-link URL on Windows/Linux) to the running
    // instance, focuses the window, and re-emits the link instead of spawning a
    // duplicate process.
    #[cfg(desktop)]
    {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            focus_main_window(app);
            forward_deep_links_from_argv(app, &argv);
        }));
    }

    builder = builder
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_deep_link::init());

    #[cfg(desktop)]
    {
        builder = builder.plugin(tauri_plugin_updater::Builder::new().build());
    }

    builder
        .setup(|app| {
            #[cfg(desktop)]
            {
                build_tray(app.handle())?;
                register_deep_links(app);
                spawn_update_check(app.handle().clone(), false);
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running forge desktop application");
}

/// Show, unminimize, and focus the main window (or do nothing if it's gone).
fn focus_main_window<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
    }
}

/// Pull any `forge://…` URLs out of a process argv and forward them to the
/// frontend. Used for the single-instance re-launch path.
fn forward_deep_links_from_argv<R: tauri::Runtime>(app: &tauri::AppHandle<R>, argv: &[String]) {
    let urls: Vec<&String> = argv.iter().filter(|a| a.starts_with("forge://")).collect();
    if !urls.is_empty() {
        let _ = app.emit(DEEP_LINK_EVENT, urls);
    }
}

/// Build the system-tray icon, its menu, and event handlers.
#[cfg(desktop)]
fn build_tray<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> tauri::Result<()> {
    use tauri::menu::{MenuBuilder, MenuItemBuilder};
    use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

    let show = MenuItemBuilder::with_id("show", "Show forge").build(app)?;
    let check_updates =
        MenuItemBuilder::with_id("check_updates", "Check for Updates…").build(app)?;
    let quit = MenuItemBuilder::with_id("quit", "Quit forge").build(app)?;
    let menu = MenuBuilder::new(app)
        .items(&[&show, &check_updates, &quit])
        .build()?;

    let mut tray = TrayIconBuilder::with_id("forge-tray")
        .tooltip("forge")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "show" => focus_main_window(app),
            "check_updates" => spawn_update_check(app.clone(), true),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            // Left-click toggles the window into focus, matching platform norms.
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                focus_main_window(tray.app_handle());
            }
        });

    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

/// Register the `forge://` scheme at runtime (needed for dev builds and Linux)
/// and forward every opened URL to the frontend. Links that arrive while the
/// app is already running come through here.
#[cfg(desktop)]
fn register_deep_links<R: tauri::Runtime>(app: &tauri::App<R>) {
    use tauri_plugin_deep_link::DeepLinkExt;

    // Best-effort: on a packaged build the OS already knows the scheme; this is
    // what makes `tauri dev` and Linux pick it up too.
    let _ = app.deep_link().register_all();

    let handle = app.handle().clone();
    app.deep_link().on_open_url(move |event| {
        let urls: Vec<String> = event.urls().iter().map(|u| u.to_string()).collect();
        let _ = handle.emit(DEEP_LINK_EVENT, urls);
    });
}

/// Run an update check. When `install` is true and an update is found, download,
/// install, and relaunch; otherwise just emit [`UPDATE_AVAILABLE_EVENT`] so the
/// frontend can surface a non-blocking prompt. Entirely best-effort: any error
/// (no endpoint configured, offline, unsigned local build) is logged and
/// swallowed so it never disrupts the app.
#[cfg(desktop)]
fn spawn_update_check<R: tauri::Runtime>(app: tauri::AppHandle<R>, install: bool) {
    use tauri_plugin_updater::UpdaterExt;

    tauri::async_runtime::spawn(async move {
        let updater = match app.updater() {
            Ok(u) => u,
            Err(e) => {
                log::debug!("updater unavailable: {e}");
                return;
            }
        };
        match updater.check().await {
            Ok(Some(update)) => {
                let version = update.version.clone();
                if install {
                    log::info!("installing update {version}");
                    if let Err(e) = update.download_and_install(|_, _| {}, || {}).await {
                        log::warn!("update install failed: {e}");
                        return;
                    }
                    app.restart();
                } else {
                    log::info!("update available: {version}");
                    let _ = app.emit(UPDATE_AVAILABLE_EVENT, version);
                }
            }
            Ok(None) => log::debug!("no update available"),
            Err(e) => log::debug!("update check failed: {e}"),
        }
    });
}
