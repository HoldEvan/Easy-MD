import type MarkdownIt from 'markdown-it';
import katex from 'katex';

// Use native MathML so offline share packages need neither a CDN nor font assets.
export function latexMath(md: MarkdownIt) {
  md.inline.ruler.before('escape', 'latex_inline', (s, silent) => {
    const start = s.pos;
    if (s.src[start] !== '$' || s.src[start + 1] === '$' || s.src[start - 1] === '$' || /\s/.test(s.src[start + 1] || ' ')) return false;
    let end = start + 1;
    for (; end < s.posMax; end++) {
      const c = s.src[end];
      if (c === '\n') return false;
      if (c === '\\' && s.src[end + 1] !== '\n') { end++; continue; }
      if (c === '$') break;
    }
    if (end >= s.posMax || /\s/.test(s.src[end - 1]) || /[\d$]/.test(s.src[end + 1] || '')) return false;
    if (!silent) s.push('latex_inline', 'math', 0).content = s.src.slice(start + 1, end);
    s.pos = end + 1;
    return true;
  });
  md.block.ruler.before('fence', 'latex_block', (s, start, limit, silent) => {
    if (s.sCount[start] - s.blkIndent >= 4) return false;
    const first = s.src.slice(s.bMarks[start] + s.tShift[start], s.eMarks[start]).trimEnd();
    if (!first.startsWith('$$')) return false;
    let end = start, content = first.slice(2);
    if (content.endsWith('$$') && !content.endsWith('\\$$')) content = content.slice(0, -2);
    else {
      if (content.trim()) return false;
      for (end++; end < limit; end++) {
        const line = s.src.slice(s.bMarks[end] + s.tShift[end], s.eMarks[end]);
        if (line.trim() && s.sCount[end] < s.blkIndent) return false;
        if (line.trim() === '$$') break;
      }
      if (end === limit) return false;
      content = s.getLines(start + 1, end, s.blkIndent, false);
    }
    if (!content.trim()) return false;
    if (silent) return true;
    const token = s.push('latex_block', 'math', 0);
    token.content = content; token.map = [start, end + 1]; token.block = true;
    s.line = end + 1;
    return true;
  }, { alt: ['paragraph', 'reference', 'blockquote', 'list'] });
  const render = (tex: string, displayMode: boolean) => {
    try {
      const markup = katex.renderToString(tex, { output: 'mathml', displayMode, trust: false, throwOnError: true, maxSize: 20, maxExpand: 500 });
      // Strip KaTeX's styling wrapper: MathML lays itself out in modern WebViews.
      const math = markup.slice(markup.indexOf('<math'), markup.lastIndexOf('</math>') + 7);
      return displayMode ? `<div class="emd-math-display">${math}</div>\n` : math;
    } catch {
      const d = displayMode ? '$$' : '$';
      return `<code>${md.utils.escapeHtml(d + tex + d)}</code>`;
    }
  };
  md.renderer.rules.latex_inline = (tokens, i) => render(tokens[i].content, false);
  md.renderer.rules.latex_block = (tokens, i) => render(tokens[i].content, true);
}
