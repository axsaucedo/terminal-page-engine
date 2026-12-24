"""Fail if something from FORBIDDEN.md is in Cargo.lock or in the source. The list is read from the page itself, so there is one list.
Source of truth: our own rule."""
import pathlib, re, sys

root = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else '.')
text = (pathlib.Path(__file__).parent.parent / 'FORBIDDEN.md').read_text()
names = lambda head: re.findall(r'`([\w-]+)`', next(p for p in text.split('\n') if p.startswith(head)).split(':', 1)[1])
crates, system = names('**Crates**'), names('**System parts:**') + ['WebKit', 'WKWebView']
assert len(crates) > 20 and len(system) > 4, 'FORBIDDEN.md could not be read'

found = []
lock = root / 'Cargo.lock'
if lock.exists():
    used = {n.replace('_', '-') for n in re.findall(r'^name = "(.+)"', lock.read_text(), re.M)}
    found += [f'Cargo.lock: {c}' for c in crates if c.replace('_', '-') in used]
for f in sorted((root / 'src').rglob('*')):
    if f.is_file():
        source = f.read_text(errors='replace')
        found += [f'{f}: {s}' for s in system if re.search(rf'\b{s}', source)]
print('\n'.join(found) or 'nothing forbidden')
sys.exit(bool(found))
