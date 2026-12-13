//! 配置只在首次读取时从 Flutter 迁入。运行、保存共用这一份已落盘的快照。
use crate::{
    runner::RunningTask,
    storage::{self, Config},
};
use std::path::PathBuf;

pub struct Catalog {
    path: PathBuf,
    legacy: Option<PathBuf>,
    configs: Option<Vec<Config>>,
}

impl Catalog {
    pub fn new(path: PathBuf, legacy: Option<PathBuf>) -> Self {
        Self {
            path,
            legacy,
            configs: None,
        }
    }

    /// 空数组也是用户明确保存的结果。只有新文件还不存在时才尝试旧路径。
    /// 加载失败不缓存空列表，用户修复文件后可直接重试。
    pub fn get(&mut self) -> Result<&[Config], String> {
        if self.configs.is_none() {
            let mut source = &self.path;
            if !self.path.try_exists().map_err(|e| e.to_string())?
                && let Some(legacy) = &self.legacy
                && legacy.try_exists().map_err(|e| e.to_string())?
            {
                source = legacy;
            }
            let loaded =
                storage::load(source).map_err(|e| format!("{} · {e}", source.display()))?;
            if source != &self.path {
                storage::save(&self.path, &loaded)?;
            }
            self.configs = Some(loaded);
        }
        Ok(self.configs.as_deref().unwrap_or_default())
    }

    /// 禁止让活跃任务失去对应的停止入口。保存失败时沿用旧快照和当前会话的日志。
    pub fn replace(
        &mut self,
        next: Vec<Config>,
        active: &[RunningTask],
        imported: bool,
    ) -> Result<(), String> {
        let current = self.configs.as_ref().ok_or("Configuration not loaded")?;
        for task in active {
            if imported || !next.iter().any(|c| c.id == task.id && current.contains(c)) {
                return Err("Stop running commands before replacing them".into());
            }
        }
        storage::save(&self.path, &next)?;
        self.configs = Some(next);
        Ok(())
    }
}

pub fn login_commands(configs: &[Config], at_login: bool) -> Vec<Config> {
    configs
        .iter()
        .filter(|c| at_login && c.run_at_login)
        .cloned()
        .collect()
}

#[cfg(test)]
#[path = "catalog_tests.rs"]
mod tests;
