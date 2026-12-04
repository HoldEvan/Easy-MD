//! EasyMD 入口：命令注册 + 自定义资源协议。
//! emdasset://vault/<percent-encoded 相对路径> —— 只允许读当前 vault 内文件。

mod commands;
mod config;
mod index;
mod image_upload;
mod mcp;
mod share;
mod state;
mod webdav;

use std::path::{Component, Path, PathBuf};
use tauri::Manager;

pub fn run() {
    let builder = tauri::Builder::default();
    // macOS 文档打开由 AppKit 的 Opened 事件交付，不一定出现在 argv。
    // single-instance 插件会在第二个进程进入 Tauri run loop 前转发 argv 并退出，
    // 从而吞掉 AppleEvent；macOS 交由 LaunchServices/Tauri 原生复用进程处理。
    #[cfg(not(target_os = "macos"))]
    let builder = builder.plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
        use tauri::Emitter;
        if let Some(w) = app.get_webview_window("main") {
            let _ = w.unminimize();
            let _ = w.set_focus();
        }
        if let Some(file) = args.iter().skip(1).rev().find(|a| {
            let l = a.to_lowercase();
            l.ends_with(".md") || l.ends_with(".markdown") || l.ends_with(".canvas")
        }) {
            let _ = app.emit("os-open-file", file.clone());
        }
    }));
    builder
        .plugin(tauri_plugin_dialog::init())
        .manage(state::AppState::default())
        .manage(share::ShareState::default())
        .register_uri_scheme_protocol("emdasset", |ctx, request| {
            serve_asset(ctx.app_handle(), &request.uri().to_string())
        })
        .setup(|app| {
            #[cfg(target_os = "macos")]
            {
                use tauri::menu::{Menu, MenuItem};
                let menu = Menu::default(app.handle())?;
                let chinese = system_locale_is_chinese();
                let devtools = MenuItem::with_id(
                    app,
                    "open-devtools",
                    if chinese { "打开 DevTools" } else { "Open DevTools" },
                    true,
                    Some("CmdOrCtrl+Alt+I"),
                )?;
                // Tauri 的 macOS 默认菜单第一项是应用菜单，首个子项为 About。
                let app_menu = menu
                    .items()?
                    .into_iter()
                    .next()
                    .and_then(|item| item.as_submenu().cloned())
                    .ok_or_else(|| std::io::Error::other("Missing macOS application menu"))?;
                app_menu.set_text("EasyMD")?;
                if let Some(about) = app_menu.items()?.into_iter().next() {
                    if let Some(about) = about.as_predefined_menuitem() {
                        about.set_text(if chinese { "关于 EasyMD" } else { "About EasyMD" })?;
                    }
                }
                app_menu.insert(&devtools, 1)?;
                app.set_menu(menu)?;
                app.on_menu_event(|app, event| {
                    if event.id().as_ref() == "open-devtools" {
                        if let Some(window) = app.get_webview_window("main") {
                            let _ = window.show();
                            let _ = window.set_focus();
                            window.open_devtools();
                        }
                    }
                });
            }
            // 冷启动文件关联可能通过 argv 交付（所有桌面平台），先排队给前端读取；
            // macOS 已运行时的文档打开另由 RunEvent::Opened 处理。
            let st = app.state::<state::AppState>();
            if let Some(file) = std::env::args().skip(1).rev().find(|a| {
                let l = a.to_lowercase();
                l.ends_with(".md") || l.ends_with(".markdown") || l.ends_with(".canvas")
            }) {
                if let Ok(mut pf) = st.pending_file.lock() {
                    *pf = Some(file);
                }
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::vault::list_vaults,
            commands::vault::open_vault,
            commands::vault::create_vault,
            commands::vault::close_vault,
            commands::vault::forget_vault,
            commands::fsops::read_text_file,
            commands::fsops::write_text_file,
            commands::fsops::detect_file_encoding,
            commands::fsops::write_text_file_as,
            commands::fsops::path_exists,
            commands::fsops::list_dir,
            commands::fsops::create_note,
            commands::fsops::create_folder,
            commands::fsops::rename_path,
            commands::fsops::delete_path,
            commands::fsops::save_image,
            commands::fsops::write_external,
            commands::search::search_files,
            commands::search::search_content,
            commands::search::search_by_tag,
            commands::index_cmd::rebuild_index,
            commands::index_cmd::get_all_notes,
            commands::index_cmd::get_tags,
            commands::index_cmd::get_backlinks,
            commands::index_cmd::resolve_link,
            image_upload::image_upload_get_config,
            image_upload::image_upload_save_config,
            image_upload::image_upload,
            image_upload::image_upload_test,
            commands::settings::get_settings,
            commands::settings::save_settings,
            commands::settings::get_config_dirs,
            commands::settings::get_vault_root,
            commands::mcp_cmd::mcp_test,
            commands::mcp_cmd::mcp_sync,
            commands::settings::snippet_files,
            commands::settings::read_snippet_file,
            commands::settings::create_snippet_file,
            commands::settings::delete_snippet_file,
            commands::os_open::get_pending_file,
            commands::os_open::open_path_from_os,
            commands::os_open::open_as_temp,
            commands::os_open::register_context_menu,
            commands::os_open::unregister_context_menu,
            commands::os_open::open_default_apps_settings,
            commands::os_open::open_external_url,
            commands::fsops::import_files,
            commands::fsops::read_external_binary,
            commands::fsops::file_metadata,
            commands::extimg::fetch_external_image,
            commands::fsops::list_all_files_with_mtime,
            commands::fsops::reveal_in_file_manager,
            commands::fsops::duplicate_file,
            commands::fsops::delete_files,
            commands::ai::ai_chat,
            commands::ai::ai_list_models,
            webdav::webdav_get_config,
            webdav::webdav_save_config,
            webdav::webdav_test,
            webdav::webdav_backup,
            share::share_status,
            share::share_start,
            share::share_stop,
            share::share_export_static,
        ])
        .build(tauri::generate_context!())
        .expect("EasyMD 启动失败")
        .run(|app, event| {
            if matches!(&event, tauri::RunEvent::Exit) {
                let _ = app.state::<share::ShareState>().stop();
            }
            // macOS：访达「用 EasyMD 打开」不经过命令行参数，而是投递 RunEvent::Opened。
            // 前端挂载完成前收到的路径写进 pending_file（由 get_pending_file 取走）；
            // 前端就绪后直接 emit，交给 onOsOpenFile 处理。
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Opened { urls } = &event {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.unminimize();
                    let _ = window.show();
                    let _ = window.set_focus();
                }
                let st = app.state::<state::AppState>();
                let ready = st.frontend_ready.load(std::sync::atomic::Ordering::Acquire);
                for url in urls {
                    let Ok(path) = url.to_file_path() else {
                        continue;
                    };
                    let path = path.to_string_lossy().to_string();
                    if !is_openable(&path) {
                        continue;
                    }
                    if ready {
                        use tauri::Emitter;
                        let _ = app.emit("os-open-file", path);
                    } else if let Ok(mut pf) = st.pending_file.lock() {
                        *pf = Some(path);
                    }
                }
            }
            let _ = (&app, &event);
        });
}

