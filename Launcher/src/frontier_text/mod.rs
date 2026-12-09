//! Traduction du client : application des chaînes de MHFrontier-Translation aux fichiers texte du jeu
//! (`dat/mhf*.bin`), avec sauvegarde des fichiers d'origine.
//!
//! `ecd.rs`, `jkr.rs`, `pointer_tables.rs`, `patch.rs` et `headers.json` viennent de mhf-outpost
//! (Mogapedia, licence MIT, `LICENSE-mhf-outpost.txt`, commit f7b6cff) ; modifications : chemins `crate::`
//! adaptés, fonction `patch::encode_for_game` ajoutée en fin de fichier, sections absentes de `headers.json`
//! ignorées et signalées par `patch::apply_translations` au lieu de tout faire échouer, et `jkr::lz_decode` qui s'arrête à la fin
//! des données comme ReFrontier (le mhfdat.bin du patch anglais annonce une taille supérieure à son contenu). Les traductions elles-mêmes (GPL-3.0) ne sont pas intégrées à l'exécutable : elles sont lues dans
//! `Localization/translations-fr.json`.
//!
//! La reconstruction ajoute les chaînes en fin de fichier : appliquer deux fois sur un fichier déjà traduit le
//! ferait grossir. On repart donc toujours des originaux sauvegardés.

#[allow(dead_code)]
mod ecd;
#[allow(dead_code)]
mod jkr;
#[allow(dead_code)]
mod patch;
#[allow(dead_code)]
mod pointer_tables;
pub mod community;
pub mod quest;
pub mod scenario;

use std::path::{Path, PathBuf};

use crate::paths::Layout;

/// Fichiers texte du client touchés par la traduction (correspondance des préfixes de `patch.rs`).
pub const TEXT_FILES: [&str; 9] = ["mhfdat.bin", "mhfpac.bin", "mhfinf.bin", "mhfjmp.bin", "mhfnav.bin", "mhfgao.bin", "mhfsqd.bin", "mhfrcc.bin", "mhfmsx.bin"];

#[derive(serde::Serialize)]
pub struct ClientInventoryRow {
    pub index: String,
    pub source: String,
}

/// Extrait toutes les chaînes des tables connues, en repartant des sauvegardes d'origine.
/// Les groupes de plusieurs pointeurs sont réunis par `{j}`, comme dans le paquet communautaire.
pub fn client_inventory(layout: &Layout, client_dir: &Path) -> Result<std::collections::BTreeMap<String, Vec<ClientInventoryRow>>, String> {
    use std::collections::BTreeMap;
    let backups = backup_dir(layout);
    let mut inventory = BTreeMap::new();
    for xpath in pointer_tables::section_paths().map_err(|e| format!("tables de chaînes : {e:#}"))? {
        let prefix = xpath.split('/').next().unwrap_or("");
        let file = match prefix {
            "dat" => "mhfdat.bin", "pac" => "mhfpac.bin", "inf" => "mhfinf.bin",
            "jmp" => "mhfjmp.bin", "nav" => "mhfnav.bin", "gao" => "mhfgao.bin",
            "sqd" => "mhfsqd.bin", "rcc" => "mhfrcc.bin", "msx" => "mhfmsx.bin",
            _ => continue,
        };
        let source_path = if backups.join(file).is_file() { backups.join(file) } else { client_dir.join("dat").join(file) };
        let raw = std::fs::read(&source_path).map_err(|e| format!("lecture de {} : {e}", source_path.display()))?;
        let decrypted = if ecd::is_ecd(&raw) { ecd::decode_ecd(&raw).map_err(|e| format!("ECD {} : {e:#}", source_path.display()))? } else { raw };
        let data = if jkr::is_jkr(&decrypted) { jkr::decompress_jkr(&decrypted).map_err(|e| format!("JKR {} : {e:#}", source_path.display()))? } else { decrypted };
        let cfg = pointer_tables::lookup(&xpath).map_err(|e| format!("table {xpath} : {e:#}"))?;
        let entries = pointer_tables::extract(&data, &cfg).map_err(|e| format!("extraction {xpath} : {e:#}"))?;
        let mut rows = Vec::with_capacity(entries.len());
        for (index, entry) in entries.iter().enumerate() {
            let mut parts = Vec::with_capacity(entry.offsets.len());
            for &slot in &entry.offsets {
                let at = slot as usize;
                if at.checked_add(4).filter(|end| *end <= data.len()).is_none() {
                    return Err(format!("{xpath}[{index}] : pointeur {slot:#x} hors fichier"));
                }
                let ptr = u32::from_le_bytes(data[at..at + 4].try_into().unwrap()) as usize;
                if ptr >= data.len() { return Err(format!("{xpath}[{index}] : chaîne {ptr:#x} hors fichier")); }
                let end = data[ptr..].iter().position(|b| *b == 0).map(|n| ptr + n).unwrap_or(data.len());
                let (text, _, _) = encoding_rs::SHIFT_JIS.decode(&data[ptr..end]);
                parts.push(text.into_owned());
            }
            rows.push(ClientInventoryRow { index: index.to_string(), source: parts.join("{j}") });
        }
        inventory.insert(xpath, rows);
    }
    Ok(inventory)
}

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    /// Fichiers d'origine (aucune sauvegarde, ou client identique à la sauvegarde).
    Original,
    /// Client modifié par rapport aux originaux sauvegardés.
    Translated,
    /// Paquet de traduction absent.
    NoPayload,
}

