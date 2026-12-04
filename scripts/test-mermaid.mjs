import assert from 'node:assert/strict';
import { build } from 'esbuild';
import { parse, compileScript } from '@vue/compiler-sfc';
import { access, readFile, mkdtemp, realpath, rm } from 'node:fs/promises';
import { createServer } from 'node:http';
import { spawn } from 'node:child_process';
import { tmpdir } from 'node:os';
import path from 'node:path';

const root = new URL('../', import.meta.url).pathname;
const browser = process.env.SHARE_TEST_BROWSER || '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';
try { await access(browser); } catch {
  console.log('Mermaid browser checks skipped (set SHARE_TEST_BROWSER to Chrome/Chromium)');
  process.exit(0);
}
const sources = [
  'flowchart TD\nsubgraph 分组\nA[开始] -->|下一步| B[完成]\nend',
  'sequenceDiagram\nparticipant A as 用户\nparticipant B as 服务\nA->>B: 读取笔记\nNote over A,B: 处理完成',
  'classDiagram\nclass Note {\n+String title\n+save()\n}\nNote --> Resource: 包含',
  'stateDiagram-v2\n[*] --> 草稿\n草稿 --> 完成: 保存\n完成 --> [*]',
  'erDiagram\nNOTE ||--o{ RESOURCE : contains\nNOTE {\nstring title\n}\nRESOURCE {\nstring path\n}',
  'pie title 文件类型\n"笔记" : 80\n"资源" : 20',
  'flowchart TD\nC[自定节点]\nstyle C fill:#fff,color:#000,stroke:#000',
];
const note = sources.map(source => `\`\`\`mermaid\n${source}\n\`\`\``).join('\n\n');
const mocks = `import { reactive } from 'vue';
export const editor=reactive({activePath:'chart.md',content:${JSON.stringify(note)},mode:'preview',pendingJump:null});
export const index=reactive({notes:[],assets:[],assetVersion:0,byPath:{}});
export const settings=reactive({data:{attachments_dir:'assets'}});
export const ui=reactive({view:'editor'});
export const useEditorStore=()=>editor; export const useNotesIndexStore=()=>index;
export const useSettingsStore=()=>settings; export const useUiStore=()=>ui; export const api={};`;
const previewSource = await readFile(path.join(root, 'src/components/editor/PreviewView.vue'), 'utf8');
const { descriptor } = parse(previewSource);
const editorBundle = await build({
  stdin: { contents: `import {createApp} from 'vue'; import Preview from './src/components/editor/PreviewView.vue'; import {editor} from './src/stores/editor'; window.editor=editor; window.app=createApp(Preview); window.app.mount('#app');`, resolveDir: root, loader: 'ts' },
  bundle: true, write: false, format: 'iife', plugins: [{ name: 'preview-fixture', setup(builder) {
    builder.onResolve({ filter: /(\/ipc\/tauri|\/stores\/(editor|notesIndex|settings|ui))$/ }, () => ({ path: 'shared', namespace: 'mocks' }));
    builder.onLoad({ filter: /.*/, namespace: 'mocks' }, () => ({ contents: mocks, loader: 'ts', resolveDir: root }));
    builder.onLoad({ filter: /\.vue$/ }, async args => ({ contents: compileScript(parse(await readFile(args.path, 'utf8')).descriptor, { id: 'mermaid-preview-test', inlineTemplate: true }).content, loader: 'ts', resolveDir: path.dirname(args.path) }));
  } }],
});
const siteBundle = await build({ entryPoints: [path.join(root, 'src/share/main.ts')], bundle: true, write: false, format: 'iife', loader: { '.css': 'empty' } });
const themeCss = await readFile(path.join(root, 'src/assets/theme.css'), 'utf8');
const editorCss = themeCss + '\n' + descriptor.styles.map(style => style.content).join('\n');
const siteCss = themeCss + '\n' + await readFile(path.join(root, 'src/share/site.css'), 'utf8');
const site = await readFile(path.join(root, 'src/share/index.html'), 'utf8');
const rust = await readFile(path.join(root, 'src-tauri/src/share.rs'), 'utf8');
const csp = rust.match(/"(default-src 'self'; script-src 'self';[^"\n]+)"/)[1].replace("frame-ancestors 'none'", "frame-ancestors 'self'");

