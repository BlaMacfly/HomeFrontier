"""Complète hors ligne les traductions françaises du client MHFrontier.

Lit les CSV officiels et traduit uniquement les cellules françaises vides avec
le modèle NLLB local déjà installé par traduire-quetes. Le JSON est enregistré
par lots et peut être repris après interruption.
"""
from __future__ import annotations

import argparse
import atexit
import csv
import ctypes
import json
import re
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
MODEL = ROOT / "Tools" / "traduire-quetes" / "modele-nllb-600M"
PYTHON_TOOLS = ROOT / "Tools" / "traduire-quetes"
sys.path.insert(0, str(PYTHON_TOOLS))
from traduire_quetes import load_glossary, apply_glossary

JP = re.compile(r"[\u3040-\u30ff\u3400-\u9fff]")
TOKEN = re.compile(r"(?:\{[^{}]+\}|~C\d\d|@[A-Z]+|%\d*\$?[a-zA-Z]|\\[nrt])")
INVENTED_CLIENT_SHORT = re.compile(
    r"^\W*(?:je ne sais pas|je ne suis pas|je vous en prie|quoi qu'il en soit|il y a |il s'agit|c'est |ce n'est|"
    r"j'ai |je suis |je l'ai|je vais|je |nous |vous |tu |ils |elles |il a |il est |elle est |ils sont |elles sont |"
    r"oh\b|merci|bonjour|s'il vous plaît)", re.IGNORECASE)


def read_csv(path: Path):
    with path.open("r", encoding="utf-8-sig", newline="") as f:
        yield from csv.DictReader(f)


