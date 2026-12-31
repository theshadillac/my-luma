import assert from 'node:assert/strict';
import test from 'node:test';
import { readFile } from 'node:fs/promises';
import {
  checkListing,
  describeInstall,
  filterApps,
  formatSize,
  loadListing,
  normalizeLink,
  post,
  upload,
} from '../assets/app-manager/apps.js';

const listing = {
  apps: [
    { id: 'netflix', title: 'Netflix', version: '5.1.0', hidden: false, removable: true },
    {
      id: 'com.webos.app.browser',
      title: 'Web Browser',
      version: '',
      hidden: true,
      removable: false,
    },
  ],
  install: { state: 'idle' },
  notice: '',
  noticeId: 0,
  limit: 104857600,
};
const pkg = { id: 'org.example.app', version: '1.2.0', name: 'Example', size: 2048, sha256: 'ab' };

test('the app list is read without caching and rejected when malformed', async () => {
  assert.deepEqual(
    await loadListing(async (url, options) => {
      assert.equal(url, 'apps.json');
      assert.deepEqual(options, { cache: 'no-store' });
      return { ok: true, json: async () => listing };
    }),
    listing,
  );
  await assert.rejects(
    loadListing(async () => ({ ok: false })),
    /unavailable/,
  );
  for (const invalid of [null, {}, { ...listing, install: {} }, { ...listing, limit: '1' }]) {
    assert.throws(() => checkListing(invalid), /Invalid app list/);
  }
});

test('the install line says what Homebrew Channel is doing', () => {
  assert.equal(describeInstall({ state: 'idle' }), '');
  assert.equal(describeInstall({ state: 'ready', package: pkg }), '');
  assert.equal(
    describeInstall({ state: 'installing', step: 'downloading', percent: 40, package: pkg }),
    'Homebrew Channel is copying Example… 40%',
  );
  assert.equal(
    describeInstall({ state: 'installing', step: 'verifying', percent: 100, package: pkg }),
    'Checking Example…',
  );
  assert.equal(
    describeInstall({ state: 'installing', step: 'installing', percent: 100, package: pkg }),
    'Installing Example…',
  );
  assert.equal(
    describeInstall({ state: 'installed', package: pkg }),
    'Example 1.2.0 is installed.',
  );
  assert.equal(
    describeInstall({ state: 'failed', package: pkg, error: 'Invalid file checksum' }),
    'Example wasn’t installed: Invalid file checksum',
  );
});

test('apps are found by name or id, and links and sizes read naturally', () => {
  assert.deepEqual(
    filterApps(listing.apps, ' web ').map((app) => app.id),
    ['com.webos.app.browser'],
  );
  assert.deepEqual(
    filterApps(listing.apps, 'NETF').map((app) => app.id),
    ['netflix'],
  );
  assert.equal(filterApps(listing.apps, '').length, 2);
  assert.equal(normalizeLink(' github.com/a/b.ipk '), 'https://github.com/a/b.ipk');
  assert.equal(normalizeLink('http://nas.local/a.ipk'), 'http://nas.local/a.ipk');
  assert.equal(normalizeLink('  '), '');
  assert.equal(formatSize(2048), '2 KB');
  assert.equal(formatSize(43084792), '41.1 MB');
});

test('requests carry the session token, and uploads send the raw file', async () => {
  const result = await post(
    async (url, options) => {
      assert.equal(url, 'hide');
      assert.equal(options.method, 'POST');
      assert.deepEqual(options.headers, {
        'Content-Type': 'application/json',
        'X-Luma-Token': 'AbCd1234',
      });
      assert.deepEqual(JSON.parse(options.body), { id: 'netflix' });
      return { ok: true, json: async () => listing };
    },
    'AbCd1234',
    'hide',
    { id: 'netflix' },
  );
  assert.equal(result, listing);
  const file = new Blob(['!<arch>\n']);
  await upload(
    async (url, options) => {
      assert.equal(url, 'upload');
      assert.equal(options.headers['Content-Type'], 'application/octet-stream');
      assert.equal(options.headers['X-Luma-Token'], 'AbCd1234');
      assert.equal(options.body, file);
      return { ok: true, json: async () => ({ ...listing, package: pkg }) };
    },
    'AbCd1234',
    file,
  );
  await assert.rejects(
    post(async () => ({ ok: false, json: async () => ({ error: 'Not here' }) }), 't', 'open', {}),
    /Not here/,
  );
  await assert.rejects(
    upload(
      async () => ({ ok: false, json: async () => Promise.reject(new Error('html')) }),
      't',
      file,
    ),
    /could not do that/,
  );
});

test('the page loads only its own scripts and uses no inline styles or handlers', async () => {
  const html = await readFile(new URL('../assets/app-manager/index.html', import.meta.url), 'utf8');
  const script = await readFile(new URL('../assets/app-manager/app.js', import.meta.url), 'utf8');
  const css = await readFile(new URL('../assets/app-manager/app.css', import.meta.url), 'utf8');
  assert.match(html, /<script type="module" src="app.js"><\/script>/);
  assert.doesNotMatch(html, /\sstyle=|\son[a-z]+=|https?:\/\/(?!…)/);
  assert.doesNotMatch(script, /innerHTML|eval\(|new Function/);
  assert.match(script, /post\(fetch, token, route/);
  assert.doesNotMatch(css, /(?:radial|linear)-gradient\(/);
  assert.match(css, /background:\s*#101213/);
});
