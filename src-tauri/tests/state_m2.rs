//! M2 集成测试：真实机器扫描、手动源、255 守卫、覆盖持久化、增量新鲜度、启动与图标。
//! 对应 `docs/roadmap.md` M2 验收标准。

use riffle_core::{ItemKind, Settings, UsageStats};
use riffle_lib::scan;
use riffle_lib::state::AppState;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// 生成一个只扫描测试目录的状态：关闭全部内置来源，避免测试触发真实开始菜单 / UWP 扫描。
fn manual_only_state(data_dir: &Path) -> AppState {
    let state = AppState::load(data_dir.to_path_buf());
    let mut settings: Settings = state.settings();
    settings.sources.start_menu_user = false;
    settings.sources.start_menu_system = false;
    settings.sources.desktop = false;
    settings.sources.uwp = false;
    state.update_settings(settings).unwrap();
    state
}

fn write_file(dir: &Path, name: &str, content: &str) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, content).unwrap();
    path
}

fn item_id_by_source(state: &AppState, source_id: &str) -> String {
    let list = state.list_items(None, 0, 10_000);
    list.items
        .into_iter()
        .find(|v| v.item.source_id == source_id)
        .unwrap_or_else(|| panic!("no item for source {source_id}"))
        .item
        .id
}

#[test]
fn real_machine_scan_start_menu_and_uwp() {
    let dir = tempfile::tempdir().unwrap();
    let state = AppState::load(dir.path().to_path_buf());
    let report = state.rescan(None, true).unwrap();
    println!("scanned sources: {:?}", report.scanned_sources);

    let sources = state.list_sources();
    for s in &sources {
        println!(
            "source {:<22} enabled={:<5} count={}",
            s.id, s.enabled, s.item_count
        );
    }

    let list = state.list_items(None, 0, 100_000);
    println!("effective items: {}", list.total);

    // 所有 builtin 来源都被扫描
    assert!(report
        .scanned_sources
        .contains(&"start-menu-user".to_string()));
    assert!(report
        .scanned_sources
        .contains(&"start-menu-system".to_string()));
    assert!(report.scanned_sources.contains(&"uwp".to_string()));

    // 条目应有内容、ID 不重复、名称合法
    assert!(list.total > 0, "real machine scan returned no items");
    let mut ids = HashSet::new();
    for view in &list.items {
        assert!(
            ids.insert(view.item.id.clone()),
            "duplicate id {}",
            view.item.id
        );
        assert!(
            view.item.names.is_valid(),
            "invalid names for {:?}",
            view.item.names
        );
    }

    let shortcuts: Vec<_> = list
        .items
        .iter()
        .filter(|v| v.item.kind == ItemKind::Shortcut)
        .collect();
    let uwp: Vec<_> = list
        .items
        .iter()
        .filter(|v| v.item.kind == ItemKind::Uwp)
        .collect();
    println!("shortcuts: {}, uwp: {}", shortcuts.len(), uwp.len());
    for v in shortcuts.iter().take(8) {
        println!(
            "  [lnk] zh={:?} en={:?} target={}",
            v.item.names.zh, v.item.names.en, v.item.location
        );
    }
    for v in uwp.iter().take(8) {
        println!(
            "  [uwp] zh={:?} en={:?} aumid={}",
            v.item.names.zh, v.item.names.en, v.item.target
        );
    }

    // 开始菜单短链的目标必须是真实存在的 .lnk（失效短链已被剔除）
    assert!(
        !shortcuts.is_empty(),
        "expected start menu shortcuts on this machine"
    );
    for v in &shortcuts {
        assert!(
            Path::new(&v.item.location).exists(),
            "shortcut location missing: {}",
            v.item.location
        );
        assert_eq!(v.item.target, v.item.location);
    }

    // UWP 条目应带 AUMID（含 '!'），且 location 为 shell:AppsFolder 路径
    for v in &uwp {
        assert!(v.item.target.contains('!'), "bad aumid {}", v.item.target);
        assert!(v.item.location.starts_with("shell:AppsFolder\\"));
    }

    // 对真实条目提取图标：至少一个普通快捷方式可以拿到 PNG data URL
    if let Some(first) = list.items.iter().find(|v| v.item.kind != ItemKind::Uwp) {
        let icon = state.get_icon(&first.item.id).unwrap();
        println!(
            "icon for {}: {:?}",
            first.item.names.original,
            icon.as_ref().map(|s| s.len())
        );
        assert!(
            icon.is_some(),
            "icon extraction failed for {}",
            first.item.names.original
        );
        assert!(icon.unwrap().starts_with("data:image/png;base64,"));
    }
    if let Some(first_uwp) = uwp.first() {
        let icon = state.get_icon(&first_uwp.item.id).unwrap();
        println!(
            "uwp icon for {}: {:?}",
            first_uwp.item.names.original,
            icon.as_ref().map(|s| s.len())
        );
        assert!(
            icon.is_some(),
            "UWP icon extraction failed for {}",
            first_uwp.item.target
        );
    }
}

