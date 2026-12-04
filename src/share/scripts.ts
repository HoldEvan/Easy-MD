import type MarkdownIt from 'markdown-it';

/** Allow attribute-free HTML sub/sup labels with text content in shared notes. */
export function htmlScripts(md: MarkdownIt): void {
  md.inline.ruler.before('html_inline', 'share_html_script', (state, silent) => {
    if (state.src[state.pos] !== '<') return false;
    const match = /^<(sub|sup)\s*>([^<>]*?)<\/\1\s*>/i.exec(state.src.slice(state.pos, state.posMax));
    if (!match) return false;
    if (!silent) {
      const tag = match[1].toLowerCase();
      state.push(`${tag}_open`, tag, 1);
      state.push('text', '', 0).content = md.utils.unescapeAll(match[2]);
      state.push(`${tag}_close`, tag, -1);
    }
    state.pos += match[0].length;
    return true;
  });
}
