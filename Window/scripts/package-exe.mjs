import { constants } from 'node:fs';
import { readFile, copyFile, mkdir, realpath, stat, writeFile, readdir, lstat } from 'node:fs/promises';
import { createHash } from 'node:crypto';
import { dirname, isAbsolute, relative, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const windowRoot = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const options = {};
let checkOnly = false;
let emptyData = false;
for (let i = 2; i < process.argv.length; i++) {
  const key = process.argv[i];
  if (key === '--check') { checkOnly = true; continue; }
  if (key === '--empty-data') { emptyData = true; continue; }
  if (!['--data', '--output-root', '--result', '--executable'].includes(key) || !process.argv[i + 1]) throw new Error('지원하지 않는 실행 옵션입니다.');
  options[key] = resolve(process.argv[++i]);
}
if (emptyData && options['--data']) throw new Error('Choose --data or --empty-data, not both.');
const source = options['--data'] ?? null;
if (process.platform !== 'win32' || process.arch !== 'x64') {
  throw new Error('현재 실행 파일 패키징은 Windows x64 환경을 대상으로 합니다.');
}

async function readJson(path, message) {
  try { return JSON.parse(await readFile(path, 'utf8')); }
  catch { throw new Error(message); }
}

// A normal release starts empty; material is included only with an explicit --data.
const files = [];
if (source) {
  const sourceRoot = await realpath(source);
  for (const entry of await readdir(sourceRoot, { withFileTypes: true })) {
    if (!entry.isDirectory() || !/^[a-z0-9]+(-[a-z0-9]+)*$/.test(entry.name) || entry.name.length > 64) continue;
    const folder = resolve(sourceRoot, entry.name);
    if ((await lstat(folder)).isSymbolicLink()) throw new Error('Managed material links are not allowed.');
    if (entry.name === 'version') { try { await stat(resolve(folder, 'learning.json')); } catch (e) { if(e.code==='ENOENT') continue; throw e; } }
    const learning = await readJson(resolve(folder, 'learning.json'), 'Managed learning JSON is missing or invalid.');
    if (learning.schema_version !== '2.0' || learning.dataset_id !== entry.name || !Array.isArray(learning.items) || !learning.items.length) throw new Error('Managed dataset format is invalid.');
    for (const name of ['learning.json', 'supplement.json']) {
      const path = resolve(folder, name);
      if (name === 'supplement.json') {
        try { await stat(path); } catch (e) { if(e.code==='ENOENT') continue; throw e; }
        const extra = await readJson(path, 'Managed supplement JSON is invalid.');
        if (extra.schema_version !== '2.0' || extra.dataset_id !== entry.name) throw new Error('Managed supplement identity is invalid.');
      }
      const within = relative(sourceRoot, await realpath(path));
      if ((await lstat(path)).isSymbolicLink() || within.startsWith('..') || isAbsolute(within) || !(await stat(path)).isFile() || (await stat(path)).size > 16*1024*1024) throw new Error('Managed file path or size is invalid.');
      files.push({from:path,name:`data/${entry.name}/${name}`});
    }
  }
}
if (checkOnly) {
  console.log(`실행 파일 준비 검사 통과: Windows x64, 관리 자료 파일 ${files.length}개.`);
} else {
  const executable = options['--executable'] ?? resolve(windowRoot, 'src-tauri/target/release/studyapp-window.exe');
  const bytes = await readFile(executable);
  // 다른 타깃 또는 디버그 실행 파일을 잘못 전달하지 않도록 PE 아키텍처를 확인한다.
  const pe = bytes.length >= 64 ? bytes.readUInt32LE(0x3c) : -1;
  if (bytes.length < 64 || bytes.readUInt16LE(0) !== 0x5a4d || pe < 0 || pe + 6 > bytes.length || bytes.readUInt32LE(pe) !== 0x4550 || bytes.readUInt16LE(pe + 4) !== 0x8664) {
    throw new Error('Windows x64 PE 실행 파일을 확인하지 못했습니다.');
  }
  const { version } = await readJson(resolve(windowRoot, 'package.json'), '앱 버전을 읽지 못했습니다.');
  if (typeof version !== 'string' || !/^\d+\.\d+\.\d+$/.test(version)) throw new Error('앱 버전을 확인해주세요.');
  const stamp = new Date().toISOString().replaceAll(/[-:.]/g, '');
  const artifacts = options['--output-root'] ?? resolve(windowRoot, 'artifacts');
  await mkdir(artifacts, { recursive: true });
  // 매번 새 폴더를 만들어 이전 실행 파일과 사용자 파일을 덮어쓰지 않는다.
  const output = resolve(artifacts, `StudyApp-${version}-windows-x64-${stamp}`);
  await mkdir(output);
  await mkdir(resolve(output, 'data'));
  await mkdir(resolve(output, 'records'));
  const manifest = { version, target: 'windows-x64', created_at: new Date().toISOString(), files: [] };
  for (const file of [{ from: executable, name: 'StudyApp.exe' }, ...files]) {
    const to = resolve(output, file.name);
    await mkdir(dirname(to), { recursive: true });
    await copyFile(file.from, to, constants.COPYFILE_EXCL);
    const copiedHash = createHash('sha256').update(await readFile(to)).digest('hex');
    if (copiedHash !== createHash('sha256').update(await readFile(file.from)).digest('hex')) throw new Error('복사 후 무결성 검사가 실패했습니다.');
    manifest.files.push({ path: file.name, sha256: copiedHash });
  }
  await writeFile(resolve(output, 'manifest.json'), JSON.stringify(manifest, null, 2) + '\n', { flag: 'wx' });
  await writeFile(resolve(output, '실행안내.txt'), [
    'StudyApp.exe를 더블클릭하면 실행합니다. 개발 서버나 Node/Rust 설치는 필요하지 않습니다.',
    '실행 파일과 data, records 폴더를 함께 보관하고 이동해주세요. 쓰기 가능한 폴더에 압축을 풀어 사용합니다.',
    '기본 배포에는 자료가 없습니다. 첫 화면에서 새로 만들기 또는 JSON 불러오기를 선택해 시작하세요.',
    '학습 자료 원본: data/<자료 ID>/learning.json + supplement.json. 시험 기록: records/learning-records.db.',
    'records에 기록이 없으면 %LOCALAPPDATA%\\StudyApp\\learning-records.db를 처음 한 번 복사합니다. 원본과 이미 있는 휴대용 기록은 각각 보존합니다.',
    '기존 study.db와 initial-data는 읽거나 자동으로 이전하지 않습니다.',
    '자료 작성·편집에서 새 문항 작성·수정·JSON 불러오기를 모두 처리하며 관리 data 폴더에 저장합니다.',
    '자료 삭제는 확인한 자료 파일과 백업을 지우며 기존 시험·학습 기록은 보존합니다.',
    '자료 학습의 학습 옵션에서 답 블러를 켜고, 가려진 답을 클릭해 확인할 수 있습니다.',
    '자료 학습의 수정은 관리 JSON을 바로 고칩니다. 이전 파일은 해당 자료의 version 폴더에 백업합니다.',
    '업데이트할 때 앱을 종료하고 새 실행 파일로 교체하세요. 새 폴더를 사용한다면 실행 전에 기존 data와 records 폴더를 함께 복사하세요.',
    '같은 자료 ID의 갱신은 전체 목록 교체입니다. 기존 시험 스냅샷과 사용자 기록은 유지됩니다.',
    '기존 앱을 종료한 뒤 새 앱을 실행해주세요. 화면 조작과 실제 전원 차단 복구는 별도 확인 대상입니다.',
    'Microsoft Edge WebView2 Runtime이 설치된 Windows x64 환경이 필요합니다.',
    '초기 자료와 실행 파일은 개인 자료를 포함하므로 Git에 추가하지 않습니다.',
    '',
  ].join('\r\n'), { flag: 'wx' });
  if (options['--result']) await writeFile(options['--result'], JSON.stringify({ directory: output, executable: resolve(output, 'StudyApp.exe'), manifest: resolve(output, 'manifest.json'), file_count: manifest.files.length }, null, 2) + '\n', { flag: 'wx' });
  console.log(`Windows 실행 폴더 생성 완료: ${output}`);
  console.log(`실행: ${resolve(output, 'StudyApp.exe')}`);
  console.log(`실행 파일과 관리 자료 ${files.length}개를 포함했습니다. 기존 학습 기록은 복사하지 않았습니다.`);
}
