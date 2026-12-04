import type MarkdownIt from 'markdown-it';

// Fixed Lucide icons; no document content is interpolated into this markup.
const icons = {
  Note: '<circle cx="12" cy="12" r="9"/><path d="M12 11v5m0-9v1"/>',
  Tip: '<path d="M9 18h6m-5 3h4M8 14a6 6 0 1 1 8 0c-1 1-1 2-1 2H9s0-1-1-2Z"/>',
  Important: '<path d="M21 14a3 3 0 0 1-3 3H8l-5 4V6a3 3 0 0 1 3-3h12a3 3 0 0 1 3 3Zm-9-7v4m0 2v1"/>',
  Warning: '<path d="m10 4-8 14a2 2 0 0 0 2 3h16a2 2 0 0 0 2-3L14 4a2.3 2.3 0 0 0-4 0ZM12 9v4m0 3v1"/>',
  Caution: '<path d="m8 2-6 6v8l6 6h8l6-6V8l-6-6ZM12 7v6m0 3v1"/>',
};

export function githubAlerts(md: MarkdownIt) {
  md.core.ruler.before('inline', 'github_alerts', state => {
    const tokens = state.tokens;
    for (let i = 0; i < tokens.length; i++) {
      const open = tokens[i], body = tokens[i + 2];
      if (open.type !== 'blockquote_open' || tokens[i + 1]?.type !== 'paragraph_open' || body?.type !== 'inline') continue;
      const marker = /^\[!(NOTE|TIP|IMPORTANT|WARNING|CAUTION)\][ \t]*(?:\n|$)/i.exec(body.content);
      if (!marker) continue;
      const kind = marker[1].toLowerCase();
      const title = (kind[0].toUpperCase() + kind.slice(1)) as keyof typeof icons;
      const close = tokens.slice(i + 3).find(t => t.type === 'blockquote_close' && t.level === open.level);
      if (!close) continue;
      open.tag = close.tag = 'div';
      open.attrJoin('class', `md-alert md-alert-${kind}`);
      body.content = body.content.slice(marker[0].length);
      if (!body.content) tokens.splice(i + 1, 3);
      const heading = new state.Token('emd_alert_title', '', 0);
      heading.meta = title;
      tokens.splice(i + 1, 0, heading);
    }
  });
  md.renderer.rules.emd_alert_title = (tokens, i) => {
    const title = tokens[i].meta as keyof typeof icons;
    return `<div class="md-alert-title"><svg aria-hidden="true" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">${icons[title]}</svg>${title}</div>\n`;
  };
}