fn backup_dir(layout: &Layout) -> PathBuf {
    layout.user_data().join("Client-originaux").join("dat")
}

pub fn payload_file(layout: &Layout) -> PathBuf {
    layout.root.join("Localization").join("translations-fr.json")
}

/// Complément automatique hors ligne ; les entrées du paquet principal gardent la priorité.
pub fn auto_payload_file(layout: &Layout) -> PathBuf {
    layout.root.join("Localization").join("translations-fr-auto.json")
}

/// Traductions des textes de quêtes (TSV produit par `--do quest-inventory`, colonne `fr` remplie).
pub fn quest_translations_file(layout: &Layout) -> PathBuf {
    layout.root.join("Localization").join("quetes-fr.tsv")
}

/// Traductions automatiques des quêtes (Tools/traduire-quetes), appliquées après les traductions manuelles.
pub fn quest_auto_translations_file(layout: &Layout) -> PathBuf {
    layout.root.join("Localization").join("quetes-fr-auto.tsv")
}

/// Traductions de quêtes à appliquer : automatiques d'abord, puis manuelles qui les remplacent. Renvoie aussi le
/// nombre de textes venant de chaque fichier.
pub fn quest_translations(layout: &Layout) -> Result<(std::collections::HashMap<String, String>, usize, usize), String> {
    merged_translations(&quest_translations_file(layout), &quest_auto_translations_file(layout))
}

/// Traductions des scénarios : `Localization/scenarios-fr.tsv` (manuel) l'emporte sur `scenarios-fr-auto.tsv`.
pub fn scenario_translations(layout: &Layout) -> Result<(std::collections::HashMap<String, String>, usize, usize), String> {
    let loc = layout.root.join("Localization");
    merged_translations(&loc.join("scenarios-fr.tsv"), &loc.join("scenarios-fr-auto.tsv"))
}

pub fn scenario_backup_dir(layout: &Layout) -> PathBuf {
    layout.user_data().join("Serveur-originaux").join("scenarios")
}

/// Nombre de scénarios actuellement traduits (= sauvegardés), et existence d'un fichier de traductions.
pub fn scenario_status(layout: &Layout) -> (usize, bool) {
    let translated = std::fs::read_dir(scenario_backup_dir(layout)).map(|d| d.count()).unwrap_or(0);
    let loc = layout.root.join("Localization");
    (translated, loc.join("scenarios-fr.tsv").is_file() || loc.join("scenarios-fr-auto.tsv").is_file())
}

fn merged_translations(manual_file: &Path, auto_file: &Path) -> Result<(std::collections::HashMap<String, String>, usize, usize), String> {
    let mut map = std::collections::HashMap::new();
    let auto = if auto_file.is_file() { quest::load_translations(auto_file)? } else { Default::default() };
    let auto_n = auto.len();
    map.extend(auto);
    let manual = if manual_file.is_file() { quest::load_translations(manual_file)? } else { Default::default() };
    let manual_n = manual.len();
    map.extend(manual);
    Ok((map, manual_n, auto_n))
}

pub fn quest_backup_dir(layout: &Layout) -> PathBuf {
    layout.user_data().join("Serveur-originaux").join("quests")
}

/// Nombre de quêtes actuellement traduites (= sauvegardées), et existence du fichier de traductions.
pub fn quest_status(layout: &Layout) -> (usize, bool) {
    let translated = std::fs::read_dir(quest_backup_dir(layout)).map(|d| d.count()).unwrap_or(0);
    (translated, quest_translations_file(layout).is_file() || quest_auto_translations_file(layout).is_file())
}

fn same_content(a: &Path, b: &Path) -> bool {
    match (std::fs::metadata(a), std::fs::metadata(b)) {
        (Ok(ma), Ok(mb)) if ma.len() == mb.len() => crate::util::sha256_file(a).ok() == crate::util::sha256_file(b).ok(),
        _ => false,
    }
}