#[test]
fn manual_sources_preview_and_force_add() {
    let data = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();

    let big = work.path().join("big");
    fs::create_dir(&big).unwrap();
    for i in 0..300 {
        fs::write(big.join(format!("track{i:03}.cmd")), "@echo off\r\n").unwrap();
    }

    let state = manual_only_state(data.path());

    // 预扫描：>255 → 计到 256 停并 overflow
    let preview = state.preview_folder(&big.to_string_lossy(), true).unwrap();
    assert!(preview.overflow);
    assert_eq!(preview.count, 256);
    assert_eq!(preview.count, scan::FOLDER_PREVIEW_LIMIT);

    // 未确认 → 拒绝，且不留下半成品源
    let err = state
        .add_source_folder(&big.to_string_lossy(), true, false)
        .unwrap_err();
    assert!(err.starts_with("ERR_FOLDER_TOO_MANY"), "err = {err}");
    assert!(state.settings().manual_sources.is_empty());
    assert!(state.list_sources().iter().all(|s| s.builtin));

    // 确认后强制添加：全部 300 个条目都进入索引
    let folder_info = state
        .add_source_folder(&big.to_string_lossy(), true, true)
        .unwrap();
    assert_eq!(folder_info.source_type, "folder");
    assert_eq!(folder_info.item_count, 300);
    let list = state.list_items(None, 0, 10_000);
    assert_eq!(list.total, 300);

    // 添加单个文件（文件才是首要目的）
    let song = write_file(work.path(), "青花瓷.cmd", "@echo off\r\n");
    let file_info = state.add_source_file(&song.to_string_lossy()).unwrap();
    assert_eq!(file_info.source_type, "file");
    assert_eq!(file_info.item_count, 1);

    // 拼音首字母 qhc / 全拼 qinghuaci 都能命中
    for q in ["qhc", "qinghuaci", "青花瓷"] {
        let resp = state.search(q, 42);
        assert_eq!(resp.seq, 42);
        assert!(
            resp.results
                .iter()
                .any(|h| h.item.source_id == file_info.id),
            "query {q} should find 青花瓷"
        );
    }

    // 同路径重复添加是幂等的
    let again = state.add_source_file(&song.to_string_lossy()).unwrap();
    assert_eq!(again.id, file_info.id);
    assert_eq!(state.settings().manual_sources.len(), 2);

    // 不存在的文件 / 不可打开的文件被拒绝
    let missing_err = state
        .add_source_file(&work.path().join("nope.cmd").to_string_lossy())
        .unwrap_err();
    assert!(
        missing_err.starts_with("ERR_PATH_NOT_FOUND"),
        "err = {missing_err}"
    );
    let unknown = work.path().join("data.riffle-unknown");
    fs::write(&unknown, b"x").unwrap();
    let unknown_err = state
        .add_source_file(&unknown.to_string_lossy())
        .unwrap_err();
    assert!(
        unknown_err.starts_with("ERR_NOT_LAUNCHABLE"),
        "err = {unknown_err}"
    );

    // 删除文件夹源
    state.remove_source(&folder_info.id).unwrap();
    assert_eq!(state.list_items(None, 0, 10_000).total, 1);
    assert_eq!(state.settings().manual_sources.len(), 1);
    let missing_source = state.remove_source(&folder_info.id).unwrap_err();
    assert!(missing_source.starts_with("ERR_SOURCE_NOT_FOUND"));
}

