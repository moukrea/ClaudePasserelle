#!/usr/bin/env bash
set -euo pipefail
python3 - <<'PY'
names = ["gateway","auth","billing","search","mailer","reports","ledger","catalog","inventory","shipping",
         "pricing","reviews","media","audit","notify","export","import_","scheduler","metrics","archive"]
out = ['"""Service registry. Generated once, then maintained by hand."""', "", "from dataclasses import dataclass", "",
       "", "@dataclass", "class Service:", "    name: str", "    host: str", "    port: int", "    timeout: int",
       "    retries: int", "    replicas: int", "    enabled: bool", "", ""]
for i, n in enumerate(names):
    out += [f"# --- {n} " + "-" * (60 - len(n)),
            f"{n.upper().rstrip('_')} = Service(",
            f'    name="{n.rstrip("_")}",',
            f'    host="{n.rstrip("_")}.svc.example",',
            f"    port={8000 + i},",
            "    timeout=30,",
            "    retries=3,",
            "    replicas=2,",
            "    enabled=True,",
            ")", "", ""]
out += ["ALL = [" + ", ".join(n.upper().rstrip('_') for n in names) + "]", ""]
open("services.py", "w").write("\n".join(out))
PY
