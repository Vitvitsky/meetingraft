#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    meetingraft_desktop::builder()
        .run(tauri::generate_context!())
        .expect("Не удалось запустить MeetingRaft Desktop");
}