def keep_windows_awake():
    """Empêche la veille système jusqu'à la fin du lot, puis rend le réglage normal."""
    if sys.platform != "win32":
        return
    kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
    set_state = kernel32.SetThreadExecutionState
    set_state.argtypes = [ctypes.c_uint]
    set_state.restype = ctypes.c_uint
    continuous, system_required = 0x80000000, 0x00000001
    if not set_state(continuous | system_required):
        print("Avertissement : Windows pourrait passer en veille avant la fin.", flush=True)
        return
    atexit.register(set_state, continuous)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("-Racine", "--racine", type=Path, required=True, help="Installation HomeFrontier")
    ap.add_argument("-CSV", "--csv", type=Path, help="Dossier translations/fr des sources installées (détection automatique par défaut)")
    ap.add_argument("--inventaire", type=Path, help="Inventaire complet produit par --do client-inventory")
    ap.add_argument("--lot", type=int, default=256)
    args = ap.parse_args()
    keep_windows_awake()
    loc = args.racine / "Localization"
    if args.csv is None:
        candidates = sorted(loc.joinpath("client-source").glob("*/translations/fr"))
        args.csv = candidates[0] if candidates else Path.home() / "AppData/Local/Temp/homefrontier-mhft-csv"
    output = loc / "translations-fr-auto.json"
    cache_file = loc / "translations-fr-auto-cache.json"
    report = loc / "translations-fr-auto-rapport.tsv"
    inventory_file = args.inventaire or loc / "client-inventory.json"
    if not MODEL.is_dir() or not (PYTHON_TOOLS / ".venv/Scripts/python.exe").is_file():
        raise SystemExit(f"Modèle ou environnement NLLB absent : {MODEL}")
    import ctranslate2
    from transformers import AutoTokenizer

    # Vocabulaire spécialisé déjà validé pour les quêtes et réutilisable pour les objets.
    glossary = load_glossary(PYTHON_TOOLS / "glossaire.tsv")
    tok = AutoTokenizer.from_pretrained(str(MODEL), src_lang="jpn_Jpan")
    translator = ctranslate2.Translator(str(MODEL), device="cpu", compute_type="int8", intra_threads=8)

    cache = json.loads(cache_file.read_text("utf-8")) if cache_file.exists() else {}
    payload = json.loads(output.read_text("utf-8")) if output.exists() else {"fr": {}}
    sections = payload.setdefault("fr", {})
    pending = []
    source_by_key = {}
    csv_indexes = {}
    csvs = sorted(args.csv.rglob("*.csv"))
    for file in csvs:
        xpath = file.relative_to(args.csv).with_suffix("").as_posix()
        rows = list(read_csv(file))
        csv_indexes[xpath] = {str(row.get("index", "")) for row in rows}
        dest = sections.setdefault(xpath, [])
        existing = {str(e.get("index")) for e in dest if e.get("target")}
        for row in rows:
            src, target, idx = row.get("source", "").strip(), row.get("target", "").strip(), row.get("index", "")
            if not src or target or str(idx) in existing:
                continue
            key = src
            source_by_key.setdefault(key, []).append((xpath, str(idx), src))
            if key not in cache:
                pending.append(key)
    extra_rows = 0
    primary_file = loc / "translations-fr.json"
    primary = json.loads(primary_file.read_text("utf-8")) if primary_file.is_file() else {"fr": {}}
    primary_indices = {}
    for xpath, entries in primary.get("fr", {}).items():
        primary_indices[xpath] = {
            str(e.get("index")) for e in entries
            if e.get("target") and e.get("target") != e.get("source")
        }
    if inventory_file.is_file():
        inventory = json.loads(inventory_file.read_text("utf-8"))
        for xpath, rows in inventory.items():
            dest = sections.setdefault(xpath, [])
            existing_auto = {str(e.get("index")) for e in dest if e.get("target")}
            for row in rows:
                idx, src = str(row.get("index", "")), row.get("source", "").strip()
                if not src or idx in csv_indexes.get(xpath, set()) or idx in primary_indices.get(xpath, set()) or idx in existing_auto:
                    continue
                source_by_key.setdefault(src, []).append((xpath, idx, src))
                extra_rows += 1
                if src in cache:
                    dest.append({"index": idx, "source": src, "target": cache[src]})
                    existing_auto.add(idx)
                else:
                    pending.append(src)
    else:
        print(f"Inventaire complet absent ({inventory_file}) ; seules les lignes des CSV seront traitées.", flush=True)
    pending = list(dict.fromkeys(pending))
    total = len(pending)
    print(f"{len(csvs)} sections ; {total} textes uniques à traduire ; sortie {output}", flush=True)

    # Marqueurs inertes préservant strictement les commandes du jeu.
    def protect(s):
        found = TOKEN.findall(s)
        for i, token in enumerate(found):
            s = s.replace(token, f" ZXQMARK{i}QXZ ", 1)
        return s, found

    errors = []
    started = time.time()
    for start in range(0, total, args.lot):
        batch = pending[start:start + args.lot]
        translated = [None] * len(batch)
        for language in ("jp", "en"):
            positions = [i for i, s in enumerate(batch) if (bool(JP.search(s)) == (language == "jp"))]
            if not positions:
                continue
            src_lang = "jpn_Jpan" if language == "jp" else "eng_Latn"
            tok.src_lang = src_lang
            prepared = [protect(apply_glossary(batch[i], glossary) if language == "jp" else batch[i]) for i in positions]
            tokenized = [tok.convert_ids_to_tokens(tok.encode(text)) for text, _ in prepared]
            try:
                results = translator.translate_batch(tokenized, target_prefix=[["fra_Latn"]] * len(positions),
                    beam_size=2, max_decoding_length=180, repetition_penalty=1.15)
                for pos, (_, markers), result in zip(positions, prepared, results):
                    out = tok.decode(tok.convert_tokens_to_ids(result.hypotheses[0][1:]), skip_special_tokens=True).strip()
                    for n, marker in enumerate(markers):
                        out = out.replace(f"ZXQMARK{n}QXZ", marker)
                    translated[pos] = out or batch[pos]
            except Exception as exc:
                for pos in positions:
                    translated[pos] = batch[pos]
                    errors.append((batch[pos], str(exc)))

        for key, value in zip(batch, translated):
            cache[key] = value
            for xpath, idx, src in source_by_key.get(key, []):
                sections.setdefault(xpath, []).append({"index": idx, "source": src, "target": value})
        # Atomically flush both the resumable cache and launcher payload.
        tmp = output.with_suffix(".json.tmp")
        tmp.write_text(json.dumps(payload, ensure_ascii=False, separators=(",", ":")), "utf-8")
        tmp.replace(output)
        cache_file.write_text(json.dumps(cache, ensure_ascii=False), "utf-8")
        done = min(start + len(batch), total)
        elapsed = time.time() - started
        eta = (elapsed / done * (total - done)) if done else 0
        print(f"{done}/{total} textes uniques ; environ {eta/3600:.1f} h restantes", flush=True)

    with report.open("w", encoding="utf-8", newline="") as f:
        w = csv.writer(f, delimiter="\t", lineterminator="\n")
        w.writerow(["source", "fr", "statut"])
        for src in sorted(cache):
            out = cache[src]
            short_source = len(src) <= 24 and not any(mark in src for mark in "。！？\n")
            invented = bool(JP.search(src) and short_source and INVENTED_CLIENT_SHORT.search(out))
            if invented:
                out = src
            w.writerow([src.replace("\n", "\\n"), out.replace("\n", "\\n"),
                        "japonais conservé : phrase inventée par le modèle" if invented else "à relire"])
        for src, error in errors:
            w.writerow([src, "", f"erreur modèle : {error}"])
    # Ne pas appliquer de faux sens identifiables sur des noms courts. Les traductions
    # officielles ont déjà été soustraites et restent prioritaires dans le launcher.
    rejected = 0
    for entries in sections.values():
        for entry in entries:
            src = entry.get("source", "")
            out = entry.get("target", "")
            short_source = len(src) <= 24 and not any(mark in src for mark in "。！？\n")
            if JP.search(src) and short_source and INVENTED_CLIENT_SHORT.search(out):
                entry["target"] = src
                rejected += 1
    tmp = output.with_suffix(".json.tmp")
    tmp.write_text(json.dumps(payload, ensure_ascii=False, separators=(",", ":")), "utf-8")
    tmp.replace(output)
    print(f"Terminé : {sum(len(v) for v in sections.values())} entrées auto dans {output} ; {rejected} faux sens écartés", flush=True)


if __name__ == "__main__":
    main()
