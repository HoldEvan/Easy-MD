import type MarkdownIt from 'markdown-it';
import standardFootnotes from 'markdown-it-footnote';

export function footnote(md: MarkdownIt) {
  md.use(standardFootnotes);
  md.renderer.rules.footnote_caption = (tokens, i) => String(tokens[i].meta.id + 1);
  // Show the marker while the author is still writing its definition. Only
  // defined references receive a link and an entry in the footnote list.
  md.inline.ruler.after('footnote_ref', 'pending_footnote', (s, silent) => {
    if (!s.src.startsWith('[^', s.pos)) return false;
    const m = /^\[\^([^\s\[\]]+)\]/u.exec(s.src.slice(s.pos, s.posMax));
    if (!m) return false;
    if (!silent) s.push('pending_footnote', '', 0).content = m[1];
    s.pos += m[0].length;
    return true;
  });
  md.renderer.rules.pending_footnote = (tokens, i) => `<sup class="footnote-ref footnote-pending">${md.utils.escapeHtml(tokens[i].content)}</sup>`;
}

let tooltipId = 0;
const wired = new WeakSet<HTMLAnchorElement>();
export function bindFootnotePreviews(root: HTMLElement) {
  for (const anchor of root.querySelectorAll<HTMLAnchorElement>('.footnote-ref > a[href^="#"]')) {
    if (wired.has(anchor)) continue;
    wired.add(anchor);
    let tip: HTMLElement | undefined;
    const hide = () => { tip?.remove(); tip = undefined; anchor.removeAttribute('aria-describedby'); };
    const show = () => {
      if (tip) return;
      const scope = anchor.closest('.emd-embed-body') || root;
      const note = scope.querySelector(`.footnote-item#${CSS.escape(anchor.hash.slice(1))}`);
      if (!note) return;
      const copy = note.cloneNode(true) as HTMLElement;
      copy.querySelectorAll('.footnote-backref').forEach(el => el.remove());
      const text = Array.from(copy.children, el => el.textContent?.trim()).filter(Boolean).join('\n') || copy.textContent?.trim();
      if (!text) return;
      tip = document.createElement('span');
      tip.className = 'emd-footnote-tip'; tip.id = `emd-footnote-tip-${++tooltipId}`;
      tip.setAttribute('role', 'tooltip'); tip.textContent = text;
      anchor.parentElement!.append(tip);
      anchor.setAttribute('aria-describedby', tip.id);
      const box = anchor.getBoundingClientRect(), size = tip.getBoundingClientRect();
      tip.style.left = `${Math.max(6, Math.min(box.left, innerWidth - size.width - 6))}px`;
      tip.style.top = `${box.bottom + size.height + 6 <= innerHeight ? box.bottom + 4 : Math.max(4, box.top - size.height - 4)}px`;
    };
    anchor.addEventListener('mouseenter', show); anchor.addEventListener('focus', show);
    anchor.addEventListener('mouseleave', hide); anchor.addEventListener('blur', hide);
    anchor.addEventListener('click', hide);
    anchor.addEventListener('keydown', e => { if (e.key === 'Escape') hide(); });
  }
}

/** Footnotes navigate within the rendered note, not the share site's file route. */
export function followFootnote(anchor: HTMLAnchorElement, root: HTMLElement): boolean {
  if (!anchor.matches('.footnote-ref > a, a.footnote-backref')) return false;
  const href = anchor.getAttribute('href');
  if (!href?.startsWith('#')) return false;
  root.querySelector(`#${CSS.escape(href.slice(1))}`)?.scrollIntoView({ block: 'center' });
  return true;
}
