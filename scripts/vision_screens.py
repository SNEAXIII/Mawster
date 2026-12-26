"""Browse into the vision screenshots on your machine, straight from RustFS.

Needs the RustFS keys in the environment; no DB, nothing deployed:
    RUSTFS_ACCESS_KEY=… RUSTFS_SECRET_KEY=… uv run --project api python scripts/vision_screens.py
then open http://127.0.0.1:8777 — bound to loopback only, never exposed.
"""

import argparse
import html
import json
import os
from collections import defaultdict
from concurrent.futures import ThreadPoolExecutor
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

import boto3
from botocore.config import Config

BUCKET = "vision"
LOW = 0.20
STYLE = "<meta charset=utf-8><body style='background:#111;color:#eee;font-family:sans-serif'>"

s3 = boto3.client(
    "s3",
    endpoint_url=os.environ.get("RUSTFS_ENDPOINT", "https://s3.mawster.app"),
    aws_access_key_id=os.environ["RUSTFS_ACCESS_KEY"],
    aws_secret_access_key=os.environ["RUSTFS_SECRET_KEY"],
    config=Config(signature_version="s3v4"),
    region_name="us-east-1",
)


def grouped(prefix: str, depth: int) -> dict[str, list[dict]]:
    """Objects under `prefix`, grouped by the key segment at `depth`, oldest group first."""
    groups: dict[str, list[dict]] = defaultdict(list)
    for page in s3.get_paginator("list_objects_v2").paginate(Bucket=BUCKET, Prefix=prefix):
        for obj in page.get("Contents", []):
            groups[obj["Key"].split("/")[depth]].append(obj)
    return dict(sorted(groups.items(), key=lambda kv: min(o["LastModified"] for o in kv[1])))


def chip(text: str, bad: bool) -> str:
    color = "#c0392b" if bad else "#2d6a4f"
    return f"<span style='background:{color};padding:4px 10px;border-radius:6px;margin-right:6px;font-weight:bold'>{text}</span>"


def summary(confidences: list[float], missing: int, failed: int | None) -> str:
    stats = "" if failed is None else chip(f"{failed} failed", failed > 0)
    stats += chip(f"{missing} missing cell(s)", missing > 0)
    stats += chip(f"{len(confidences)} cards", bad=False)
    if confidences:
        stats += chip(f"worst {min(confidences):.1%}", min(confidences) < LOW)
        stats += chip(f"avg {sum(confidences) / len(confidences):.1%}", bad=False)
    return stats


def read_result(key: str) -> dict:
    return json.loads(s3.get_object(Bucket=BUCKET, Key=key)["Body"].read())  # NOSONAR S7608 RustFS, no AWS owner


def index_page() -> str:
    imports = list(reversed(grouped("imports/", 1).items()))
    result_keys = [
        o["Key"] for _, objs in imports for o in objs if o["Key"].endswith("/result.json")
    ]
    with ThreadPoolExecutor(16) as pool:
        results = dict(zip(result_keys, pool.map(read_result, result_keys), strict=True))
    rows = []
    for import_id, objs in imports:
        screens = [o["Key"] for o in objs if "/screen." in o["Key"]]
        jobs = [results.get(k.rsplit("/", 1)[0] + "/result.json") for k in screens]
        done = [r for r in jobs if r is not None]
        confidences = [card["confidence"] for r in done for _, card in r["cells"]]
        stats = summary(confidences, sum(r["missing_cells"] for r in done), len(jobs) - len(done))
        rows.append(
            f"<tr><td><a href='/i/{import_id}'>{min(o['LastModified'] for o in objs):%Y-%m-%d %H:%M} UTC</a></td>"
            f"<td>{len(screens)} screen(s)</td><td style='padding:6px 0'>{stats}</td></tr>"
        )
    return f"{STYLE}<h2>Imports</h2><table>{''.join(rows)}</table>{'' if rows else 'Nothing left.'}"


def screen_block(n: int, prefix: str, screen: str) -> tuple[str, list[float], int, bool]:
    """One screen's HTML, plus its confidences, missing cells and whether it failed."""
    img = f"<img style='max-width:100%;margin-top:8px' src='/{screen}'>"
    try:
        result = read_result(f"{prefix}/result.json")
    except s3.exceptions.NoSuchKey:
        head = chip("NO RESULT — job failed or still pending", bad=True)
        return f"<h3>#{n}</h3>{head}{img}", [], 0, True
    cells = sorted(result["cells"], key=lambda c: c[1]["confidence"])
    confidences = [card["confidence"] for _, card in cells]
    missing = result["missing_cells"]
    unnamed = sum(card["champion_name"] is None for _, card in cells)
    head = summary(confidences, missing, None) + (
        chip(f"{unnamed} unnamed", bad=True) if unnamed else ""
    )
    rows = "".join(
        f"<tr style='color:{'#ff6b6b' if card['confidence'] < LOW else '#aaa'}'><td>{cell}</td>"
        f"<td>{html.escape(card['champion_name'] or '???')}</td><td>{card['stars']}★ r{card.get('rank', '?')}</td>"
        f"<td style='text-align:right'>{card['confidence']:.1%}</td></tr>"
        for cell, card in cells
    )
    low = sum(c < LOW for c in confidences)
    table = f"<details {'open' if low else ''}><summary>{low} card(s) under {LOW:.0%}</summary><table>{rows}</table></details>"
    return f"<h3>#{n}</h3>{head}{table}{img}", confidences, missing, False


def import_page(import_id: str) -> str:
    blocks, confidences, missing, failed = [], [], 0, 0
    for n, (job_id, objs) in enumerate(grouped(f"imports/{import_id}/", 2).items(), 1):
        screen = next((o["Key"] for o in objs if "/screen." in o["Key"]), "")
        block, job_confidences, job_missing, job_failed = screen_block(
            n, f"imports/{import_id}/{job_id}", screen
        )
        blocks.append(f"<div style='border-top:1px solid #333;padding:12px 0'>{block}</div>")
        confidences += job_confidences
        missing += job_missing
        failed += job_failed
    head = summary(confidences, missing, failed)
    return (
        f"{STYLE}<a href='/'>← imports</a><h2>{html.escape(import_id)}</h2>{head}{''.join(blocks)}"
    )


class Handler(BaseHTTPRequestHandler):
    def do_GET(self) -> None:
        path = self.path.strip("/")
        if path.startswith("imports/") and "/screen." in path:
            obj = s3.get_object(Bucket=BUCKET, Key=path)  # NOSONAR S7608 RustFS, no AWS owner
            body, kind = obj["Body"].read(), obj["ContentType"]
        else:
            page = import_page(path[2:]) if path.startswith("i/") else index_page()
            body, kind = page.encode(), "text/html; charset=utf-8"
        self.send_response(200)
        self.send_header("Content-Type", kind)
        self.end_headers()
        self.wfile.write(body)


def main() -> None:
    parser = argparse.ArgumentParser(prog="vision_screens")
    parser.add_argument("--port", type=int, default=8777)
    parser.add_argument(
        "--low", type=float, default=0.20, help="confidence flagged as low (0.20 = 20%%)"
    )
    args = parser.parse_args()
    global LOW
    LOW, port = args.low, args.port
    print(f"http://127.0.0.1:{port}")  # NOSONAR S5332 loopback only
    ThreadingHTTPServer(("127.0.0.1", port), Handler).serve_forever()


if __name__ == "__main__":
    main()
