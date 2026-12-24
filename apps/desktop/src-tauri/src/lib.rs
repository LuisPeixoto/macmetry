//! The macmetry desktop shell: it owns the sampler, the history and the alerts, and gives the interface a handful of
//! commands and two events (`snapshot` and `alert`).

mod apps;
mod commands;
mod compact;
mod disk;
mod engine;
mod exporters;
mod fleet;
mod graphics;
mod health;
mod icons;
mod language;
mod menu_image;
mod network;
mod place;
mod quit;
mod scripting;
mod settings;
mod shortcuts;
mod signals;
mod signatures;
mod startup;
mod state;
mod title;
mod tray;
mod widgets;
mod window;

use crate::state::AppState;
use tauri::{Manager, RunEvent, WindowEvent};
use window_vibrancy::NSVisualEffectMaterial;

pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_env("MACMETRY_LOG").unwrap_or_else(|_| "info".into()))
        .init();

    let (state, sampler) = AppState::new();
    let shared = state.shared.clone();

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .manage(state)
        .manage(disk::DiskState::new())
        .manage(apps::AppsState::new())
        .manage(fleet::FleetState::default())
        .manage(exporters::ExportersState::default())
        .manage(icons::IconCache::default())
        .manage(signatures::SignatureCache::default())
        .manage(quit::QuitState::default())
        .manage(quit::QuitAsked::default())
        .manage(graphics::GraphicsState::default())
        .invoke_handler(tauri::generate_handler![
            commands::app_info,
            commands::latest,
            commands::recent,
            commands::core_heat,
            commands::disk_summary,
            commands::daily_energy,
            commands::keeping_awake,
            commands::diagnose,
            commands::usual,
            commands::timeline,
            commands::apps_at,
            commands::compare,
            commands::forecasts,
            commands::export_report,
            commands::battery_history,
            commands::battery_drain,
            commands::query_history,
            commands::history_stats,
            commands::clear_history,
            commands::clear_apps,
            commands::app_history,
            commands::app_growth,
            commands::app_energy,
            commands::set_all_processes,
            commands::export_history,
            commands::get_settings,
            commands::set_settings,
            commands::alert_status,
            commands::active_alerts,
            commands::silence_alert,
            commands::network_latency,
            commands::network_apps,
            commands::stop_network,
            commands::network_connections,
            commands::network_usage,
            commands::network_link,
            commands::peripherals,
            commands::list_shortcuts,
            commands::run_alert_shortcut,
            commands::show_main_window,
            commands::quit_app,
            health::drive_health,
            icons::process_icons,
            signatures::process_signatures,
            quit::quit_plan,
            quit::quit_ask,
            quit::quit_asked,
            quit::quit_answered,
            graphics::gpu_processes,
            graphics::connected_displays,
            apps::apps_installed,
            fleet::fleet_status,
            fleet::fleet_pair_open,
            fleet::fleet_pair_with,
            fleet::fleet_pair_decide,
            fleet::fleet_pair_close,
            fleet::fleet_unpair,
            fleet::fleet_export,
            exporters::exporters_status,
            exporters::exporters_set_header,
            startup::startup_list,
            startup::startup_set,
            startup::startup_open_settings,
            apps::apps_size,
            apps::apps_leftovers,
            apps::apps_plan,
            apps::apps_execute,
            widgets::widgets_move,
            widgets::widgets_unlocked,
            compact::compact_open,
            compact::compact_close,
            quit::quit_execute,
            disk::disk_scan_start,
            disk::disk_scan_cancel,
            disk::disk_scan_status,
            disk::disk_choose_folder,
            disk::disk_folder,
            disk::disk_search,
            disk::disk_locked,
            disk::disk_find,
            disk::disk_files,
            disk::disk_cleanup,
            disk::disk_duplicates_start,
            disk::disk_duplicates_cancel,
            disk::disk_duplicates_status,
            disk::disk_growth,
            disk::disk_history_clear,
            disk::disk_plan,
            disk::disk_execute,
            disk::disk_reveal,
            disk::disk_quick_look,
            disk::disk_open_trash,
            disk::disk_open_full_access,
            disk::disk_activity,
            disk::disk_trace_start,
            disk::disk_trace_stop,
            disk::disk_trace_read,
        ])
        .setup(move |app| {
            let settings = shared.settings.read().clone();
            if let Some(main) = app.get_webview_window("main") {
                window::apply_glass(&main, NSVisualEffectMaterial::Sidebar, None);
            }
            tray::setup(app.handle(), &settings.language)?;
            window::apply_settings(app.handle(), &settings);
            scripting::setup(app.handle());
            engine::spawn(app.handle().clone(), shared.clone(), sampler);
            Ok(())
        })
        .on_window_event(|window, event| {
            // Closing the main window hides it, and macmetry keeps recording and alerting from the menu bar. With that
            // turned off it quits: the popover and the widgets would otherwise keep it running.
            if let (WindowEvent::CloseRequested { api, .. }, "main") = (event, window.label()) {
                let keep = window.app_handle().state::<AppState>().shared.settings.read().keep_running;
                api.prevent_close();
                if keep {
                    let _ = window.hide();
                } else {
                    window.app_handle().exit(0);
                }
            }
            if let (WindowEvent::CloseRequested { .. }, compact::LABEL) = (event, window.label()) {
                compact::remember(window.app_handle());
            }
            // Closing the widgets would only lose them until the next start; it locks them instead.
            if let (WindowEvent::CloseRequested { api, .. }, widgets::LABEL) = (event, window.label()) {
                api.prevent_close();
                widgets::set_unlocked(window.app_handle(), false);
            }
        })
        .build(tauri::generate_context!())
        .expect("macmetry could not start");

    app.run(|app, event| match event {
        // Clicking the Dock icon brings the window back.
        RunEvent::Reopen { .. } => window::show_main(app),
        RunEvent::Exit => {
            widgets::remember(app);
            compact::remember(app);
            app.state::<AppState>().shared.stop.store(true, std::sync::atomic::Ordering::Relaxed);
            app.state::<disk::DiskState>().shut_down();
        }
        _ => {}
    });
}