// Run both real hosts. Only desktop stores/IPC are mocked; Markdown and Mermaid are real.
async function runChecks() {
  const assert = (value, message) => { if (!value) throw new Error(message); };
  const wait = async (predicate, message) => {
    for (let attempt = 0; attempt < 1000; attempt++) {
      if (predicate()) return;
      await new Promise(resolve => setTimeout(resolve, 20));
    }
    throw new Error(message);
  };
  const load = (frame, url) => new Promise(resolve => { frame.onload = resolve; frame.src = url; });
  const luminance = color => color.match(/[\d.]+/g).slice(0, 3).map(Number).map(n => n / 255).map(n => n <= 0.04045 ? n / 12.92 : ((n + 0.055) / 1.055) ** 2.4).reduce((sum, n, i) => sum + n * [0.2126, 0.7152, 0.0722][i], 0);
  const ratio = (foreground, background) => {
    const a = luminance(foreground), b = luminance(background);
    return (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);
  };
  const result = document.getElementById('result');
  try {
    localStorage.setItem('share-theme', 'dark');
    const frames = [document.getElementById('editor'), document.getElementById('site')];
    await Promise.all([load(frames[0], '/editor'), load(frames[1], '/share/?static#chart.md')]);
    const summaries = [];
    for (const [index, frame] of frames.entries()) {
      const win = frame.contentWindow, doc = frame.contentDocument;
      const host = index === 0 ? 'editor' : 'share';
      const selector = index === 0 ? '.md-preview' : '.file-body';
      await wait(() => doc.querySelector(selector), `${host}: preview container missing`);
      const container = doc.querySelector(selector);
      await wait(() => container.querySelectorAll('.mermaid-diagram svg').length === 7, `${host}: expected seven rendered diagrams`);
      const message = () => container.querySelector('.messageText');
      const check = theme => {
        const background = win.getComputedStyle(container).backgroundColor;
        const pageBackground = background === 'rgba(0, 0, 0, 0)' ? win.getComputedStyle(doc.body).backgroundColor : background;
        const messageFill = win.getComputedStyle(message()).fill;
        const contrast = ratio(messageFill, pageBackground);
        assert(contrast >= 4.5, `${host} ${theme}: message contrast ${contrast.toFixed(2)} (${messageFill} / ${pageBackground})`);
        let labels = 0;
        // Find the actual painted surface underneath each label, including SVG node shapes.
        for (const label of container.querySelectorAll('svg text, svg tspan, svg foreignObject .nodeLabel, svg foreignObject .edgeLabel')) {
          if (label.querySelector('tspan')) continue; // Measure the glyph-bearing span, not its actor-shaped parent.
          const box = label.getBoundingClientRect();
          if (!label.textContent.trim() || box.width < 1 || box.height < 1) continue;
          const style = win.getComputedStyle(label);
          let surface = pageBackground;
          const x = box.x + box.width / 2, y = box.y + box.height / 2;
          for (const shape of label.closest('svg').querySelectorAll('rect, polygon, path')) {
            if (shape.closest('defs') || !(shape.compareDocumentPosition(label) & win.Node.DOCUMENT_POSITION_FOLLOWING)) continue;
            const shapeBox = shape.getBoundingClientRect(), paint = win.getComputedStyle(shape);
            if (paint.fill === 'none' || paint.fill === 'rgba(0, 0, 0, 0)' || Number(paint.fillOpacity) === 0 || Number(paint.opacity) === 0) continue;
            if (shapeBox.width > 2 && shapeBox.height > 2 && x >= shapeBox.left && x <= shapeBox.right && y >= shapeBox.top && y <= shapeBox.bottom) surface = paint.fill;
          }
          for (let parent = label; parent && parent !== label.closest('svg'); parent = parent.parentElement) {
            const painted = win.getComputedStyle(parent).backgroundColor;
            if (painted !== 'rgba(0, 0, 0, 0)' && painted !== 'transparent') { surface = painted; break; }
          }
          const foreground = label.namespaceURI === 'http://www.w3.org/2000/svg' ? style.fill : style.color;
          const value = ratio(foreground, surface);
          assert(value >= 4.5, `${host} ${theme}: ${label.textContent.trim()} contrast ${value.toFixed(2)} (${foreground} / ${surface})`);
          labels++;
        }
        assert(labels >= 20, `${host}: common diagram labels were not measured`);
        const custom = [...container.querySelectorAll('.nodeLabel')].find(label => label.textContent === '自定节点');
        assert(custom && win.getComputedStyle(custom).color === 'rgb(0, 0, 0)', `${host}: explicit node text color preserved`);
        assert(container.querySelectorAll('.mermaid-diagram svg').length === 7, `${host}: no duplicate SVGs`);
        summaries.push({ host, theme, labels, contrast: Number(contrast.toFixed(2)) });
        return messageFill;
      };
      let previous = check('dark');
      for (const theme of ['light', 'dark']) {
        if (index === 0) doc.documentElement.dataset.theme = theme;
        else doc.querySelector('#theme-toggle').click();
        await wait(() => win.getComputedStyle(message()).fill !== previous, `${host}: existing SVG did not follow ${theme} theme`);
        // The message is rendered before later diagrams in the same queue.
        await wait(() => [...container.querySelectorAll('.mermaid-diagram svg')].every(svg => svg.querySelector('style')?.textContent.includes(win.getComputedStyle(doc.documentElement).getPropertyValue('--text-normal').trim())), `${host}: all diagrams did not refresh`);
        previous = check(theme);
      }
      assert((win.__errors || []).length === 0, `${host}: ${(win.__errors || []).join('; ')}`);
    }
    const editor = frames[0].contentWindow, editorDoc = frames[0].contentDocument;
    editorDoc.documentElement.dataset.theme = 'light';
    editor.editor.content = '```mermaid\nsequenceDiagram\nA->>B: 新笔记\n```';
    editorDoc.documentElement.dataset.theme = 'dark';
    await wait(() => editorDoc.querySelectorAll('.mermaid-diagram svg').length === 1 && editorDoc.querySelector('.messageText')?.textContent === '新笔记', 'Rapid theme/note changes kept stale diagrams');
    assert(ratio(editor.getComputedStyle(editorDoc.querySelector('.messageText')).fill, editor.getComputedStyle(editorDoc.querySelector('.md-preview')).backgroundColor) >= 4.5, 'Rapid changes keep current theme');
    editor.editor.content = '```mermaid\nthis is not a valid diagram\n```';
    await wait(() => editorDoc.querySelector('pre[data-mermaid-rendered="error"]'), 'Invalid diagram source fallback missing');
    assert(editorDoc.querySelector('pre code').textContent.includes('not a valid diagram'), 'Invalid source remains visible');
    assert(editorDoc.querySelectorAll('[id^="demd-mermaid-"]').length === 0, 'Mermaid error containers removed');
    editor.app.unmount();
    editorDoc.documentElement.dataset.theme = 'light';
    await new Promise(resolve => setTimeout(resolve, 50));
    assert(editor.__errors.length === 0, 'No asynchronous errors after preview disposal');
    result.textContent = 'PASS ' + JSON.stringify(summaries);
  } catch (error) { result.textContent = 'FAIL: ' + error.message; }
}
const errorCapture = `<script>window.__errors=[];addEventListener('error',e=>__errors.push(e.message));addEventListener('unhandledrejection',e=>__errors.push(String(e.reason)));</script>`;
const harness = `<!doctype html><html><body><pre id="result">RUNNING</pre><iframe id="editor" style="width:1000px;height:700px"></iframe><iframe id="site" style="width:1000px;height:700px"></iframe><script>(${runChecks.toString()})();</script></body></html>`;
const server = createServer((request, response) => {
  const pathname = new URL(request.url, 'http://localhost').pathname;
  let body, type = 'text/html; charset=utf-8';
  if (pathname === '/test') body = harness;
  else if (pathname === '/editor') body = `<!doctype html><html data-theme="dark"><head><link rel="stylesheet" href="/editor.css"></head><body>${errorCapture}<div id="app" style="height:650px"></div><script src="/editor.js"></script></body></html>`;
  else if (pathname === '/editor.js') { body = editorBundle.outputFiles[0].contents; type = 'text/javascript'; }
  else if (pathname === '/editor.css') { body = editorCss; type = 'text/css'; }
  else if (pathname === '/share/') body = site;
  else if (pathname === '/share/share.js') { body = siteBundle.outputFiles[0].contents; type = 'text/javascript'; }
  else if (pathname === '/share/share.css') { body = siteCss; type = 'text/css'; }
  else if (pathname === '/share/catalog.json') { body = JSON.stringify({ name: 'Mermaid', stats: { files: 1, folders: 0, notes: 1, bytes: note.length }, entries: [{ path: 'chart.md', kind: 'markdown', modified: 1700000000 }] }); type = 'application/json'; }
  else if (pathname === '/share/files/chart.md') { body = note; type = 'text/plain'; }
  else { response.writeHead(404); response.end(); return; }
  const headers = { 'Content-Type': type };
  if (pathname.startsWith('/share/')) headers['Content-Security-Policy'] = csp;
  response.writeHead(200, headers); response.end(body);
});
await new Promise(resolve => server.listen(0, '127.0.0.1', resolve));
const profile = await mkdtemp(path.join(tmpdir(), 'easymd-mermaid-'));
try {
  const child = spawn(browser, ['--headless', '--disable-gpu', '--no-first-run', '--no-default-browser-check', `--user-data-dir=${profile}`, '--virtual-time-budget=45000', '--dump-dom', `http://127.0.0.1:${server.address().port}/test`]);
  let output = '', errors = '';
  child.stdout.on('data', chunk => { output += chunk; }); child.stderr.on('data', chunk => { errors += chunk; });
  const timeout = setTimeout(() => child.kill('SIGKILL'), 90000);
  const code = await new Promise((resolve, reject) => { child.on('error', reject); child.on('close', resolve); });
  clearTimeout(timeout);
  assert.equal(code, 0, errors.slice(-2000));
  const result = output.match(/<pre id="result">([^<]*)<\/pre>/)?.[1];
  assert.ok(result?.startsWith('PASS '), result || errors.slice(-2000));
  console.log('Mermaid real editor/share browser checks:', result);
} finally {
  server.close();
  const resolved = await realpath(profile);
  assert.equal(path.dirname(resolved), await realpath(tmpdir()));
  assert.ok(path.basename(resolved).startsWith('easymd-mermaid-'));
  await rm(resolved, { recursive: true, force: true });
}
