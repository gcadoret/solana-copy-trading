"""Extract diagnostic layouts from official IDLs downloaded beside this script.

No trading support is implied by a layout: only buy/sell/sell_v2 on Pump
are decoded by this observer. Other layouts explain rejected transactions.
"""
import hashlib
import json
from pathlib import Path

root = Path(__file__).resolve().parent
layouts = []
sources = []
for filename in ("pump.json", "pump_amm.json"):
    raw = (root / filename).read_bytes()
    idl = json.loads(raw.decode("utf-8-sig"))
    sources.append({"file": filename, "sha256": hashlib.sha256(raw).hexdigest()})
    for ix in idl["instructions"]:
        names = [a["name"] for a in ix["accounts"]]
        layouts.append({
            "program": idl["address"], "name": ix["name"],
            "discriminator": ix["discriminator"],
            "user_index": names.index("user") if "user" in names else None,
            "is_swap": ix["name"].startswith(("buy", "sell")) or ix["name"] in
                       ("multi_hop_swap", "multi_hop_curve_swap"),
        })
snapshot = {"repository": "https://github.com/pump-fun/pump-public-docs",
            "commit": (root / "idl_commit.txt").read_text(encoding="utf-8-sig").strip(),
            "sources": sources, "instructions": layouts}
destination = root.parent / "src/modules/decoder/pump_fun/instruction_layouts.json"
header = {k: v for k, v in snapshot.items() if k != "instructions"}
text = json.dumps(header, indent=2)[:-2] + ',\n  "instructions": [\n'
text += ",\n".join("    " + json.dumps(ix, separators=(",", ":")) for ix in layouts)
destination.write_text(text + "\n  ]\n}\n", encoding="utf-8")
