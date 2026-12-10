"""Bases d'essai pour la reprise du graphique de la version Rust (scripts/verifier-rust.ps1).

  creer  CHEMIN --cartes ID[,ID...] [--format 1|2]
      Crée une base jetable au format de la version C# : pour chaque carte, une mesure par
      seconde sur les 280 dernières secondes, avec un trou de 40 s (coupure de la courbe), plus
      une carte étrangère au débit énorme, qui ne doit jamais apparaître dans le graphique.
      Affiche le nombre de mesures par carte.
  copier CHEMIN [--source BASE]
      Copie la base réelle de la version C# par l'API de sauvegarde SQLite, par petits pas : sûr
      pendant que MiniDébit enregistre. La base réelle est ouverte en lecture seule.

Usage : python -I scripts/base-essai-rust.py creer|copier ...
"""
import argparse, math, os, sqlite3, time

FORMAT_2 = """
CREATE TABLE sources (id INTEGER PRIMARY KEY, session_id TEXT NOT NULL, adapter_id TEXT NOT NULL,
    adapter_name TEXT NOT NULL, interval_ms INTEGER NOT NULL, UNIQUE(session_id, adapter_id, adapter_name, interval_ms));
CREATE TABLE samples (id INTEGER PRIMARY KEY, timestamp_utc_ms INTEGER NOT NULL, source_id INTEGER NOT NULL,
    elapsed_seconds REAL NOT NULL, received_bytes INTEGER NOT NULL, sent_bytes INTEGER NOT NULL);
CREATE INDEX samples_time ON samples(timestamp_utc_ms);
CREATE VIEW measurements AS SELECT m.id, m.timestamp_utc_ms, s.session_id, s.adapter_id, s.adapter_name, s.interval_ms,
    m.elapsed_seconds, CAST(m.received_bytes AS REAL) AS received_bytes, CAST(m.sent_bytes AS REAL) AS sent_bytes,
    m.received_bytes / m.elapsed_seconds AS down_bytes_per_second, m.sent_bytes / m.elapsed_seconds AS up_bytes_per_second
    FROM samples m JOIN sources s ON s.id = m.source_id;
PRAGMA user_version=2;
"""
FORMAT_1 = """
CREATE TABLE measurements (id INTEGER PRIMARY KEY, timestamp_utc_ms INTEGER NOT NULL, session_id TEXT NOT NULL,
    adapter_id TEXT NOT NULL, adapter_name TEXT NOT NULL, interval_ms INTEGER NOT NULL, elapsed_seconds REAL NOT NULL,
    received_bytes REAL NOT NULL, sent_bytes REAL NOT NULL, down_bytes_per_second REAL NOT NULL, up_bytes_per_second REAL NOT NULL);
"""

parser = argparse.ArgumentParser()
parser.add_argument("action", choices=["creer", "copier"])
parser.add_argument("chemin")
parser.add_argument("--cartes", default="")
parser.add_argument("--format", type=int, choices=[1, 2], default=2)
parser.add_argument("--source", default=os.path.join(os.environ["LOCALAPPDATA"], "MiniDebit", "traffic.sqlite"))
args = parser.parse_args()

for suffix in ("", "-journal"):
    if os.path.exists(args.chemin + suffix): os.remove(args.chemin + suffix)

if args.action == "copier":
    source = sqlite3.connect(f"file:{args.source}?mode=ro", uri=True)
    target = sqlite3.connect(args.chemin)
    # Par petits pas, le verrou de lecture est relâché entre deux : MiniDébit continue d'écrire.
    source.backup(target, pages=2000, sleep=0.02)
    target.close(); source.close()
    print(os.path.getsize(args.chemin))
else:
    now = int(time.time() * 1000)
    db = sqlite3.connect(args.chemin)
    db.executescript(FORMAT_2 if args.format == 2 else FORMAT_1)
    rows = 0
    for card in [c for c in args.cartes.split(",") if c] + ["{CARTE-ETRANGERE}"]:
        foreign = card == "{CARTE-ETRANGERE}"
        if args.format == 2:
            db.execute("INSERT INTO sources(session_id, adapter_id, adapter_name, interval_ms) VALUES ('essai', ?, 'Carte', 1000)", (card,))
            source_id = db.execute("SELECT last_insert_rowid()").fetchone()[0]
        count = 0
        for second in range(280, 4, -1):
            if 150 >= second > 110 and not foreign: continue  # Trou : MiniDébit fermé pendant 40 s.
            received = 50_000_000 if foreign else int(180_000 + 150_000 * math.sin(second / 9) + 60_000 * math.sin(second / 2.3))
            sent = 50_000_000 if foreign else int(60_000 + 45_000 * math.cos(second / 14))
            stamp = now - second * 1000
            if args.format == 2:
                db.execute("INSERT INTO samples(timestamp_utc_ms, source_id, elapsed_seconds, received_bytes, sent_bytes) VALUES (?,?,1.0,?,?)",
                           (stamp, source_id, received, sent))
            else:
                db.execute("INSERT INTO measurements(timestamp_utc_ms, session_id, adapter_id, adapter_name, interval_ms, elapsed_seconds,"
                           " received_bytes, sent_bytes, down_bytes_per_second, up_bytes_per_second) VALUES (?, 'essai', ?, 'Carte', 1000, 1.0, ?, ?, ?, ?)",
                           (stamp, card, received, sent, received, sent))
            count += 1
        if not foreign: rows = count
    db.commit(); db.close()
    print(rows)