#[test]
fn overrides_persist_and_freshness_skips_unchanged_sources() {
    let data = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let file = write_file(work.path(), "hello.cmd", "@echo off\r\n");

    let state = manual_only_state(data.path());
    let info = state.add_source_file(&file.to_string_lossy()).unwrap();
    let id = item_id_by_source(&state, &info.id);

    // 改名 + 别名
    let detail = state
        .update_item_names(
            &id,
            " 测试应用 ",
            "Test App",
            &["cs".into(), "测试".into(), "cs".into()],
        )
        .unwrap();
    assert_eq!(detail.item.names.zh.as_deref(), Some("测试应用"));
    assert_eq!(detail.item.names.en.as_deref(), Some("Test App"));
    assert_eq!(detail.item.names.aliases, vec!["cs", "测试"]);
    assert_eq!(detail.pinyin_full.as_deref(), Some("ceshiyingyong"));
    assert_eq!(detail.pinyin_initials.as_deref(), Some("csyy"));
    assert!(detail.enabled);

    // 通过中文首字母 / 英文 / 别名都能搜到
    for q in ["csyy", "test app", "cs"] {
        let hits = state.search(q, 1).results;
        assert_eq!(hits[0].item.id, id, "query {q}");
    }

    // 校验：中英文名不能同时为空
    let err = state.update_item_names(&id, "  ", "", &[]).unwrap_err();
    assert!(err.starts_with("ERR_NAME_EMPTY"), "err = {err}");

    // 禁用后从搜索中消失，但仍在应用列表里
    state.set_item_enabled(&id, false).unwrap();
    assert!(state.search("测试", 1).results.is_empty());
    let view = state
        .list_items(Some("测试应用"), 0, 10)
        .items
        .into_iter()
        .next()
        .unwrap();
    assert!(!view.enabled);

    // 持久化文件存在
    assert!(data.path().join("overrides.json").exists());
    assert!(data.path().join("items.cache.json").exists());
    assert!(data.path().join("settings.json").exists());

    // “重启”：重新加载同一数据目录
    drop(state);
    let state2 = AppState::load(data.path().to_path_buf());
    let view = state2
        .list_items(Some("测试应用"), 0, 10)
        .items
        .into_iter()
        .next()
        .unwrap();
    assert_eq!(view.item.id, id);
    assert_eq!(view.item.names.en.as_deref(), Some("Test App"));
    assert!(!view.enabled);
    assert!(state2.search("测试", 1).results.is_empty());

    // 重新启用并验证改名保留
    state2.set_item_enabled(&id, true).unwrap();
    assert_eq!(state2.search("test", 1).results[0].item.id, id);

    // 来源未变化：force=false 不重扫任何来源
    let report = state2.rescan(None, false).unwrap();
    assert!(
        report.scanned_sources.is_empty(),
        "unchanged source rescanned: {:?}",
        report.scanned_sources
    );

    // 修改文件 → 指纹变化 → 只重扫该手动源，且用户改名保留
    fs::write(&file, "@echo off\r\necho changed content\r\n").unwrap();
    let report = state2.rescan(None, false).unwrap();
    assert_eq!(report.scanned_sources, vec![info.id.clone()]);
    let detail = state2.get_item_detail(&id).unwrap();
    assert_eq!(detail.item.names.zh.as_deref(), Some("测试应用"));
    assert_eq!(detail.item.names.en.as_deref(), Some("Test App"));
}

