mod sftp_client;
mod ssh_config;
mod transfer;

use transfer::TransferState;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(TransferState::default())
        .invoke_handler(tauri::generate_handler![
            ssh_config::load_ssh_discovery,
            ssh_config::save_custom_profile,
            ssh_config::delete_custom_profile,
            sftp_client::test_ssh_connection,
            sftp_client::list_remote_dir,
            transfer::start_transfer,
            transfer::cancel_transfer,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
