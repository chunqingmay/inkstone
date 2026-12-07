const fs = require('node:fs/promises');
const path = require('node:path');
async function main() {
  const root = path.resolve(__dirname, '..');
  const out = path.join(root, 'release/Inkstone-win32-x64');
  await fs.mkdir(out, { recursive: true });
  const electron = path.join(root, 'node_modules/electron/dist');
  await fs.cp(electron, out, { recursive: true });
  await fs.rename(path.join(out, 'electron.exe'), path.join(out, 'Inkstone.exe'));
  const app = path.join(out, 'resources/app');
  await fs.mkdir(app, { recursive: true });
  for (const dir of ['dist', 'electron']) await fs.cp(path.join(root, dir), path.join(app, dir), { recursive: true });
  await fs.writeFile(path.join(app, 'package.json'), JSON.stringify({ name: 'inkstone-editor', productName: '墨页', version: '0.1.0', main: 'electron/main.cjs' }, null, 2));
  await fs.writeFile(path.join(out, '开始使用.txt'), '墨页 0.1.0\n双击 Inkstone.exe 启动，无需安装。请保留整个文件夹。\nCtrl+O 打开，Ctrl+S 保存，Ctrl+/ 切换源码，F8 专注。\n草稿保存在本机应用数据中。自动恢复不等于已保存到原文件，请用 Ctrl+S 保存重要文档。\n', 'utf8');
  console.log(`Desktop application: ${path.join(out, 'Inkstone.exe')}`);
}
main().catch(e => { console.error(e); process.exitCode = 1; });
