const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs/promises');
const path = require('node:path');
const os = require('node:os');
const { saveWithConflictCheck, digest } = require('../electron/files.cjs');
test('saves UTF-8 Markdown and refuses to replace an externally changed file', async () => {
  const dir = await fs.mkdtemp(path.join(os.tmpdir(), 'inkstone-files-'));
  const file = path.join(dir, '中文文档.md');
  try {
    const first = '# 标题\r\n\r\n- [x] 已完成\r\n';
    const saved = await saveWithConflictCheck(file, first, null);
    assert.equal(saved.conflict, false);
    assert.equal(await fs.readFile(file, 'utf8'), first);
    await fs.writeFile(file, '其他编辑器的新内容');
    const blocked = await saveWithConflictCheck(file, '不应覆盖', saved.digest);
    assert.equal(blocked.conflict, true);
    assert.equal(await fs.readFile(file, 'utf8'), '其他编辑器的新内容');
    const overwrite = await saveWithConflictCheck(file, '# 明确覆盖\n', blocked.actualDigest);
    assert.equal(overwrite.digest, digest('# 明确覆盖\n'));
    assert.equal(await fs.readFile(file, 'utf8'), '# 明确覆盖\n');
    assert.deepEqual(await fs.readdir(dir), ['中文文档.md']);
  } finally { await fs.rm(dir, { recursive: true, force: true }); }
});
