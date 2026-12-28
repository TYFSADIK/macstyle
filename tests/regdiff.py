#!/usr/bin/env python3
"""Compares two registry exports (regedit /E, UTF-16): every key and value. Keys Windows itself
creates while macstyle runs (the certificate store on the first HTTPS download, Explorer's caches,
Wine's font cache)
are left out. Prints the differences; exit code 1 when there are any."""
import re, sys
NOISE = re.compile(r'(?i)(\\Wine\\Fonts\\Cache)|\\(SystemCertificates|MuiCache|RecentDocs|Streams|SessionInfo|UserAssist|BagMRU|Bags)(\\|$)')
def load(path):
    keys, cur = {}, None
    data = open(path, 'rb').read().decode('utf-16', errors='replace').replace('\r', '')
    lines = data.split('\n')
    i = 0
    while i < len(lines):
        l = lines[i]
        while l.endswith('\\') and i + 1 < len(lines):   # continued hex values
            i += 1; l = l[:-1] + lines[i].strip()
        i += 1
        if l.startswith('[') and l.endswith(']'):
            cur = l[1:-1]
            keys.setdefault(cur, set()) if not NOISE.search(cur) else None
            if NOISE.search(cur): cur = None
        elif cur and l and not l.startswith('#'):
            keys[cur].add(l)
    return keys
a, b = load(sys.argv[1]), load(sys.argv[2])
diff = []
for k in sorted(set(a) | set(b)):
    if k not in b: diff.append(f'- key gone: {k}')
    elif k not in a: diff.append(f'+ key added: {k}')
    else:
        for v in sorted(a[k] - b[k]): diff.append(f'- {k}: {v}')
        for v in sorted(b[k] - a[k]): diff.append(f'+ {k}: {v}')
print('\n'.join(diff))
sys.exit(1 if diff else 0)
