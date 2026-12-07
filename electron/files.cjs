const fs = require('node:fs/promises');
const { createHash, randomUUID } = require('node:crypto');
const digest = content => createHash('sha256').update(content).digest('hex');
async function saveWithConflictCheck(target, content, expectedDigest) {
  const current = await fs.readFile(target, 'utf8').then(digest).catch(e => e.code === 'ENOENT' ? null : Promise.reject(e));
  if (current !== expectedDigest) return { conflict: true, actualDigest: current };
  const temporary = `${target}.${randomUUID()}.inkstone-tmp`;
  try {
    await fs.writeFile(temporary, content, { encoding: 'utf8', flag: 'wx' });
    await fs.rename(temporary, target);
  } finally { await fs.unlink(temporary).catch(() => {}); }
  return { conflict: false, digest: digest(content) };
}
module.exports = { saveWithConflictCheck, digest };
