import test from 'node:test';
import assert from 'node:assert/strict';
import { mkdtemp, mkdir, writeFile, readFile, readdir, rm, realpath } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join, dirname, basename } from 'node:path';
import { fileURLToPath } from 'node:url';
import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';

// Only synthetic files are read; the stub PE is inspected, never executed.
const script = fileURLToPath(new URL('./package-exe.mjs', import.meta.url));
async function fixture(t) {
  const tempRoot = await realpath(tmpdir());
  const root = await realpath(await mkdtemp(join(tempRoot, 'studyapp-package-')));
  t.after(async () => {
    assert.equal(dirname(root), tempRoot);
    assert.ok(basename(root).startsWith('studyapp-package-'));
    assert.equal(await realpath(root), root);
    await rm(root, { recursive: true, force: true });
  });
  const source = join(root, 'data');
  const output = join(root, 'artifacts');
  await mkdir(join(source, 'synthetic'), { recursive: true });
  await writeFile(join(source, 'synthetic', 'learning.json'), JSON.stringify({ schema_version: '2.0', dataset_id: 'synthetic', title: 'Synthetic', items: [{ id: 'a', type: 'short_answer', question: 'Synthetic question', answer: 'synthetic' }] }));
  const exe = join(root, 'stub.exe');
  const bytes = Buffer.alloc(128);
  bytes.writeUInt16LE(0x5a4d); bytes.writeUInt32LE(64, 0x3c); bytes.writeUInt32LE(0x4550, 64); bytes.writeUInt16LE(0x8664, 68);
  await writeFile(exe, bytes);
  const run = (...args) => spawnSync(process.execPath, [script, '--data', source, '--output-root', output, '--executable', exe, ...args], { encoding: 'utf8' });
  return { root, source, output, exe, run };
}

test('packaging includes managed JSON only and verifies copied hashes without DB or backups', async (t) => {
  const f = await fixture(t);
  await writeFile(join(f.source, 'study.db'), 'synthetic database placeholder');
  await mkdir(join(f.root, 'records'));
  await writeFile(join(f.root, 'records', 'learning-records.db'), 'synthetic records placeholder');
  await mkdir(join(f.source, 'version')); await writeFile(join(f.source, 'version', 'old.json'), '{}');
  const result = join(f.root, 'result.json');
  assert.equal(f.run('--result', result).status, 0);
  const summary = JSON.parse(await readFile(result, 'utf8'));
  const manifest = JSON.parse(await readFile(summary.manifest, 'utf8'));
  assert.equal(manifest.files.length, 2);
  assert.deepEqual(await readdir(join(summary.directory, 'data')), ['synthetic']);
  assert.deepEqual(await readdir(join(summary.directory, 'data', 'synthetic')), ['learning.json']);
  assert.deepEqual(await readdir(join(summary.directory, 'records')), []);
  for (const file of manifest.files) assert.equal(createHash('sha256').update(await readFile(join(summary.directory, file.path))).digest('hex'), file.sha256);
  assert.equal(f.run().status, 0);
  assert.equal((await readdir(f.output)).length, 2);
});
test('missing managed learning file is refused without fallback', async (t) => {
  const f=await fixture(t);
  await rm(join(f.source,'synthetic','learning.json'));
  assert.notEqual(f.run('--check').status,0);
  await assert.rejects(readdir(f.output), {code:'ENOENT'});
});
test('wrong dataset identity and old versions are refused', async(t)=>{
  const f=await fixture(t);
  for (const value of [{schema_version:'1.0',dataset_id:'synthetic',items:[{}]},{schema_version:'2.0',dataset_id:'other',items:[{}]}]) {
    await writeFile(join(f.source,'synthetic','learning.json'),JSON.stringify(value));
    assert.notEqual(f.run('--check').status,0);
  }
});
test('explicit empty packaging does not read project materials',async(t)=>{
  const f=await fixture(t);const result=join(f.root,'empty-result.json');
  const run=spawnSync(process.execPath,[script,'--empty-data','--output-root',f.output,'--executable',f.exe,'--result',result],{encoding:'utf8'});
  assert.equal(run.status,0);
  const summary=JSON.parse(await readFile(result,'utf8'));
  assert.deepEqual(await readdir(join(summary.directory,'data')),[]);
  assert.deepEqual(await readdir(join(summary.directory,'records')),[]);
});
test('default packaging includes no materials without an explicit data option',async(t)=>{
  const f=await fixture(t);const result=join(f.root,'default-result.json');
  const run=spawnSync(process.execPath,[script,'--output-root',f.output,'--executable',f.exe,'--result',result],{encoding:'utf8'});
  assert.equal(run.status,0);
  const summary=JSON.parse(await readFile(result,'utf8'));
  const manifest=JSON.parse(await readFile(summary.manifest,'utf8'));
  assert.deepEqual(await readdir(join(summary.directory,'data')),[]);
  assert.deepEqual(manifest.files.map(f=>f.path),['StudyApp.exe']);
  // The explicitly supplied fixture remains untouched and is never silently packaged.
  assert.equal(JSON.parse(await readFile(join(f.source,'synthetic','learning.json'),'utf8')).items.length,1);
});
test('conflicting data options fail without creating an output',async(t)=>{
  const f=await fixture(t);
  assert.notEqual(f.run('--empty-data').status,0);
  await assert.rejects(readdir(f.output),{code:'ENOENT'});
});
test('invalid executable produces no package or success result', async (t) => {
  const f = await fixture(t);
  await writeFile(f.exe, Buffer.from([0]));
  const result = join(f.root, 'result.json');
  assert.notEqual(f.run('--result', result).status, 0);
  await assert.rejects(readFile(result), { code: 'ENOENT' });
  await assert.rejects(readdir(f.output), { code: 'ENOENT' });
});
