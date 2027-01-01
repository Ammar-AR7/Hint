use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

use crate::db::app_data_dir;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelTierInfo {
    pub id: String,
    pub name: String,
    pub name_ar: String,
    pub engine_desc: String,
    pub size_label: String,
    pub recommended_for: String,
    pub installed: bool,
    pub is_active: bool,
    pub path: Option<String>,
    pub file_count: usize,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ModelManifest {
    pub version: String,
    pub active_tier: Option<String>,
    pub smart_routing: bool,
    pub installed_tiers: Vec<String>,
}

pub fn models_dir() -> PathBuf {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            candidates.push(parent.join("models"));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("models"));
        if let Some(parent) = cwd.parent() {
            candidates.push(parent.join("models"));
        }
    }
    candidates.push(app_data_dir().join("models"));

    for c in &candidates {
        if c.join("manifest.json").is_file() || c.join("mozilla").is_dir() || c.join("eco").is_dir() {
            return c.clone();
        }
    }
    let fallback = app_data_dir().join("models");
    let _ = std::fs::create_dir_all(&fallback);
    fallback
}

pub fn manifest_path() -> PathBuf {
    models_dir().join("manifest.json")
}

pub fn load_manifest() -> ModelManifest {
    let p = manifest_path();
    if let Ok(content) = std::fs::read_to_string(&p) {
        if let Ok(m) = serde_json::from_str::<ModelManifest>(&content) {
            return m;
        }
    }
    ModelManifest {
        version: "1.0.0".to_string(),
        active_tier: None,
        smart_routing: true,
        installed_tiers: Vec::new(),
    }
}

pub fn save_manifest(manifest: &ModelManifest) -> Result<(), String> {
    let json = serde_json::to_string_pretty(manifest)
        .map_err(|e| format!("Failed serializing manifest: {e}"))?;
    std::fs::write(manifest_path(), json).map_err(|e| format!("Failed saving manifest: {e}"))
}

fn dir_stats_recursive(dir: &Path, count: &mut usize, bytes: &mut u64) {
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                dir_stats_recursive(&path, count, bytes);
            } else if let Ok(meta) = entry.metadata() {
                if meta.is_file() {
                    *count += 1;
                    *bytes += meta.len();
                }
            }
        }
    }
}

fn inspect_tier_dir(tier_id: &str) -> (bool, usize, u64, Option<String>) {
    let dir = models_dir().join(tier_id);
    if !dir.is_dir() {
        return (false, 0, 0, None);
    }
    let mut count = 0usize;
    let mut bytes = 0u64;
    dir_stats_recursive(&dir, &mut count, &mut bytes);
    if count > 0 {
        (true, count, bytes, Some(dir.to_string_lossy().to_string()))
    } else {
        (false, 0, 0, None)
    }
}

pub fn list_models() -> Vec<ModelTierInfo> {
    let manifest = load_manifest();
    let tiers = [
        (
            "mozilla",
            "Mozilla Bergamot (Primary)",
            "موزيلا بيرغاموت (الأساسي)",
            "Mozilla Firefox Translations (base-memory en↔ar, intgemm)",
            "48.5 MB (en↔ar)",
            "الخيار الأساسي للترجمة الفورية والالتقاط السريع (Alt + Click)",
        ),
        (
            "eco",
            "Eco (OPUS-MT ONNX)",
            "الاقتصادي (OPUS-MT)",
            "OPUS-MT / MarianMT (en-ar / ar-en) ONNX INT8",
            "477 MB (en↔ar)",
            "بديل محلي متين للمصطلحات والتشكيل",
        ),
        (
            "balanced",
            "Balanced (NLLB-200)",
            "المتوازن (NLLB-200)",
            "NLLB-200-distilled-600M ONNX Quantized",
            "874 MB (en↔ar)",
            "الجمل اليومية والملفات متوسطة الحجم واللهجات",
        ),
        (
            "pro",
            "Pro (HY-MT1.5-1.8B)",
            "الاحترافي (HY-MT1.5)",
            "Tencent HY-MT1.5-1.8B GGUF Q3_K_M",
            "907 MB",
            "الأوراق العلمية، الكتب، والملفات الطويلة",
        ),
        (
            "cloud",
            "Cloud Optional",
            "سحابي اختياري",
            "External API (Gemini / OpenAI) بمفتاح المستخدم",
            "0 MB (Online)",
            "خيار احتياطي عند توفر الإنترنت ورغبة المستخدم",
        ),
    ];

    tiers
        .iter()
        .map(|(id, name, name_ar, desc, size_label, rec)| {
            let (installed, file_count, size_bytes, path) = if *id == "cloud" {
                (false, 0, 0, None)
            } else {
                inspect_tier_dir(id)
            };
            let is_active = manifest.active_tier.as_deref() == Some(*id);
            ModelTierInfo {
                id: (*id).to_string(),
                name: (*name).to_string(),
                name_ar: (*name_ar).to_string(),
                engine_desc: (*desc).to_string(),
                size_label: (*size_label).to_string(),
                recommended_for: (*rec).to_string(),
                installed,
                is_active,
                path,
                file_count,
                size_bytes,
            }
        })
        .collect()
}

