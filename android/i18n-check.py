#!/usr/bin/env python3
"""The Android launcher's catalogs (android/assets/i18n/<lang>.json) against
its code (2026-12-06): every English text the code passes to Tr.t, Tr.f, Tr.k
or Tr.n is translated in every catalog, with the same {0}, {1}… placeholders,
and no catalog keeps a text the code no longer has. Russian gives the "other"
form of a plural as [few, many]. Run by android/build.sh; exit 1 on a gap.

  android/i18n-check.py           check
  android/i18n-check.py --keys    print the texts the code uses (JSON)
"""
import json
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent
LANGS = ["de", "fr", "es", "zh-Hans", "ru"]
LIT = r'"((?:[^"\\]|\\.)*)"'


def unescape(s):
    return re.sub(r'\\(.)', lambda m: {"n": "\n", "t": "\t"}.get(m.group(1), m.group(1)), s)


def keys():
    """English text → "" or, for a plural's forms, "one" / "other"."""
    out = {}
    for f in sorted((ROOT / "src").rglob("*.java")):
        src = f.read_text(encoding="utf-8")
        for m in re.finditer(r'\bTr\.[tfk]\(\s*' + LIT, src):
            out.setdefault(unescape(m.group(1)), "")
        for m in re.finditer(r'\bTr\.n\([^;]*?,\s*' + LIT + r',\s*' + LIT, src):
            out[unescape(m.group(1))] = "one"
            out[unescape(m.group(2))] = "other"
    return out


def holes(s):
    return sorted(set(re.findall(r'\{\d+\}', s)))


def fits(got, english, plural):
    """The same placeholders; a plural's form may say or leave out the count {0}."""
    if not plural:
        return got == english
    return set(got) - {"{0}"} == set(english) - {"{0}"}


def main():
    want = keys()
    if sys.argv[1:] == ["--keys"]:
        print(json.dumps(sorted(want), ensure_ascii=False, indent=1))
        return 0
    bad = []
    for lang in LANGS:
        path = ROOT / "assets" / "i18n" / f"{lang}.json"
        try:
            cat = json.loads(path.read_text(encoding="utf-8"))
        except Exception as e:  # noqa: BLE001 - any unreadable catalog is a gap
            bad.append(f"{lang}: {e}")
            continue
        for k, plural in want.items():
            v = cat.get(k)
            if v is None:
                bad.append(f"{lang}: missing {k!r}")
                continue
            forms = v if isinstance(v, list) else [v]
            if lang == "ru" and plural == "other" and (not isinstance(v, list) or len(v) != 2):
                bad.append(f"ru: {k!r} needs [few, many]")
            for form in forms:
                if not isinstance(form, str) or not form.strip():
                    bad.append(f"{lang}: empty {k!r}")
                elif not fits(holes(form), holes(k), plural):
                    bad.append(f"{lang}: placeholders of {k!r}: {holes(form)} instead of {holes(k)}")
        for k in cat:
            if k not in want:
                bad.append(f"{lang}: {k!r} is no longer in the code")
    for b in bad:
        print("i18n:", b, file=sys.stderr)
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
