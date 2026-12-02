import { mkdir } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';
// Development and packaging share the current project data; no copy or initial seeding.
await mkdir(fileURLToPath(new URL('../../data/', import.meta.url)), { recursive: true });
console.log('관리 data 폴더를 확인했어요. 앱에서 자료를 읽고 수정해요.');
