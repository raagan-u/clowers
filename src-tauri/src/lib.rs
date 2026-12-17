mod git;

use clowers_collector::{CollectorUpdate, DEFAULT_COLLECTOR_ADDR, RecordingState, serve};
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};
use tokio::{net::TcpListener, sync::mpsc};

const CONNECTION_STATUS_EVENT: &str = "clowers://connection-status";
const RUNTIME_EVENT: &str = "clowers://runtime-event";

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ConnectionStatus {
    connected: bool,
    client_count: usize,
}

#[tauri::command]
fn start_recording(recording: State<'_, RecordingState>) {
    recording.start();
}

#[tauri::command]
fn stop_recording(recording: State<'_, RecordingState>) {
    recording.stop();
}

#[tauri::command]
fn inspect_repository(path: String) -> Result<git::RepositoryContext, String> {
    git::inspect_repository(&path)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let recording = RecordingState::default();

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(recording.clone())
        .invoke_handler(tauri::generate_handler![
            start_recording,
            stop_recording,
            inspect_repository
        ])
        .setup(move |app| {
            start_collector(app.handle().clone(), recording.clone());
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

fn start_collector(app: AppHandle, recording: RecordingState) {
    tauri::async_runtime::spawn(async move {
        let listener = match TcpListener::bind(DEFAULT_COLLECTOR_ADDR).await {
            Ok(listener) => listener,
            Err(error) => {
                eprintln!("failed to bind collector at {DEFAULT_COLLECTOR_ADDR}: {error}");
                return;
            }
        };
        let (updates_tx, mut updates_rx) = mpsc::channel(1_024);
        let collector_recording = recording.clone();

        tauri::async_runtime::spawn(async move {
            if let Err(error) = serve(listener, updates_tx, collector_recording).await {
                eprintln!("collector stopped: {error}");
            }
        });

        let mut client_count = 0usize;

        while let Some(update) = updates_rx.recv().await {
            match update {
                CollectorUpdate::ClientConnected => {
                    client_count += 1;
                    emit_connection_status(&app, client_count);
                }
                CollectorUpdate::RuntimeEvent(event) => {
                    let _ = app.emit(RUNTIME_EVENT, event);
                }
                CollectorUpdate::ClientDisconnected => {
                    client_count = client_count.saturating_sub(1);
                    if client_count == 0 {
                        recording.stop();
                    }
                    emit_connection_status(&app, client_count);
                }
            }
        }
    });
}

fn emit_connection_status(app: &AppHandle, client_count: usize) {
    let _ = app.emit(
        CONNECTION_STATUS_EVENT,
        ConnectionStatus {
            connected: client_count > 0,
            client_count,
        },
    );
}
