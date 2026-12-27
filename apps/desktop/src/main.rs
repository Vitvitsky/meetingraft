#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    meetingraft_desktop::builder()
        .build(tauri::generate_context!())
        .expect("Не удалось запустить MeetingRaft Desktop")
        .run(|app, event| match event {
            tauri::RunEvent::WindowEvent {
                event: tauri::WindowEvent::CloseRequested { api, .. },
                ..
            } if meetingraft_desktop::stop_before_exit(app) => api.prevent_close(),
            tauri::RunEvent::ExitRequested { api, .. }
                if meetingraft_desktop::stop_before_exit(app) =>
            {
                api.prevent_exit()
            }
            _ => {}
        });
}
