use serde::{Deserialize, Serialize};

pub const BUILTIN_CATALOG_JSON: &str = include_str!("../catalog/transcription_catalog.json");

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Catalog {
    pub version: u32,
    pub engines: Vec<CatalogEngine>,
    pub models: Vec<CatalogModel>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatalogEngine {
    pub id: String,
    pub name: String,
    pub license: String,
    pub homepage: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatalogModel {
    pub id: String,
    pub engine_id: String,
    pub display_name: String,
    pub size_mb: u32,
    pub languages: Vec<String>,
    pub quality_tier: u8,
    pub speed_tier: u8,
    pub min_ram_gb: u32,
    pub recommended_ram_gb: u32,
    #[serde(default)]
    pub tags: Vec<String>,
}

impl Catalog {
    pub fn builtin() -> Result<Self, String> {
        serde_json::from_str(BUILTIN_CATALOG_JSON).map_err(|e| e.to_string())
    }

    pub fn model(&self, model_id: &str) -> Option<&CatalogModel> {
        self.models.iter().find(|m| m.id == model_id)
    }
}