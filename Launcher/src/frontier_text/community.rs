//! Traductions communautaires en attente : contributions françaises proposées sur MHFrontier-Translation mais pas
//! encore publiées dans une version du paquet (aujourd'hui les propositions n° 20 et 21 d'Oreloth). Les CSV du dépôt
//! (`index,source,target`) sont copiés tels quels, figés par leur empreinte dans le manifeste, sous
//! `Localization/translations-fr-communaute/` en gardant leur chemin (`dat/items/name.csv` → section
//! `dat/items/name`). Leurs cibles passent avant le paquet officiel, à index égal ; les cases vides sont ignorées.
//! Données GPL-3.0, jamais intégrées à l'exécutable.

use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};

use crate::paths::Layout;

pub fn dir(layout: &Layout) -> PathBuf {
    layout.root.join("Localization").join("translations-fr-communaute")
}

/// Lignes d'un CSV (RFC 4180 : champs entre guillemets, `""` pour un guillemet, retours à la ligne dans un champ).
fn parse_csv(text: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = text.trim_start_matches('\u{feff}').chars().peekable();
    while let Some(c) = chars.next() {
        match (quoted, c) {
            (true, '"') if chars.peek() == Some(&'"') => {
                field.push('"');
                chars.next();
            }
            (true, '"') => quoted = false,
            (true, _) => field.push(c),
            (false, '"') => quoted = true,
            (false, ',') => row.push(std::mem::take(&mut field)),
            (false, '\r') => {}
            (false, '\n') => {
                row.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut row));
            }
            (false, _) => field.push(c),
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows
}

fn csv_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            csv_files(&path, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some("csv") {
            out.push(path);
        }
    }
}

/// Sections à appliquer en priorité (format du paquet : `index`, `target`) et nombre de cibles. Vide si le dossier
/// n'existe pas.
pub fn load(dir: &Path) -> Result<(Map<String, Value>, usize), String> {
    let mut files = Vec::new();
    csv_files(dir, &mut files);
    files.sort();
    let mut sections = Map::new();
    let mut count = 0;
    for file in files {
        let rel = file.strip_prefix(dir).unwrap_or(&file).with_extension("");
        let xpath = rel.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/");
        let text = std::fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        let mut rows = parse_csv(&text).into_iter();
        let header = rows.next().unwrap_or_default();
        let col = |name: &str| header.iter().position(|h| h.trim() == name).ok_or(format!("{} : colonne « {name} » absente", file.display()));
        let (index_col, target_col) = (col("index")?, col("target")?);
        let mut entries = Vec::new();
        for row in rows {
            let (Some(index), Some(target)) = (row.get(index_col), row.get(target_col)) else { continue };
            if !target.is_empty() && index.trim().parse::<usize>().is_ok() {
                entries.push(json!({ "index": index.trim(), "target": target }));
            }
        }
        count += entries.len();
        sections.insert(xpath, Value::Array(entries));
    }
    Ok((sections, count))
}

/// Nombre de cibles qui apportent quelque chose au paquet `payload` (absentes ou différentes) : les CSV reprennent
/// aussi toutes les lignes déjà traduites dans la version publiée.
pub fn count_new(sections: &Map<String, Value>, payload: &Path, lang: &str) -> usize {
    let published: Value = std::fs::read_to_string(payload).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
    sections
        .iter()
        .map(|(xpath, entries)| {
            let existing = published.get(lang).and_then(|l| l.get(xpath)).and_then(Value::as_array);
            let target_of = |index: &Value| {
                existing.into_iter().flatten().find(|e| e.get("index").map(Value::to_string) == Some(index.to_string())).and_then(|e| e.get("target"))
            };
            entries.as_array().into_iter().flatten().filter(|e| target_of(&e["index"]) != e.get("target")).count()
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::parse_csv;

    #[test]
    fn csv_quotes_and_multiline_fields() {
        let rows = parse_csv("index,source,target\r\n0,\"a\nb\",\"dit \"\"oui\"\", non\"\r\n1,c,\n");
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[1], vec!["0", "a\nb", "dit \"oui\", non"]);
        assert_eq!(rows[2], vec!["1", "c", ""]);
    }
}
