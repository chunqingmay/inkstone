const fs = require('node:fs/promises');
const path = require('node:path');
const { createHash } = require('node:crypto');
async function main() {
  const root = path.resolve(__dirname, '..');
  const dist = path.join(root, 'dist');
  let html = await fs.readFile(path.join(dist, 'index.html'), 'utf8');
  const jsPath = /<script[^>]+src="\.\/([^"]+)"[^>]*><\/script>/.exec(html)?.[1];
  const cssPath = /<link[^>]+href="\.\/([^"]+)"[^>]*>/.exec(html)?.[1];
  if (!jsPath || !cssPath) throw new Error('Built application assets not found');
  const js = (await fs.readFile(path.join(dist, jsPath), 'utf8')).replace(/\r\n?/g, '\n').replace(/<\/script/gi, '<\\/script');
  const css = await fs.readFile(path.join(dist, cssPath), 'utf8');
  const script = '\n(() => {\n' + js + '\n})();\n';
  const hash = createHash('sha256').update(script).digest('base64');
  html = html.replace(/<script[^>]+src="[^\"]+"[^>]*><\/script>/, '')
    .replace(/<link[^>]+rel="stylesheet"[^>]*>/, () => `<style>${css}</style>`)
    .replace("script-src 'self'", `script-src 'sha256-${hash}'`)
    .replace('</body>', () => `<script>${script}</script></body>`);
  await fs.writeFile(path.join(root, '墨页.html'), html, 'utf8');
  // The static server can preview the exact single-file deliverable too.
  await fs.writeFile(path.join(dist, 'standalone.html'), html, 'utf8');
  console.log('Offline application: ' + path.join(root, '墨页.html'));
}
main().catch(error => { console.error(error); process.exitCode = 1; });
