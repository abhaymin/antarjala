#!/usr/bin/env python3
"""Checks shared/lang/<code>.json against en.json: every key, the same {slots}, nothing left in English.
   tools/check-lang.py [code ...]"""
import json, pathlib, re, sys
D = pathlib.Path(__file__).parent.parent / "shared/lang"
en = json.loads((D / "en.json").read_text())
bad = 0
for code in sys.argv[1:] or sorted(p.stem for p in D.glob("*.json") if p.stem != "en"):
    t = json.loads((D / f"{code}.json").read_text())
    slots = lambda s: sorted(re.findall(r"\{\w+\}|%s", s))
    say = [f"missing: {k}" for k in en if not t.get(k, "").strip()]
    say += [f"not a key: {k}" for k in t if k not in en]
    say += [f"slots differ: {k} -> {v}" for k, v in t.items() if slots(k) != slots(v)]
    same = [k for k, v in t.items() if k == v and re.search("[a-z]{3}", k)]
    print(code, f"{len(t)}/{len(en)}", f"{len(say)} wrong", f"{len(same)} same as English: {same[:12]}")
    print("\n".join(say[:20]), end="\n" if say else "")
    bad += len(say)
sys.exit(bad > 0)
