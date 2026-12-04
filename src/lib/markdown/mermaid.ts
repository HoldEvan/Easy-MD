import mermaid from "mermaid";
import { t } from "../../i18n";

let sequence = 0;
let renderQueue: Promise<void> = Promise.resolve();
const diagrams = new WeakMap<HTMLElement, { source: string; theme: string }>();

function appearance() {
  const style = getComputedStyle(document.documentElement);
  const token = (name: string) => style.getPropertyValue(name).trim();
  const background = token("--background-primary");
  const surface = token("--background-primary-alt");
  const secondary = token("--background-secondary");
  const text = token("--text-normal");
  const border = token("--text-muted");
  const themeVariables = {
    darkMode: document.documentElement.dataset.theme !== "light",
    background,
    fontFamily: token("--font-text"),
    textColor: text,
    titleColor: text,
    primaryColor: surface,
    primaryTextColor: text,
    primaryBorderColor: border,
    secondaryColor: secondary,
    secondaryTextColor: text,
    secondaryBorderColor: border,
    tertiaryColor: token("--interactive-normal"),
    tertiaryTextColor: text,
    tertiaryBorderColor: border,
    lineColor: border,
    edgeLabelBackground: background,
    noteBkgColor: surface,
    noteTextColor: text,
    noteBorderColor: border,
    attributeBackgroundColorOdd: surface,
    attributeBackgroundColorEven: secondary,
    sectionBkgColor: secondary,
    sectionBkgColor2: background,
    altSectionBkgColor: surface,
    doneTaskBkgColor: surface,
    doneTaskBorderColor: border,
    critBkgColor: secondary,
    critBorderColor: token("--text-error"),
  };
  return { themeVariables, key: JSON.stringify(themeVariables) };
}

async function renderBlocks(root: ParentNode): Promise<void> {
  if (!root.isConnected) return;
  const { themeVariables, key } = appearance();
  for (const element of root.querySelectorAll<HTMLElement>("pre > code.language-mermaid, .mermaid-diagram")) {
    if (!root.isConnected) return;
    const stored = diagrams.get(element);
    const target = stored ? element : element.parentElement;
    if (!target || !root.contains(target)) continue;
    if (stored ? stored.theme === key : element.tagName !== "CODE" || target.dataset.mermaidRendered) continue;
    const source = stored ? stored.source : element.textContent || "";
    if (!stored) target.dataset.mermaidRendered = "pending";
    const id = `emd-mermaid-${++sequence}`;
    try {
      // Mermaid has global configuration. Keep initialization and rendering in the same queue.
      mermaid.initialize({
        startOnLoad: false,
        securityLevel: "strict",
        suppressErrorRendering: true,
        theme: "base",
        themeVariables,
      });
      const { svg } = await mermaid.render(id, source);
      if (!root.isConnected || !root.contains(target)) continue;
      const diagram = stored ? target : document.createElement("div");
      diagram.className = "mermaid-diagram";
      diagram.style.overflowX = "auto";
      diagram.innerHTML = svg;
      if (!stored) {
        for (const attr of ["data-source-line", "data-source-end", "data-ls", "data-le"]) {
          if (target.hasAttribute(attr)) diagram.setAttribute(attr, target.getAttribute(attr)!);
        }
        target.replaceWith(diagram);
      }
      diagrams.set(diagram, { source, theme: key });
    } catch {
      // A theme refresh keeps the last valid SVG; invalid source remains visible as code.
      if (!stored && root.contains(target)) {
        target.dataset.mermaidRendered = "error";
        const error = document.createElement("p");
        error.textContent = t("md.mermaidError");
        error.style.color = "var(--text-error)";
        target.before(error);
      }
      document.getElementById(`d${id}`)?.remove();
    }
  }
}

/** Render new blocks or refresh existing SVGs using the current page's theme tokens. */
export function renderMermaidBlocks(root: ParentNode): Promise<void> {
  const task = renderQueue.then(() => renderBlocks(root));
  renderQueue = task.catch(() => {});
  return task;
}

/** Observe the applied theme, including asynchronous View Transition updates. */
export function observeMermaidTheme(root: ParentNode): () => void {
  const observer = new MutationObserver(() => { void renderMermaidBlocks(root); });
  observer.observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme"] });
  return () => observer.disconnect();
}