#[test]
fn folder_source_freshness_and_filter_update() {
    let data = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let folder = work.path().join("docs");
    fs::create_dir(&folder).unwrap();
    write_file(&folder, "a.cmd", "@echo off\r\n");
    write_file(&folder, "b.bat", "@echo off\r\n");

    let state = manual_only_state(data.path());
    let info = state
        .add_source_folder(&folder.to_string_lossy(), true, false)
        .unwrap();
    assert_eq!(info.item_count, 2);
    assert_eq!(state.list_items(None, 0, 100).total, 2);

    // 未变化不重扫
    assert!(state
        .rescan(None, false)
        .unwrap()
        .scanned_sources
        .is_empty());

    // 文件夹新增文件 → 目录 mtime 变化 → 只重扫该源
    write_file(&folder, "c.cmd", "@echo off\r\n");
    let report = state.rescan(None, false).unwrap();
    assert_eq!(report.scanned_sources, vec![info.id.clone()]);
    assert_eq!(
        state
            .list_sources()
            .iter()
            .find(|s| s.id == info.id)
            .unwrap()
            .item_count,
        3
    );

    // 更新扩展名过滤 → 强制重扫，只保留 .bat
    let updated = state
        .update_source(
            &info.id,
            riffle_lib::state::SourcePatch {
                include_ext: Some(vec!["BAT".into()]),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(updated.include_ext, vec![".bat"]);
    assert_eq!(updated.item_count, 1);
    assert_eq!(state.list_items(None, 0, 100).total, 1);

    // 禁用来源 → 条目消失；重新启用 → 使用缓存立即恢复（不重扫）
    state
        .update_source(
            &info.id,
            riffle_lib::state::SourcePatch {
                enabled: Some(false),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(state.list_items(None, 0, 100).total, 0);
    state
        .update_source(
            &info.id,
            riffle_lib::state::SourcePatch {
                enabled: Some(true),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(state.list_items(None, 0, 100).total, 1);

    // 内置来源不允许通过 update_source 修改
    let err = state
        .update_source("start-menu-user", Default::default())
        .unwrap_err();
    assert!(err.starts_with("ERR_BUILTIN_SOURCE"));
}

#[test]
fn launch_failure_returns_readable_error_and_records_nothing() {
    let data = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let file = write_file(work.path(), "gone.cmd", "@echo off\r\n");

    let state = manual_only_state(data.path());
    let info = state.add_source_file(&file.to_string_lossy()).unwrap();
    let id = item_id_by_source(&state, &info.id);

    // 文件被删除后启动应失败
    fs::remove_file(&file).unwrap();
    let err = state.launch_item(&id).unwrap_err();
    assert!(err.starts_with("ERR_LAUNCH_FAILED"), "err = {err}");
    assert!(
        !data.path().join("usage.json").exists(),
        "failed launch must not record usage"
    );
    let hits = state.search("", 1).results;
    let hit = hits.iter().find(|h| h.item.id == id).unwrap();
    assert_eq!(hit.frecency_bonus, 0.0);

    // 不存在的条目
    let err = state.launch_item("itm_does_not_exist").unwrap_err();
    assert!(err.starts_with("ERR_ITEM_NOT_FOUND"));
}

#[test]
fn launch_success_runs_file_and_records_usage() {
    let data = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let marker = work.path().join("marker.txt");
    let bat = write_file(
        work.path(),
        "run.cmd",
        &format!("@echo launched> \"{}\"\r\n", marker.display()),
    );

    let state = manual_only_state(data.path());
    let info = state.add_source_file(&bat.to_string_lossy()).unwrap();
    let id = item_id_by_source(&state, &info.id);

    state.launch_item(&id).unwrap();

    // 等待被启动的 cmd 脚本写出标记文件
    let start = Instant::now();
    while !marker.exists() && start.elapsed() < Duration::from_secs(8) {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(marker.exists(), "launched .cmd file did not execute");
    let content = fs::read_to_string(&marker).unwrap();
    assert!(content.contains("launched"));

    // usage.json 记录一次启动
    let usage_path = data.path().join("usage.json");
    assert!(usage_path.exists());
    let usage: UsageStats =
        serde_json::from_str(&fs::read_to_string(&usage_path).unwrap()).unwrap();
    let entry = usage.items.get(&id).unwrap();
    assert_eq!(entry.count, 1);
    assert!(entry.last_used > 0);

    // 重启后 frecency 仍生效
    drop(state);
    let state2 = AppState::load(data.path().to_path_buf());
    let hits = state2.search("", 1).results;
    let hit = hits.iter().find(|h| h.item.id == id).unwrap();
    assert!(hit.frecency_bonus > 0.0);
    assert!(
        hits[0].item.id == id,
        "recently launched item should rank first"
    );
}

#[test]
fn open_containing_folder_rejects_uwp() {
    let data = tempfile::tempdir().unwrap();
    let state = manual_only_state(data.path());
    // 使用真实 UWP 条目测试：若无则跳过
    let dir = tempfile::tempdir().unwrap();
    let real = AppState::load(dir.path().to_path_buf());
    let mut settings = real.settings();
    settings.sources.start_menu_user = false;
    settings.sources.start_menu_system = false;
    settings.sources.desktop = false;
    real.update_settings(settings).unwrap();
    let list = real.list_items(None, 0, 10_000);
    if let Some(uwp) = list.items.iter().find(|v| v.item.kind == ItemKind::Uwp) {
        let err = real.open_containing_folder(&uwp.item.id).unwrap_err();
        assert!(err.starts_with("ERR_UNSUPPORTED"));
    }
    // manual-only 状态下条目不存在
    assert!(state.open_containing_folder("itm_x").is_err());
}

#[test]
fn font_import_assign_and_remove_clears_setting() {
    let data = tempfile::tempdir().unwrap();
    let state = manual_only_state(data.path());

    // 找一个本机系统字体（测试不依赖网络）
    let candidates = ["consola.ttf", "segoeui.ttf", "arial.ttf", "msyh.ttc"];
    let Some(font_path) = candidates
        .iter()
        .map(|n| Path::new(r"C:\Windows\Fonts").join(n))
        .find(|p| p.is_file())
    else {
        return;
    };

    let info = state.import_font(&font_path.to_string_lossy()).unwrap();
    assert!(info.id.starts_with("font_"));
    assert!(!info.family.trim().is_empty());

    let mut settings = state.settings();
    settings.font_id = Some(info.id.clone());
    state.update_settings(settings).unwrap();
    assert_eq!(state.settings().font_id.as_deref(), Some(info.id.as_str()));
    let url = state.font_data_url(&info.id).unwrap();
    assert!(
        url.starts_with("data:font/"),
        "unexpected data url: {}",
        &url[..20]
    );
    assert_eq!(state.list_fonts().len(), 1);

    // 重启后字体列表与设置仍在
    drop(state);
    let state2 = AppState::load(data.path().to_path_buf());
    assert_eq!(state2.list_fonts().len(), 1);
    assert_eq!(state2.settings().font_id.as_deref(), Some(info.id.as_str()));

    // 删除正在使用的字体：文件移除、设置中的 font_id 被清空
    state2.remove_font(&info.id).unwrap();
    assert_eq!(state2.settings().font_id, None);
    assert!(state2.list_fonts().is_empty());
    assert!(state2.font_data_url(&info.id).is_err());
}

#[test]
fn bulk_enable_disable_and_extension_metadata() {
    let data = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let folder = work.path().join("mixed");
    fs::create_dir(&folder).unwrap();
    write_file(&folder, "page1.cmd", "@echo off\r\n");
    write_file(&folder, "page2.cmd", "@echo off\r\n");
    write_file(&folder, "song.cmd", "@echo off\r\n");
    // 真实的 html 文件在本机通常存在关联，这里额外放一个可打开类型用于验证扩展名元数据
    write_file(&folder, "note.bat", "@echo off\r\n");

    let state = manual_only_state(data.path());
    let info = state
        .add_source_folder(&folder.to_string_lossy(), true, false)
        .unwrap();
    let list = state.list_items(None, 0, 100);
    assert_eq!(list.total, 4);
    let exts: Vec<String> = list.items.iter().map(|v| v.extension.clone()).collect();
    assert_eq!(exts.iter().filter(|e| e.as_str() == "cmd").count(), 3);
    assert_eq!(exts.iter().filter(|e| e.as_str() == "bat").count(), 1);

    // 筛选 .cmd 条目并批量禁用（未传入 .bat）
    let cmd_ids: Vec<String> = list
        .items
        .iter()
        .filter(|v| v.extension == "cmd")
        .map(|v| v.item.id.clone())
        .collect();
    let changed = state.set_items_enabled(&cmd_ids, false).unwrap();
    assert_eq!(changed, 3);
    // 重复调用不再有变化
    assert_eq!(state.set_items_enabled(&cmd_ids, false).unwrap(), 0);

    // 禁用后 .cmd 条目不再出现在搜索索引；.bat 仍可用
    let remaining: Vec<_> = state.list_items(None, 0, 100).items;
    assert_eq!(remaining.iter().filter(|v| !v.enabled).count(), 3);
    assert_eq!(remaining.iter().filter(|v| v.enabled).count(), 1);
    let hits = state.search("page1", 1).results;
    assert!(hits.is_empty(), "disabled item should not be searchable");

    // 重启后状态保留
    drop(state);
    let state2 = AppState::load(data.path().to_path_buf());
    assert_eq!(
        state2
            .list_items(None, 0, 100)
            .items
            .iter()
            .filter(|v| !v.enabled)
            .count(),
        3
    );

    // 批量重新启用
    let all_ids: Vec<String> = state2
        .list_items(None, 0, 100)
        .items
        .into_iter()
        .map(|v| v.item.id)
        .collect();
    assert_eq!(state2.set_items_enabled(&all_ids, true).unwrap(), 3);
    assert_eq!(state2.search("page1", 1).results.len(), 1);
    assert_eq!(
        state2
            .list_sources()
            .iter()
            .find(|s| s.id == info.id)
            .unwrap()
            .item_count,
        4
    );
}

#[test]
fn saved_window_positions_persist_per_monitor() {
    let data = tempfile::tempdir().unwrap();
    let state = manual_only_state(data.path());

    let updated = state.set_saved_position(r"\\.\DISPLAY1", 120, 64).unwrap();
    assert_eq!(
        updated.window.saved_positions.get(r"\\.\DISPLAY1"),
        Some(&riffle_core::SavedPosition { x: 120, y: 64 })
    );

    // 另一块显示器分别记录，互不影响
    let updated = state.set_saved_position(r"\\.\DISPLAY2", -40, 300).unwrap();
    assert_eq!(updated.window.saved_positions.len(), 2);

    // 重启后仍保留
    drop(state);
    let state2 = AppState::load(data.path().to_path_buf());
    let saved = &state2.settings().window.saved_positions;
    assert_eq!(
        saved.get(r"\\.\DISPLAY1").map(|p| (p.x, p.y)),
        Some((120, 64))
    );
    assert_eq!(
        saved.get(r"\\.\DISPLAY2").map(|p| (p.x, p.y)),
        Some((-40, 300))
    );
    assert!(state2.settings().window.remember_position);
}
