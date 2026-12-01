"""Download the OpenRouter catalogue of tool-capable models to work/dl/or_tools.json.
Usage: python3 -I tools/fetch_openrouter.py"""
import json, os, urllib.request
# Layout: this script lives in <repo>/.claude/skills/update-model-ranking/tools/. SKILL is the skill
# directory (tools/, config/, template/, reports/, work/); the repo root keeps only .env and data/state.json.
REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))   # = SKILL
out = os.path.join(REPO, 'work', 'dl', 'or_tools.json')
os.makedirs(os.path.dirname(out), exist_ok=True)
req = urllib.request.Request('https://openrouter.ai/api/v1/models?supported_parameters=tools', headers={'User-Agent': 'model-ranking refresh'})
data = json.loads(urllib.request.urlopen(req, timeout=120).read())
json.dump(data, open(out, 'w'), ensure_ascii=False)
print(len(data['data']), 'tool-capable models ->', out)
