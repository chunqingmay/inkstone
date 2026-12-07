const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { createHash } = require('node:crypto');
const vm = require('node:vm');
test('offline artifact has a valid script hash and no external script or stylesheet requests', () => {
  const html = fs.readFileSync(path.join(__dirname, '../墨页.html'), 'utf8');
  const scripts = [...html.matchAll(/<script>([\s\S]*?)<\/script>/g)];
  assert.equal(scripts.length, 1);
  const script = scripts[0][1];
  const hash = createHash('sha256').update(script.replace(/\r\n?/g, '\n')).digest('base64');
  assert.ok(html.includes(`script-src 'sha256-${hash}'`));
  assert.doesNotMatch(html, /<script[^>]+src=/i);
  assert.doesNotMatch(html, /<link[^>]+rel="stylesheet"/i);
  assert.match(script, /^\n\(\(\) => \{/);
  assert.doesNotThrow(() => new vm.Script(script));
});
