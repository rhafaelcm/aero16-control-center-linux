// Exercise the actual workflow script without accessing GitHub or uploading files.
const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const crypto = require('node:crypto');

const workflow = fs.readFileSync(path.join(__dirname, '../../.github/workflows/release.yml'), 'utf8');
const script = workflow.split('          script: |\n')[1].split('\n').map(line => line.slice(12)).join('\n');
const execute = new (Object.getPrototypeOf(async function () {}).constructor)('require', 'context', 'github', script);
const version = '1.0.1';
const names = [`aero16-control-center-linux_${version}_amd64.deb`, `aero16-control-center-linux-${version}-1.x86_64.rpm`];

function fixture(t, existing) {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'aero16-release-test-'));
    t.after(() => fs.rmSync(root, { recursive: true, force: true }));
    fs.mkdirSync(path.join(root, 'dist'));
    fs.writeFileSync(path.join(root, 'Cargo.toml'), `[package]\nversion = "${version}"\n`);
    fs.writeFileSync(path.join(root, 'CHANGELOG.md'), `# Changelog\n\n## [${version}]\n\nPatch notes.\n\n## [1.0.0]\n\nPrevious notes.\n`);
    for (const name of names) fs.writeFileSync(path.join(root, 'dist', name), `fixture for ${name}`);
    const events = [];
    const uploaded = new Map();
    const repos = {
        async getReleaseByTag(params) {
            assert.equal(params.tag, `v${version}`, 'getReleaseByTag requires tag, not tag_name');
            if (existing) return { data: existing };
            throw Object.assign(new Error('Release not found'), { status: 404 });
        },
        async createRelease(params) {
            assert.equal(params.tag_name, `v${version}`);
            assert.equal(params.name, version, 'release title must match the package version');
            assert.equal(params.draft, true);
            assert.equal(params.prerelease, false);
            assert.match(params.body, /Patch notes/);
            assert.doesNotMatch(params.body, /Previous notes/);
            events.push('create-draft');
            return { data: { id: 7, draft: true } };
        },
        async listReleaseAssets() {
            return { data: existing ? [{ id: 11, name: names[0] }] : [] };
        },
        async deleteReleaseAsset(params) {
            assert.equal(params.asset_id, 11);
            events.push('delete-old-draft-asset');
        },
        async uploadReleaseAsset(params) {
            assert.equal(params.release_id, 7);
            assert.ok(Buffer.isBuffer(params.data));
            uploaded.set(params.name, params.data);
            events.push(`upload:${params.name}`);
        },
        async updateRelease(params) {
            assert.equal(params.release_id, 7);
            assert.equal(params.draft, false);
            assert.equal(params.name, version, 'resumed drafts must also use the version as title');
            assert.equal(params.make_latest, 'true');
            assert.deepEqual([...uploaded.keys()], [...names, 'SHA256SUMS', 'update.json']);
            events.push('publish');
        },
    };
    const localFs = {
        readFileSync: (name, ...args) => fs.readFileSync(path.join(root, name), ...args),
        writeFileSync: (name, ...args) => fs.writeFileSync(path.join(root, name), ...args),
        existsSync: name => fs.existsSync(path.join(root, name)),
    };
    return {
        root, events, uploaded,
        run: (tag = `v${version}`) => execute(name => {
            if (name === 'fs') return localFs;
            assert.equal(name, 'crypto');
            return crypto;
        }, { repo: { owner: 'rhafaelcm', repo: 'aero16-control-center-linux' }, ref: `refs/tags/${tag}` }, { rest: { repos } }),
    };
}

test('publish only after both packages, SHA256SUMS and the static update manifest are uploaded', async t => {
    const f = fixture(t);
    await f.run();
    assert.equal(f.events[0], 'create-draft');
    assert.equal(f.events.at(-1), 'publish');
    const expected = names.map(name => `${crypto.createHash('sha256').update(f.uploaded.get(name)).digest('hex')}  ${name}`).join('\n') + '\n';
    assert.equal(f.uploaded.get('SHA256SUMS').toString(), expected);
    const update = JSON.parse(f.uploaded.get('update.json'));
    assert.equal(update.schema_version, 1);
    assert.equal(update.version, version);
    assert.match(update.notes, /Patch notes/);
    assert.doesNotMatch(update.notes, /Previous notes/);
    assert.deepEqual(update.assets.map(a => a.name), [...names, 'SHA256SUMS']);
    for (const asset of update.assets) {
        const data = f.uploaded.get(asset.name);
        assert.equal(asset.size, data.length);
        assert.equal(asset.sha256, crypto.createHash('sha256').update(data).digest('hex'));
        assert.equal(asset.url, `https://github.com/rhafaelcm/aero16-control-center-linux/releases/download/v${version}/${asset.name}`);
    }
});

test('resume a draft by replacing its incomplete assets', async t => {
    const f = fixture(t, { id: 7, draft: true });
    await f.run();
    assert.equal(f.events[0], 'delete-old-draft-asset');
    assert.equal(f.events.at(-1), 'publish');
});

test('refuse to modify an already published release', async t => {
    const f = fixture(t, { id: 7, draft: false });
    await assert.rejects(f.run(), /Published releases are immutable/);
    assert.deepEqual(f.events, []);
});

test('refuse a missing package or a tag different from the Cargo version', async t => {
    const f = fixture(t);
    await assert.rejects(f.run('v9.9.9'), /Tag does not match Cargo version/);
    fs.unlinkSync(path.join(f.root, 'dist', names[1]));
    await assert.rejects(f.run(), /Missing/);
    assert.deepEqual(f.events, []);
});
