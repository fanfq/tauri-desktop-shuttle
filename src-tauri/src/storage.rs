//! Flutter 版与 Tauri 版共用同一份 JSON 数组格式。读取文件时只解析，不执行命令。
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};
use std::{collections::HashSet, fs, io::ErrorKind, path::Path};
use tauri_plugin_dialog::{DialogExt, FilePath};
use tempfile::NamedTempFile;
use uuid::Uuid;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Config {
    #[serde(default = "new_id")]
    pub id: String,
    #[serde(default = "untitled")]
    pub name: String,
    #[serde(default = "general", deserialize_with = "decode_category")]
    pub category: String,
    pub command: String,
    #[serde(default)]
    pub run_at_login: bool,
    #[serde(default)]
    pub run_in_terminal: bool,
}

fn new_id() -> String {
    Uuid::new_v4().to_string()
}

fn untitled() -> String {
    "Untitled".into()
}

fn general() -> String {
    "General".into()
}

// 文件导入和前端编辑共用分类归一化规则，避免同一分类重复出现在侧栏。
fn decode_category<'de, D: Deserializer<'de>>(value: D) -> Result<String, D::Error> {
    let category = String::deserialize(value)?;
    Ok(match category.trim() {
        "" => general(),
        name => name.to_owned(),
    })
}

/// 运行状态和日志按 ID 归属。遇到重复或不可执行的记录，拒绝整批写入。
pub fn validate(configs: &[Config]) -> Result<(), String> {
    let mut ids = HashSet::new();
    for (index, item) in configs.iter().enumerate() {
        let number = index + 1;
        for (field, value) in [
            ("id", &item.id),
            ("name", &item.name),
            ("category", &item.category),
            ("command", &item.command),
        ] {
            if value.trim().is_empty() || value.contains('\0') {
                return Err(format!("Invalid {field} in configuration {number}"));
            }
        }
        if !ids.insert(&item.id) {
            return Err(format!("Duplicate id in configuration {number}"));
        }
    }
    Ok(())
}

fn parse(text: &str) -> Result<Vec<Config>, String> {
    // 强制每一项都是对象，避免 Serde 按字段顺序把嵌套数组解成命令。
    let text = text.trim_start_matches('\u{feff}');
    let rows: Vec<Map<String, Value>> = serde_json::from_str(text).map_err(|e| {
        format!(
            "Expected a JSON array of configurations (line {}, column {})",
            e.line(),
            e.column()
        )
    })?;
    let mut configs = Vec::with_capacity(rows.len());
    for (index, mut row) in rows.into_iter().enumerate() {
        // Flutter 对 null 和未提供的字段采用相同默认值。不要改写命令中的空格或换行。
        row.retain(|_, value| !value.is_null());
        let config: Config = serde_json::from_value(Value::Object(row))
            .map_err(|_| format!("Invalid fields in configuration {}", index + 1))?;
        configs.push(config);
    }
    validate(&configs)?;
    Ok(configs)
}

/// 首次运行允许本地配置文件不存在或为空，其他读取、解析错误交给调用方处理。
pub fn load(path: &Path) -> Result<Vec<Config>, String> {
    match fs::read_to_string(path) {
        Ok(text) if text.trim().is_empty() => Ok(Vec::new()),
        Ok(text) => parse(&text),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(error.to_string()),
    }
}

fn read_import(path: &Path) -> Result<Vec<Config>, String> {
    // 导入时不能将空文件、失效路径解释成清空现有配置的请求。
    let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
    parse(&text)
}

/// 同目录写入并同步临时文件后再原子替换，写入失败时保留上一次的完整配置。
pub fn save(path: &Path, configs: &[Config]) -> Result<(), String> {
    validate(configs)?;
    let dir = path.parent().ok_or("Invalid configuration path")?;
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut file = NamedTempFile::new_in(dir).map_err(|e| e.to_string())?;
    serde_json::to_writer_pretty(&mut file, configs).map_err(|e| e.to_string())?;
    file.as_file().sync_all().map_err(|e| e.to_string())?;
    file.persist(path).map_err(|e| e.error.to_string())?;
    Ok(())
}

fn import_selection(choice: Option<FilePath>) -> Result<Option<Vec<Config>>, String> {
    let Some(file) = choice else { return Ok(None) };
    let path = file.into_path().map_err(|e| e.to_string())?;
    read_import(&path).map(Some)
}

fn export_selection(choice: Option<FilePath>, configs: &[Config]) -> Result<bool, String> {
    let Some(file) = choice else { return Ok(false) };
    let path = file.into_path().map_err(|e| e.to_string())?;
    save(&path, configs)?;
    Ok(true)
}

/// 只有原生面板可选择文件路径。对话框等待和磁盘操作都放到阻塞线程池。
pub async fn pick_import(app: tauri::AppHandle) -> Result<Option<Vec<Config>>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let file = app
            .dialog()
            .file()
            .add_filter("JSON", &["json"])
            .blocking_pick_file();
        import_selection(file)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// 导出快照，不持有应用的配置锁；取消保存时返回 false。
pub async fn pick_export(app: tauri::AppHandle, configs: Vec<Config>) -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let file = app
            .dialog()
            .file()
            .add_filter("JSON", &["json"])
            .set_file_name("shuttle-configs.json")
            .blocking_save_file();
        export_selection(file, &configs)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests;