fn system_locale_is_chinese() -> bool {
    ["LC_ALL", "LANG", "AppleLocale"]
        .into_iter()
        .filter_map(|key| std::env::var(key).ok())
        .any(|value| value.to_ascii_lowercase().starts_with("zh"))
}

/// 只接受 EasyMD 能打开的后缀（仅 macOS 的 RunEvent::Opened 通路使用）
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn is_openable(path: &str) -> bool {
    let l = path.to_lowercase();
    l.ends_with(".md") || l.ends_with(".markdown") || l.ends_with(".canvas")
}

fn serve_asset(app: &tauri::AppHandle, uri: &str) -> tauri::http::Response<Vec<u8>> {
    use tauri::http::{Response, StatusCode};
    let not_found = || {
        Response::builder()
            .status(StatusCode::NOT_FOUND)
            .body(Vec::new())
            .unwrap()
    };

    // Windows/Android：Tauri 将自定义协议映射为 http(s)://emdasset.localhost；
    // 其他平台为 emdasset://localhost。两种前缀都接受（大小写容错）。
    // 还原后的 URI 形如 emdasset://localhost/<vault|external>/…
    let uri_lower = uri.to_lowercase();
    let rest = match [
        "http://emdasset.localhost/",
        "https://emdasset.localhost/",
        "emdasset://localhost/",
        "emdasset://",
    ]
    .iter()
    .find_map(|p| {
        uri_lower
            .strip_prefix(p)
            .map(|r| &uri[uri.len() - r.len()..])
    }) {
        Some(r) => r,
        None => return not_found(),
    };

    // external/<hash>.<ext>：外链图片代理缓存（app 配置目录，不依赖 vault）
    if let Some(name) = rest.strip_prefix("external/") {
        let ok = !name.is_empty()
            && !name.contains('/')
            && !name.contains('\\')
            && name.contains('.')
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-');
        if !ok {
            return not_found();
        }
        let full = crate::config::config_dir(app)
            .join("external_cache")
            .join(name);
        return match std::fs::read(&full) {
            Ok(b) => {
                let mime = mime_of(name.rsplit('.').next().unwrap_or(""));
                Response::builder()
                    .header("Content-Type", mime)
                    .header("Cache-Control", "max-age=86400")
                    .body(b)
                    .unwrap()
            }
            Err(_) => not_found(),
        };
    }

    let rest = match rest.strip_prefix("vault/") {
        Some(r) => r,
        None => return not_found(),
    };
    let rel = percent_encoding::percent_decode_str(rest)
        .decode_utf8_lossy()
        .to_string();

    // 相对路径安全校验（拒绝绝对路径与 .. 穿越）
    let rel_path = Path::new(&rel);
    if rel_path.is_absolute()
        || rel_path.components().any(|c| {
            matches!(
                c,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        })
    {
        return not_found();
    }

    let state = app.state::<state::AppState>();
    let guard = match state.vault.lock() {
        Ok(g) => g,
        Err(_) => return not_found(),
    };
    let vc = match guard.as_ref() {
        Some(vc) => vc,
        None => return not_found(),
    };
    let full: PathBuf = vc.root.join(rel_path);
    if !full.starts_with(&vc.root) {
        return not_found();
    }

    // 大小写不敏感二次校验（Windows 路径 join 后仍需确认未越界）
    let root_lower = vc.root.to_string_lossy().to_lowercase();
    let full_lower = full.to_string_lossy().to_lowercase();
    if !full_lower.starts_with(&root_lower) {
        return not_found();
    }

    // 双重编码防御：webview 偶发把已编码 URL 再编码一次（% → %25），解码失败时重试
    let mut bytes = std::fs::read(&full).ok();
    if bytes.is_none() && rest.contains('%') {
        let rel2 = percent_encoding::percent_decode_str(&rel)
            .decode_utf8_lossy()
            .to_string();
        if !rel2.is_empty() && !rel2.contains("..") && !Path::new(&rel2).is_absolute() {
            bytes = std::fs::read(vc.root.join(rel2.replace('\\', "/"))).ok();
        }
    }

    // 临时文件模式：库根是 config_dir/temp，被打开的 md 却来自别的目录，
    // 它引用的相对图片留在原目录。库内落空时以只读方式回退到原目录取。
    // 只读原目录、且拒绝越界，绝不写回。
    let mut served_ext: Option<String> = None;
    if bytes.is_none() {
        if let Some(asset_root) = vc.asset_root.as_deref() {
            let cand = asset_root.join(rel_path);
            let root_l = asset_root.to_string_lossy().to_lowercase();
            let ext = cand
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_lowercase();
            let is_image = [
                "png", "jpg", "jpeg", "gif", "webp", "svg", "bmp", "ico", "avif",
            ]
            .contains(&ext.as_str());
            let canonical_root = asset_root.canonicalize().ok();
            let canonical_cand = cand.canonicalize().ok();
            let contained = canonical_root
                .as_ref()
                .zip(canonical_cand.as_ref())
                .is_some_and(|(root, file)| file.starts_with(root));
            if is_image && contained && cand.to_string_lossy().to_lowercase().starts_with(&root_l) {
                if let Ok(b) = std::fs::read(&cand) {
                    served_ext = Some(ext);
                    bytes = Some(b);
                }
            }
        }
    }

    let bytes = match bytes {
        Some(b) => b,
        None => return not_found(),
    };
    let ext = served_ext.unwrap_or_else(|| {
        full.extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_string()
    });
    let mime = mime_of(&ext);
    Response::builder()
        .header("Content-Type", mime)
        .header("Cache-Control", "max-age=300")
        .body(bytes)
        .unwrap()
}

fn mime_of(ext: &str) -> &'static str {
    match ext.to_lowercase().as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "bmp" => "image/bmp",
        "ico" => "image/x-icon",
        "avif" => "image/avif",
        "pdf" => "application/pdf",
        _ => "application/octet-stream",
    }
}
