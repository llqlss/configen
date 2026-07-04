use std::collections::HashMap;

use serde_json::Value;

use crate::schema::{validate_item, ConfigSchema};

#[derive(Debug, Clone, Default)]
pub struct AppState {
    /// schema 中每个合法 key 对应当前值；顺序由 schema 决定
    pub values: HashMap<String, Value>,
}

impl AppState {
    /// 从 schema 重建：以合法项的 default 填充 values
    pub fn from_schema(schema: &ConfigSchema) -> Self {
        let mut values = HashMap::new();
        for item in &schema.configs {
            if validate_item(item).is_some() {
                values.insert(item.key.clone(), item.default.clone());
            }
        }
        Self { values }
    }

    /// 从 schema + overrides 重建：每个 schema item 的值取自 overrides（若类型匹配），
    /// 否则回退 schema default。schema 中未声明的 override key 会被忽略。
    /// **不会**自动写盘——调用方负责。
    pub fn from_schema_with_overrides(
        schema: &ConfigSchema,
        overrides: &HashMap<String, serde_json::Value>,
    ) -> Self {
        use crate::schema::value_matches_item_type;
        let mut values = HashMap::new();
        for item in &schema.configs {
            if validate_item(item).is_some() {
                let v = overrides
                    .get(&item.key)
                    .filter(|v| value_matches_item_type(v, item))
                    .cloned()
                    .unwrap_or_else(|| item.default.clone());
                values.insert(item.key.clone(), v);
            }
        }
        Self { values }
    }

    /// 重置：重新从 schema 的 default 重建
    pub fn reset(&mut self, schema: &ConfigSchema) {
        *self = Self::from_schema(schema);
    }

    /// 写入一个值（覆盖式）
    pub fn set(&mut self, key: impl Into<String>, value: Value) {
        self.values.insert(key.into(), value);
    }

    /// 取出某个 key 的当前值
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.values.get(key)
    }

    /// 按 schema 顺序导出的有序键值列表（用于写 JSON 时稳定输出）
    pub fn ordered_pairs<'a>(&'a self, schema: &'a ConfigSchema) -> Vec<(&'a str, &'a Value)> {
        schema
            .configs
            .iter()
            .filter_map(|item| self.values.get(&item.key).map(|v| (item.key.as_str(), v)))
            .collect()
    }
}
