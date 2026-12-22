use crate::catalog::{Catalog, CatalogModel};
use crate::hardware::HardwareProfile;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Recommendation {
    pub engine_id: String,
    pub model_id: String,
    pub display_name: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Recommendations {
    pub primary: Recommendation,
    pub alternatives: Vec<Recommendation>,
}

pub fn recommend_for_profile(catalog: &Catalog, profile: &HardwareProfile) -> Recommendations {
    let mut candidates: Vec<&CatalogModel> = catalog
        .models
        .iter()
        .filter(|m| profile.ram_gb >= m.min_ram_gb)
        .collect();
    candidates.sort_by(|a, b| {
        b.quality_tier
            .cmp(&a.quality_tier)
            .then(b.speed_tier.cmp(&a.speed_tier))
    });

    let pick = |m: &CatalogModel, reason: &str| Recommendation {
        Recommendation {
            engine_id: m.engine_id.clone(),
            model_id: m.id.clone(),
            display_name: m.display_name.clone(),
            reason: reason.to_string(),
        }
    };

    if profile.ram_gb < 8 {
        if let Some(m) = catalog.models.iter().find(|m| m.id == "ggml-base.bin") {
            return Recommendations {
                primary: pick(m, "Wenig RAM — gutes Gleichgewicht aus Qualität und Größe"),
                alternatives: catalog
                    .models
                    .iter()
                    .filter(|m| m.engine_id == "whisper" && m.id == "ggml-tiny.bin")
                    .map(|m| pick(m, "Minimaler Speicherbedarf"))
                    .collect(),
            };
        }
    }

    if profile.ram_gb < 16 {
        if let Some(m) = catalog
            .models
            .iter()
            .find(|m| m.id == "parakeet-tdt-0.6b-en-int8")
        {
            return Recommendations {
                primary: pick(m, "Schnell auf mittlerer Hardware (EN)"),
                alternatives: catalog
                    .models
                    .iter()
                    .filter(|m| m.id == "ggml-small.bin")
                    .map(|m| pick(m, "Multilingual, höhere Qualität"))
                    .collect(),
            };
        }
    }

    if let Some(m) = candidates.first() {
        return Recommendations {
            primary: pick(
                m,
                "Beste passende Qualität für verfügbaren Speicher und CPU",
            ),
            alternatives: candidates.iter().skip(1).take(2).map(|m| pick(m, "Alternative")).collect(),
        };
    }

    let fallback = catalog
        .models
        .first()
        .expect("catalog has models");
    Recommendations {
        primary: pick(fallback, "Fallback"),
        alternatives: vec![],
    }
}