pub fn set_active_tier(tier_id: Option<String>) -> Result<ModelManifest, String> {
    let mut manifest = load_manifest();
    manifest.active_tier = tier_id;
    save_manifest(&manifest)?;
    Ok(manifest)
}

pub fn export_hintmodel(tier_id: &str, dest_zip_path: &str) -> Result<String, String> {
    if !matches!(tier_id, "mozilla" | "eco" | "balanced" | "pro") {
        return Err(format!("Unsupported model tier for export: {tier_id}"));
    }
    let src_dir = models_dir().join(tier_id);
    if !src_dir.is_dir() {
        return Err(format!("Model tier '{tier_id}' is not installed locally"));
    }

    let file = File::create(dest_zip_path)
        .map_err(|e| format!("Failed creating .hintmodel package: {e}"))?;
    let mut zip = ZipWriter::new(file);
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);

    let pack_meta = serde_json::json!({
        "tier_id": tier_id,
        "format": "hintmodel",
        "version": "1.0.0"
    });
    zip.start_file("hintmodel.json", options)
        .map_err(|e| e.to_string())?;
    zip.write_all(pack_meta.to_string().as_bytes())
        .map_err(|e| e.to_string())?;

    let mut exported = 0usize;
    for entry in std::fs::read_dir(&src_dir).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        if path.is_file() {
            let name = entry.file_name().to_string_lossy().to_string();
            zip.start_file(format!("files/{name}"), options)
                .map_err(|e| e.to_string())?;
            let mut f = File::open(&path).map_err(|e| e.to_string())?;
            let mut buf = Vec::new();
            f.read_to_end(&mut buf).map_err(|e| e.to_string())?;
            zip.write_all(&buf).map_err(|e| e.to_string())?;
            exported += 1;
        }
    }

    zip.finish().map_err(|e| e.to_string())?;
    if exported == 0 {
        return Err(format!("No model files found in '{}'", src_dir.display()));
    }
    Ok(dest_zip_path.to_string())
}

pub fn import_hintmodel(src_zip_path: &str) -> Result<ModelTierInfo, String> {
    let file = File::open(src_zip_path)
        .map_err(|e| format!("Failed opening .hintmodel package: {e}"))?;
    let mut archive = ZipArchive::new(file)
        .map_err(|e| format!("Invalid .hintmodel archive: {e}"))?;

    let tier_id = {
        let mut meta_file = archive
            .by_name("hintmodel.json")
            .map_err(|_| "Missing hintmodel.json metadata in package".to_string())?;
        let mut raw = String::new();
        meta_file.read_to_string(&mut raw).map_err(|e| e.to_string())?;
        let v: serde_json::Value =
            serde_json::from_str(&raw).map_err(|e| format!("Invalid hintmodel.json: {e}"))?;
        let id = v
            .get("tier_id")
            .and_then(|x| x.as_str())
            .ok_or_else(|| "Missing tier_id in hintmodel.json".to_string())?;
        if !matches!(id, "mozilla" | "eco" | "balanced" | "pro") {
            return Err(format!("Unsupported tier_id in package: {id}"));
        }
        id.to_string()
    };

    let dest_dir = models_dir().join(&tier_id);
    std::fs::create_dir_all(&dest_dir).map_err(|e| e.to_string())?;

    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        let name = entry.name().to_string();
        if !name.starts_with("files/") || entry.is_dir() {
            continue;
        }
        let rel = name.trim_start_matches("files/");
        let safe_path = sanitize_relative_path(rel)?;
        let out_path = dest_dir.join(safe_path);
        if let Some(parent) = out_path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut out_file = File::create(&out_path).map_err(|e| e.to_string())?;
        std::io::copy(&mut entry, &mut out_file).map_err(|e| e.to_string())?;
    }

    let mut manifest = load_manifest();
    if !manifest.installed_tiers.contains(&tier_id) {
        manifest.installed_tiers.push(tier_id.clone());
    }
    if manifest.active_tier.is_none() {
        manifest.active_tier = Some(tier_id.clone());
    }
    save_manifest(&manifest)?;

    list_models()
        .into_iter()
        .find(|m| m.id == tier_id)
        .ok_or_else(|| "Imported model not found in registry".into())
}

pub fn delete_model(tier_id: &str) -> Result<(), String> {
    if !matches!(tier_id, "mozilla" | "eco" | "balanced" | "pro") {
        return Err(format!("Cannot delete tier: {tier_id}"));
    }
    let dir = models_dir().join(tier_id);
    if dir.exists() {
        std::fs::remove_dir_all(&dir).map_err(|e| format!("Failed removing model dir: {e}"))?;
    }
    let mut manifest = load_manifest();
    manifest.installed_tiers.retain(|t| t != tier_id);
    if manifest.active_tier.as_deref() == Some(tier_id) {
        manifest.active_tier = manifest.installed_tiers.first().cloned();
    }
    save_manifest(&manifest)
}

fn sanitize_relative_path(raw: &str) -> Result<PathBuf, String> {
    let mut clean = PathBuf::new();
    for comp in Path::new(raw).components() {
        match comp {
            Component::Normal(c) => clean.push(c),
            _ => return Err(format!("Unsafe path entry in .hintmodel package: {raw}")),
        }
    }
    if clean.as_os_str().is_empty() {
        return Err("Empty filename in .hintmodel package".into());
    }
    Ok(clean)
}
