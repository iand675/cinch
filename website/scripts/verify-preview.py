"""Check the built catalogue's navigable surface and actual downloadable archives."""
from pathlib import Path
from html.parser import HTMLParser
from urllib.parse import urlsplit, unquote
import json

root = Path(__file__).resolve().parents[1] / 'dist'
class Page(HTMLParser):
    def __init__(self, path):
        super().__init__()
        self.ids = set()
        self.links = []
        self.duplicates = []
        self.feed(path.read_text())
    def handle_starttag(self, tag, attrs):
        values = dict(attrs)
        if 'id' in values:
            if values['id'] in self.ids: self.duplicates.append(values['id'])
            self.ids.add(values['id'])
        if tag == 'a' and values.get('href'): self.links.append(values['href'])

cache = {}
def page(path):
    if path not in cache: cache[path] = Page(path)
    return cache[path]
def resolve(path):
    file = root / unquote(path).lstrip('/')
    return file / 'index.html' if not file.suffix or file.is_dir() else file

pages = sorted((root / 'packages').rglob('*.html')) + [root/'downloads/index.html', root/'playground/index.html']
assert (root/'packages/index.html').exists(), 'the package catalogue page must be built'
assert (root/'playground/index.html').exists(), 'the WebGL + Web Audio playground page must be built'
for wasm_name in ('harmonic-scope.wasm', 'acoustic-field.wasm', 'orbital-clock.wasm', 'resonant-swarm.wasm', 'subtractive-synth.wasm'):
    assert (root/'playground'/wasm_name).exists(), f'missing compiled playground wasm: {wasm_name}'
links = 0
for file in pages:
    parsed = page(file)
    assert not parsed.duplicates, (file, parsed.duplicates)
    for href in parsed.links:
        url = urlsplit(href)
        if url.scheme or url.netloc: continue
        if not url.path: target = file
        elif url.path.startswith('/'): target = resolve(url.path)
        else: target = resolve('/' + str(file.parent.relative_to(root) / url.path))
        assert target.exists(), (file.relative_to(root), href, 'missing destination')
        if url.fragment and target.suffix == '.html':
            assert unquote(url.fragment) in page(target).ids, (file.relative_to(root), href, 'missing anchor')
        links += 1

catalogue = json.loads((root/'packages/index.json').read_text())
assert catalogue['sample'] is False, 'the catalogue must not advertise sample data'
assert isinstance(catalogue.get('builtAt'), str) and catalogue['builtAt'], 'build time is required'
assert isinstance(catalogue.get('offline'), bool)

stdlib_packages = [p for p in catalogue['packages'] if p.get('sourceKind') == 'stdlib']
registry_packages = [p for p in catalogue['packages'] if p.get('sourceKind') != 'stdlib']
assert len(stdlib_packages) == 1 and stdlib_packages[0]['name'] == 'stdlib', 'catalogue must include bundled stdlib package'
assert (root/'packages/stdlib/index.html').exists(), 'stdlib package overview page missing'
assert (root/'packages/search/index.html').exists(), 'API search page missing'
for mod in stdlib_packages[0]['modules']:
    assert (root/'packages/stdlib'/mod['name']/'index.html').exists(), ('stdlib', mod['name'], 'module page missing')
    assert (root/'packages/stdlib'/mod['name']/'source'/'index.html').exists(), ('stdlib', mod['name'], 'source page missing')

if catalogue['offline']:
    assert registry_packages == [], 'offline builds must not carry external registry package data'
    assert catalogue.get('registry') is None, 'offline builds have no registry source'
    index_html = (root/'packages/index.html').read_text().lower()
    assert 'offline catalogue' in index_html, 'the offline page must say the catalogue is offline'
    assert 'sample data' not in index_html
    print(f'Checked {len(pages)} package/download pages and {links} local links for an offline catalogue (stdlib only).')
elif catalogue.get('fallback'):
    assert isinstance(catalogue.get('warning'), str) and catalogue['warning'], 'a fallback must explain the missing registry'
    index_html = (root/'packages/index.html').read_text().lower()
    assert 'cached catalogue' in index_html, 'the fallback page must say it used a cached catalogue'
    assert 'sample data' not in index_html, 'the fallback page must not advertise sample data'
    for package in registry_packages:
        for release in package['releases']:
            base = root/'packages'/package['name']/release['version']
            assert (base/'index.html').exists(), (package['name'], release['version'], 'fallback package page missing')
    print(f'Checked {len(pages)} package/download pages and {links} local links for stdlib + cached catalogue.')
else:
    registry = catalogue.get('registry')
    assert isinstance(registry, str) and registry, 'a live catalogue must name its registry'
    assert registry_packages, 'a live catalogue must contain at least one public release'
    index_html = (root/'packages/index.html').read_text()
    assert registry in index_html, 'the catalogue index does not name its registry'
    assert 'sample data' not in index_html.lower(), 'the live catalogue index still says sample data'
    assert 'name="robots"' not in index_html, 'the live catalogue index must be indexable'
    expected_pages = 1 + len(stdlib_packages[0]['modules']) * 2
    for package in registry_packages:
        assert package['registry'] == registry, (package['name'], 'registry mismatch')
        assert package['releases'], (package['name'], 'no releases')
        for release in package['releases']:
            base = root/'packages'/package['name']/release['version']
            package_page = base/'index.html'
            assert package_page.exists(), (package['name'], release['version'], 'package page missing')
            expected_pages += 1
            package_html = package_page.read_text()
            assert registry in package_html, (package['name'], 'package page does not name its registry')
            assert f'--registry {registry}' in package_html, (package['name'], 'install command must name the registry')
            assert 'sample data' not in package_html.lower()
            assert 'name="robots"' not in package_html, (package['name'], 'live package page must be indexable')
            for module in release['modules']:
                module_page = base/module['name']/'index.html'
                source_page = base/module['name']/'source'/'index.html'
                assert module_page.exists(), (package['name'], release['version'], module['name'], 'module page missing')
                assert source_page.exists(), (package['name'], release['version'], module['name'], 'source page missing')
                expected_pages += 2
                module_html = module_page.read_text()
                assert 'sample api' not in module_html.lower()
                assert 'sample data' not in module_html.lower()
                if not module['declarations']:
                    assert '.cinchdoc' in module_html, (module['name'], 'page must explain generated declaration data')
                assert 'sample listing' not in source_page.read_text().lower()
    built_pages = len(list((root/'packages').rglob('*.html')))
    assert built_pages >= expected_pages + 3, (built_pages, expected_pages, 'missing catalogue routes')

downloads = (root/'downloads/index.html').read_text()
assert 'sample bundle' not in downloads.lower(), 'downloads must not advertise sample bundles'
assert 'nightly-snapshot' in downloads and 'data-nightly-downloads' in downloads
assert 'chmod +x' in downloads, 'nightly binaries need executable instructions'
assert 'https://github.com/iand675/cinch/releases' in page(root/'downloads/index.html').links
assert not list((root/'downloads/files').glob('*.zip')), 'sample archives must not be published'

repository = 'https://github.com/iand675/cinch'
for file in [root/'index.html',root/'downloads/index.html',root/'packages/index.html']:
    assert repository in page(file).links
    assert '/downloads/' in page(file).links and '/packages/' in page(file).links
for file in (root/'learn').rglob('*.html'):
    assert repository in page(file).links and '/downloads/' in page(file).links and '/packages/' in page(file).links
print(f'Checked {len(pages)} package/download pages, {links} local links, catalogue routes, nightly download wiring, and shared navigation.')
