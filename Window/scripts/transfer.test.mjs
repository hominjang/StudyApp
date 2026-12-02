import test from 'node:test';
import assert from 'node:assert/strict';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';
import { runInNewContext } from 'node:vm';
import { build } from 'vite';

const output = await build({ configFile: false, logLevel: 'silent', build: { write: false, minify: false,
  lib: { entry: fileURLToPath(new URL('../src/bridge/transfer.ts', import.meta.url)), formats: ['cjs'] } } });
const compiled = (Array.isArray(output) ? output : [output]).flatMap((bundle) => bundle.output).find((item) => item.type === 'chunk').code;
const module = { exports: {} };
runInNewContext(compiled, { module, exports: module.exports, require: createRequire(import.meta.url), TextDecoder });
const { learningTemplate } = module.exports;
test('앱에서 받는 양식은 2.0 하나에 단답형과 서술형을 함께 담는다', () => {
  const form = JSON.parse(learningTemplate());
  assert.equal(form.schema_version, '2.0');
  assert.deepEqual(form.items.map((item) => item.type), ['short_answer', 'descriptive']);
  assert.ok(form.items[1].reference_answer); assert.equal(form.items[1].key_points.length, 1);
});
