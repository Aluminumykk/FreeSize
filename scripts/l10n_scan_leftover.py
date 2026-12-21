import re, glob, os
os.chdir(os.path.join(os.path.dirname(__file__), '..'))
pat = re.compile(r'"([A-Z][a-z]+(?: [a-z\x27]+){1,4})"')
seen = {}
for f in glob.glob('crates/app/src/*.rs') + glob.glob('crates/app/ui/*.slint'):
    for i, line in enumerate(open(f, encoding='utf-8'), 1):
        s = line.strip()
        if s.startswith('//'):
            continue
        for m in pat.finditer(line):
            seen.setdefault(m.group(1), []).append(f.replace('\\', '/').split('/')[-1] + ':' + str(i))
for k in sorted(seen):
    print(k, '->', seen[k][:2])