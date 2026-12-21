# -*- coding: utf-8 -*-
import glob, os, sys
sys.path.insert(0, os.path.dirname(__file__))
from l10n_zh import TRANSLATIONS

os.chdir(os.path.join(os.path.dirname(__file__), '..'))

targets = (
    glob.glob('crates/app/src/*.rs')
    + glob.glob('crates/app/ui/*.slint')
    + glob.glob('crates/core/src/*.rs')
    + glob.glob('crates/core/tests/*.rs')
)

def fix_quotes(zh):
    # bare " inside a translated value would close the Rust/Slint string early;
    # turn them into Chinese curly quotes. Already-escaped \" stays as is.
    out, opening = [], True
    for i, c in enumerate(zh):
        if c == '"' and (i == 0 or zh[i - 1] != '\\'):
            out.append('\u201c' if opening else '\u201d')
            opening = not opening
        else:
            out.append(c)
    return ''.join(out)

hits = {en: 0 for en, _ in TRANSLATIONS}
for path in targets:
    src = open(path, encoding='utf-8').read()
    orig = src
    for en, zh in TRANSLATIONS:
        zh = fix_quotes(zh)
        needle = '"' + en + '"'
        if needle in src:
            n = src.count(needle)
            src = src.replace(needle, '"' + zh + '"')
            hits[en] += n
    if src != orig:
        open(path, 'w', encoding='utf-8', newline='').write(src)

missed = [en for en, n in hits.items() if n == 0]
print("replaced:", sum(1 for n in hits.values() if n), "keys;",
      sum(hits.values()), "occurrences")
print("zero-hit keys ({}):".format(len(missed)))
for m in missed:
    print("  ", repr(m))