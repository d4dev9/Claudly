use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default)]
pub struct Model {
    pub name: String,
    pub tokens: u64,
    pub cost_usd: Option<f64>,
    pub partial: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Usage {
    pub total_tokens: u64,
    pub total_cost: f64,
    pub today_tokens: u64,
    pub models_family: Vec<Model>,
    pub models_version: Vec<Model>,
    pub projects: Vec<(String, u64)>,
    pub days: Vec<(String, u64)>,
}

pub fn fetch() -> Result<Usage, String> {
    let dir = claudly_core::default_projects_dir().ok_or("No encuentro tu carpeta de usuario")?;
    let files = claudly_core::find_jsonl(&dir);
    let json = claudly_core::to_json(&claudly_core::summarize_files(&files));
    let v: Value = serde_json::from_str(&json).map_err(|e| e.to_string())?;
    Ok(parse(&v))
}

fn group_models(v: &Value, label: fn(&str) -> String) -> Vec<Model> {
    let mut groups: BTreeMap<String, Model> = BTreeMap::new();
    for m in v["models"].as_array().into_iter().flatten() {
        let raw = m["model"].as_str().unwrap_or("");
        let tokens = m["usage"]["total"].as_u64().unwrap_or(0);
        if claudly_core::is_internal_model(raw) || tokens == 0 {
            continue;
        }
        let name = label(raw);
        let g = groups.entry(name.clone()).or_insert_with(|| Model { name, ..Default::default() });
        g.tokens += tokens;
        match m["cost_usd"].as_f64() {
            Some(c) => g.cost_usd = Some(g.cost_usd.unwrap_or(0.0) + c),
            None => g.partial = true,
        }
    }
    let mut models: Vec<Model> = groups.into_values().collect();
    models.sort_by_key(|a| std::cmp::Reverse(a.tokens));
    models
}

fn parse(v: &Value) -> Usage {
    let today_key = claudly_core::today_date().format("%Y-%m-%d").to_string();
    let today_tokens = v["days"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|d| d["date"].as_str() == Some(today_key.as_str()))
        .and_then(|d| d["tokens"].as_u64())
        .unwrap_or(0);

    let models_family = group_models(v, claudly_core::family_label);
    let models_version = group_models(v, claudly_core::version_label);

    let mut projects: Vec<(String, u64)> = v["projects"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|p| (p["project"].as_str().unwrap_or("").to_string(), p["tokens"].as_u64().unwrap_or(0)))
        .collect();
    projects.sort_by_key(|p| std::cmp::Reverse(p.1));

    let days = v["days"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|d| (d["date"].as_str().unwrap_or("").to_string(), d["tokens"].as_u64().unwrap_or(0)))
        .collect();

    Usage {
        days,
        total_tokens: v["total"]["total"].as_u64().unwrap_or(0),
        total_cost: models_family.iter().filter_map(|m| m.cost_usd).sum(),
        today_tokens,
        models_family,
        models_version,
        projects,
    }
}
