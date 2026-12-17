import json, sys
repo, rel, out = sys.argv[1], sys.argv[2], sys.argv[3]
lines = open(f"{repo}/{rel}", errors="replace").read().split("\n")
def find(text, after=0):
    for t in (text, text.replace('": "', '":"')):
        for i, l in enumerate(lines):
            if i >= after - 1 and t in l: return i + 1
    raise SystemExit("no line: " + text)
def ev(text, after=0):
    n = find(text, after)
    if text not in lines[n-1]: text = text.replace('": "', '":"')
    return [{"file": rel, "line": n, "text": text if len(text) <= 400 else text[:400]}]
ids = ["NON-101","NON-102","NON-103","NON-104","NON-105","NON-106"]
titles = {"NON-101":"Epic: multi-repo maps","NON-102":"roots.json format","NON-103":"Checker reads several roots","NON-104":"nonio roots update","NON-105":"Requests between roots","NON-106":"<img src=x onerror=alert(1)> Measure on public repos"}
blocks = [("NON-102","NON-103"),("NON-102","NON-104"),("NON-103","NON-105"),("NON-104","NON-106"),("NON-105","NON-106")]
status = {"NON-101":"in_progress","NON-102":"done","NON-103":"done","NON-104":"in_progress","NON-105":"todo","NON-106":"todo"}
areas = [{"id":"done","label":"Done"},{"id":"in_progress","label":"In progress"},{"id":"todo","label":"To do"}]
nodes, edges = [], []
for i in ids:
    start = find(f'"id": "{i}"')
    nodes.append({"id": i, "area": status[i], "kind": "entry" if i=="NON-101" else "step", "name": f"{i} {titles[i]}"[:80],
                  "explain": {"concept": titles[i]}, "evidence": ev(f'"id": "{i}"')})
for a, b in blocks:
    start = find(f'"id": "{a}"')
    edges.append({"id": f"{a}-blocks-{b}", "from": a, "to": b, "kind": "then", "label": "blocks", "evidence": ev(f'"{b}"', start)})
for i in ids[1:]:
    start = find(f'"id": "{i}"')
    edges.append({"id": f"{i}-parent", "from": "NON-101", "to": i, "kind": "then", "label": "parent of", "evidence": ev('"parent": "NON-101"', start)})
mode = sys.argv[4] if len(sys.argv) > 4 else ""
if "lies" in mode:
    # reversed direction, and an invented dependency, each citing a real line
    edges.append({"id":"reversed","from":"NON-106","to":"NON-105","kind":"then","label":"blocks","evidence":ev('"NON-106"', find('"id": "NON-105"'))})
    edges.append({"id":"invented","from":"NON-106","to":"NON-102","kind":"then","label":"blocks","evidence":ev('"id": "NON-106"')})
    nodes.append({"id":"ghost","area":"todo","kind":"step","name":"NON-999 Rewrite everything","evidence":ev('"status": "todo"')})
if "mixed" in mode:
    areas.append({"id":"code","label":"Code"})
    nodes.append({"id":"loadRoots","area":"code","kind":"step","name":"Reads roots.json","symbol":"src/roots.ts#loadRoots","evidence":[{"file":"src/roots.ts","line":1,"text":"export function loadRoots"}]})
    edges.append({"id":"touches","from":"NON-102","to":"loadRoots","kind":"then","label":"changes","evidence":ev('"id": "NON-102"')})
    edges.append({"id":"fakecall","from":"NON-102","to":"loadRoots","kind":"calls","label":"calls","evidence":ev('"id": "NON-102"')})
m = {"version":1,"question":"What blocks what in the multi-repo epic?","areas":areas,"nodes":nodes,"edges":edges,"absences":[],
     "tour":[{"id":"t1","title":"The epic","text":"The epic has five tasks. The format blocks the checker and the update command.","focus":{"nodes":["NON-101","NON-102"],"edges":[]}}]}
json.dump(m, open(out,"w"), indent=1)
