"""Checks the history database conversion (format 1 -> 2) on a copy of a real database.

The real database is only read: it is copied twice with SQLite's online backup, which is
safe while MiniDebit is running. One copy stays as the reference, the other is converted by
running MiniDebit in diagnostic mode (--history-db), then both are compared row by row.

Usage: python -I scripts/verifier-migration-base.py [--exe PATH] [--source PATH]
The report is printed and written to resultats/migration-base.txt (no path, no traffic detail).
"""
import argparse, os, shutil, sqlite3, subprocess, sys, tempfile, time

root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
parser = argparse.ArgumentParser()
parser.add_argument("--exe", default=os.path.join(root, "dist", "MiniDebit.exe"))
parser.add_argument("--source", default=os.path.join(os.environ["LOCALAPPDATA"], "MiniDebit", "traffic.sqlite"))
args = parser.parse_args()
args.exe = os.path.abspath(args.exe)

work = tempfile.mkdtemp(prefix="minidebit-migration-")
reference, converted = os.path.join(work, "reference.sqlite"), os.path.join(work, "converted.sqlite")
lines = []
def report(text):
    print(text); lines.append(text)

try:
    source = sqlite3.connect(f"file:{args.source}?mode=ro", uri=True)
    if source.execute("SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='measurements'").fetchone()[0] != 1:
        sys.exit("The source database is not in format 1: nothing to check.")
    target = sqlite3.connect(reference)
    # Small steps release the read lock between them, so a running MiniDebit keeps writing.
    source.backup(target, pages=2000, sleep=0.02)
    target.close(); source.close()
    shutil.copyfile(reference, converted)
    size_before = os.path.getsize(converted)

    started = time.monotonic()
    process = subprocess.Popen([args.exe, "--smoke-report", os.path.join(work, "smoke.json"), "--history-db", converted])
    shrink = None
    while process.poll() is None:
        if shrink is None and os.path.getsize(converted) < size_before * 0.9: shrink = time.monotonic() - started
        time.sleep(0.05)
    if process.returncode != 0: sys.exit(f"MiniDebit exited with code {process.returncode}.")

    db = sqlite3.connect(converted)
    db.execute("ATTACH DATABASE ? AS old", (reference,))
    one = lambda sql: db.execute(sql).fetchone()[0]
    old_rows, old_max = db.execute("SELECT COUNT(*), MAX(id) FROM old.measurements").fetchone()
    kept = one(f"SELECT COUNT(*) FROM main.samples WHERE id <= {old_max}")
    first_kept = one("SELECT MIN(timestamp_utc_ms) FROM main.samples")
    purged = one(f"SELECT COUNT(*) FROM old.measurements WHERE timestamp_utc_ms < {first_kept}")
    columns = ["timestamp_utc_ms", "session_id", "adapter_id", "adapter_name", "interval_ms", "elapsed_seconds",
               "received_bytes", "sent_bytes", "down_bytes_per_second", "up_bytes_per_second"]
    different = one("SELECT COUNT(*) FROM old.measurements o JOIN main.measurements n ON n.id = o.id WHERE "
                    + " OR ".join(f"n.{c} IS NOT o.{c}" for c in columns))
    size_after = os.path.getsize(converted)
    report(f"Rows before conversion      : {old_rows}")
    report(f"Rows kept after conversion  : {kept}")
    report(f"Rows purged by retention    : {purged} (older than the retention period, removed by the normal purge)")
    report(f"Rows lost                   : {old_rows - kept - purged}")
    report(f"Rows with a different value : {different} (all {len(columns)} columns compared through the 'measurements' view)")
    report(f"New rows written afterwards : {one(f'SELECT COUNT(*) FROM main.samples WHERE id > {old_max}')}")
    report(f"Sessions and adapters       : {one('SELECT COUNT(*) FROM main.sources')} source rows")
    report(f"Size                        : {size_before / 1048576:.1f} MiB -> {size_after / 1048576:.1f} MiB "
           f"({100 - size_after * 100 / size_before:.0f} % smaller, {size_after / max(1, one('SELECT COUNT(*) FROM main.samples')):.0f} bytes per row)")
    report(f"Conversion time             : about {shrink:.1f} s after launch, application start included" if shrink
           else "Conversion time             : not observed")
    report(f"Integrity                   : {one('PRAGMA main.integrity_check')}, format {one('PRAGMA main.user_version')}, "
           f"auto_vacuum {one('PRAGMA main.auto_vacuum')}, free pages {one('PRAGMA main.freelist_count')}")
    ok = old_rows - kept - purged == 0 and different == 0 and one("PRAGMA main.integrity_check") == "ok" and one("PRAGMA main.user_version") == 2
    report("RESULT: " + ("conversion verified" if ok else "CONVERSION PROBLEM"))
    db.close()
    os.makedirs(os.path.join(root, "resultats"), exist_ok=True)
    with open(os.path.join(root, "resultats", "migration-base.txt"), "w", encoding="utf-8") as output:
        output.write(time.strftime("%Y-%m-%d %H:%M") + "\n" + "\n".join(lines) + "\n")
    sys.exit(0 if ok else 1)
finally:
    shutil.rmtree(work, ignore_errors=True)