pub fn status(layout: &Layout, client_dir: &Path) -> Status {
    if !payload_file(layout).is_file() {
        return Status::NoPayload;
    }
    let backups = backup_dir(layout);
    let translated = TEXT_FILES.iter().any(|f| {
        let b = backups.join(f);
        b.is_file() && !same_content(&b, &client_dir.join("dat").join(f))
    });
    if translated { Status::Translated } else { Status::Original }
}

/// Sauvegarde les originaux une seule fois (jamais écrasés ensuite : ce sont les fichiers de référence).
fn ensure_backups(layout: &Layout, client_dir: &Path) -> Result<usize, String> {
    let dir = backup_dir(layout);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut saved = 0;
    for f in TEXT_FILES {
        let (src, dst) = (client_dir.join("dat").join(f), dir.join(f));
        if src.is_file() && !dst.is_file() {
            std::fs::copy(&src, &dst).map_err(|e| format!("sauvegarde de {f} impossible : {e}"))?;
            saved += 1;
        }
    }
    Ok(saved)
}

/// Remet les fichiers d'origine dans le client. Renvoie le nombre de fichiers restaurés.
pub fn restore(layout: &Layout, client_dir: &Path) -> Result<usize, String> {
    let dir = backup_dir(layout);
    let mut restored = 0;
    for f in TEXT_FILES {
        let (src, dst) = (dir.join(f), client_dir.join("dat").join(f));
        if src.is_file() && !same_content(&src, &dst) {
            std::fs::copy(&src, &dst).map_err(|e| format!("restauration de {f} impossible : {e}"))?;
            restored += 1;
        }
    }
    Ok(restored)
}

/// Contrôle de relecture : déchiffre et décompresse chaque fichier texte du client et y cherche `needle`
/// (encodé comme le jeu, accents repliés). Renvoie, par fichier, le résultat (taille décodée, trouvé) ou l'erreur.
pub fn verify(client_dir: &Path, needle: &str) -> Vec<(String, Result<(usize, bool), String>)> {
    let folded = patch::encode_for_game(needle);
    TEXT_FILES
        .iter()
        .map(|f| {
            let result = (|| {
                let raw = std::fs::read(client_dir.join("dat").join(f)).map_err(|e| e.to_string())?;
                let le32 = |b: &[u8], o: usize| b.get(o..o + 4).map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]])).unwrap_or(0);
                let (data, crc_ok) = if ecd::is_ecd(&raw) {
                    let plain = ecd::decode_ecd(&raw).map_err(|e| e.to_string())?;
                    let ok = crc32fast::hash(&plain) == le32(&raw, 12);
                    (plain, ok)
                } else {
                    (raw, true)
                };
                let data = if jkr::is_jkr(&data) {
                    let header = |o: usize, n: usize| data.get(o..o + n).map(|b| b.iter().rev().fold(0u64, |a, x| a << 8 | *x as u64)).unwrap_or(0);
                    let desc = format!(
                        "CRC ECD {} ; JKR version {} type {} début {} taille annoncée {} ; fichier déchiffré {} octets",
                        if crc_ok { "bon" } else { "FAUX" },
                        header(4, 2),
                        header(6, 2),
                        header(8, 4),
                        header(12, 4),
                        data.len()
                    );
                    jkr::decompress_jkr(&data).map_err(|e| format!("{e} [{desc}]"))?
                } else {
                    data
                };
                let found = !folded.is_empty() && data.windows(folded.len()).any(|w| w == folded.as_slice());
                Ok((data.len(), found))
            })();
            (f.to_string(), result)
        })
        .collect()
}

/// Résultat d'une application : chaînes posées par fichier, et sections du paquet que `headers.json` ne décrit pas
/// encore (ignorées).
pub struct Applied {
    pub files: Vec<(String, usize)>,
    pub skipped: Vec<String>,
    /// Cibles des traductions communautaires en attente (`community.rs`), appliquées avant le paquet.
    pub community: usize,
}

/// Applique la traduction française en repartant des originaux.
pub fn apply(layout: &Layout, client_dir: &Path) -> Result<Applied, String> {
    let payload = payload_file(layout);
    if !payload.is_file() {
        return Err(format!("paquet de traduction absent : {}", payload.display()));
    }
    ensure_backups(layout, client_dir)?;
    restore(layout, client_dir)?;
    let auto = auto_payload_file(layout);
    let (community, _) = community::load(&community::dir(layout))?;
    let community_count = community::count_new(&community, &payload, "fr");
    let (results, skipped) =
        patch::apply_translations_with_fallback(&payload, Some(&community), Some(&auto), "fr", client_dir, true, true).map_err(|e| format!("{e:#}"))?;
    Ok(Applied { files: results.into_iter().map(|r| (r.file, r.count)).collect(), skipped, community: community_count })
}
